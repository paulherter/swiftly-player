import Foundation
#if canImport(JellyfinKit)
// Not in the music core: it links this file and `AddressAccess.swift` itself.
import enum JellyfinKit.AddressAccess
import enum JellyfinKit.RedirectedContent
#endif

/// The core's HTTP on Apple platforms: `URLSession`, so the app carries no TLS stack of its own and
/// gets the system's trust (user-installed CAs, profiles), proxies, gzip, HTTP/2 and the local
/// network prompt (`waitsForConnectivity`) for free.
///
/// **A connection that cannot be made fails after ``waitGrace``, not after the resource timeout.** With
/// `waitsForConnectivity` a refused connection (server down, nothing listens) or an unknown host does not
/// fail: the task "waits" until `timeoutIntervalForResource` (measured on a Mac with this configuration:
/// 20.9 s per call, against 0.0 s without it), and the core's two retries made that 60 to 85 s of skeleton
/// rows before "Server ist abgetaucht". The wait is kept for the system's local-network prompt, but only
/// for `waitGrace`; then the call fails with `notConnectedToInternet`, the code `URLSession` itself gives
/// when it does not wait. The core does not retry that code (a retry would wait the grace again, three
/// times per call, and a page makes several calls in a row: 15 s measured with `cannotConnectToHost`). A
/// server that is reachable but slow never enters the waiting state and keeps the full 15 s / 20 s.
///
/// Behaves like the old reqwest transport: 15 s without data, 20 s for the whole call, a request's
/// own timeout replaces both, no response cache. A redirect is the answer: the core asks one address at a time and leads the way
/// itself (`NetRequest.noRedirects`), and carries the own headers along (see ``RedirectGuard`` for what follows by itself). Cookies use the shared jar, as the Swift app
/// always did; the clients the core has so far use header authentication and need none.
/// Header order cannot be kept (`URLRequest` holds a dictionary); servers do not depend on it.
public final class URLSessionHttpClient: HttpClient {
    private let session: URLSession
    private let prepare: (@Sendable (inout URLRequest) -> Void)?
    private let observe: (@Sendable (URL, Data) -> Void)?
    private let returned: (@Sendable () -> Void)?
    private let silent = SilentServers()

    /// - Parameter observe: sees every answer (address, body) before the core does; diagnostics only (the
    ///   shadow comparison of the home page), `nil` in a normal build.
    /// - Parameter prepare: runs on every request before it goes out; the app adds the user's own
    ///   gateway headers for the own server here (`OwnHeaders`, Cloudflare Access and the like).
    /// - Parameter returned: a server that was silent has answered again (``SilentServers``), whatever was asked. Nothing is
    ///   asked for this: it is noticed with the requests the core makes anyway.
    public init(
        configuration: URLSessionConfiguration = URLSessionHttpClient.defaultConfiguration(),
        prepare: (@Sendable (inout URLRequest) -> Void)? = nil,
        observe: (@Sendable (URL, Data) -> Void)? = nil,
        returned: (@Sendable () -> Void)? = nil
    ) {
        session = URLSession(configuration: configuration)
        self.prepare = prepare
        self.observe = observe
        self.returned = returned
    }

    /// How long a task may stay in the system's waiting state ("no connection yet") before it fails.
    public static let waitGrace: Duration = .milliseconds(1500)

    /// 15 s / 20 s, waits for connectivity (local network permission) for ``waitGrace``, no cache.
    public static func defaultConfiguration() -> URLSessionConfiguration {
        let configuration = URLSessionConfiguration.default
        configuration.waitsForConnectivity = true
        configuration.timeoutIntervalForRequest = 15
        configuration.timeoutIntervalForResource = 20
        configuration.urlCache = nil
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        return configuration
    }

    public func send(request: NetRequest) async throws -> NetResponse {
        do {
            let answer = try await exchange(request)
            if silent.heard(SilentServers.name(request.url), failure: nil) { returned?() }
            return answer
        } catch let failure as HttpFailure {
            _ = silent.heard(SilentServers.name(request.url), failure: failure)
            throw failure
        }
    }

    private func exchange(_ request: NetRequest) async throws -> NetResponse {
        guard let url = URL(string: request.url) else { throw HttpFailure.Other(message: "bad address") }
        var urlRequest = URLRequest(url: url)
        urlRequest.httpMethod =
            switch request.method {
            case .get: "GET"
            case .post: "POST"
            case .put: "PUT"
            case .delete: "DELETE"
            case .patch: "PATCH"
            }
        for header in request.headers { urlRequest.setValue(header.value, forHTTPHeaderField: header.name) }
        urlRequest.httpBody = request.body
        let plain = urlRequest
        prepare?(&urlRequest)
        // The way led over another server: nothing of the user's own goes out, also not back to the own one. No
        // cookies of the shared jar either, and none are kept.
        if request.noOwnHeaders {
            urlRequest = plain
            urlRequest.httpShouldHandleCookies = false
        }
        // A sign-in, or a request with a session of its own: the shared jar neither adds to it nor keeps what comes back.
        // `Set-Cookie` stays readable in the answer.
        if request.noStoredCookies
            || request.headers.contains(where: { $0.name.caseInsensitiveCompare("Cookie") == .orderedSame }) {
            urlRequest.httpShouldHandleCookies = false
        }
        if let ms = request.timeoutMs {
            // The per-request timeout also ends the wait for connectivity.
            urlRequest.timeoutInterval = Double(ms) / 1000
        }
        let guardian = RedirectGuard(keepMethod: request.keepMethod, noRedirects: request.noRedirects)
        do {
            let (data, response) = try await session.data(for: urlRequest, delegate: guardian)
            guard let http = response as? HTTPURLResponse else {
                throw HttpFailure.Other(message: "no HTTP response")
            }
            observe?(url, data)
            if !(200 ..< 400).contains(http.statusCode) { NetworkMemory.shared.setStatus(http.statusCode) }
            var headers: [NetHeader] = []
            for (name, value) in http.allHeaderFields {
                if let name = name as? String, let value = value as? String {
                    headers.append(NetHeader(name: name, value: value))
                }
            }
            return NetResponse(
                status: UInt16(clamping: http.statusCode), headers: headers, body: data,
                url: http.url?.absoluteString)
        } catch let failure as HttpFailure {
            throw failure
        } catch {
            if guardian.gaveUpWaiting {
                // Our own cancel: it must not look like the user's (`.Cancelled` ends a load without a message).
                let offline = URLError(.notConnectedToInternet)
                NetworkMemory.shared.set(code: Int32(offline.errorCode), text: offline.localizedDescription, host: url.host)
                throw HttpFailure.Network(code: Int32(offline.errorCode))
            }
            throw Self.failure(error, host: url.host)
        }
    }

    /// ` (errSSL -9800)` when the failure carries an `errSSL` code (-9800 ... -9899), else an empty string. The core reads
    /// this marker (`peer_is_not_tls`): -9800 protocol error, -9806 closed abort, -9816 closed without notify and -9847
    /// record overflow mean the peer spoke no TLS; every other errSSL (e.g. -9807 chain invalid, -9813 unknown root,
    /// -9814 expired, -9843 name mismatch) stays a certificate failure.
    static func errSSLMarker(_ ns: NSError) -> String {
        var codes: [Int] = []
        if let c = ns.userInfo["_kCFStreamErrorCodeKey"] as? Int { codes.append(c) }
        if let under = ns.userInfo[NSUnderlyingErrorKey] as? NSError {
            codes.append(under.code)
            if let c = under.userInfo["_kCFStreamErrorCodeKey"] as? Int { codes.append(c) }
        }
        guard let code = codes.first(where: { (-9899 ... -9800).contains($0) }) else { return "" }
        return " (errSSL \(code))"
    }

    /// `NSURLErrorDomain` code and text, sorted the way `JellyfinError(petition:)` sorts them.
    static func failure(_ error: Error, host: String?) -> HttpFailure {
        if error is CancellationError { return .Cancelled }
        let ns = error as NSError
        guard ns.domain == NSURLErrorDomain else { return .Other(message: "\(ns.domain) \(ns.code)") }
        if ns.code == NSURLErrorCancelled { return .Cancelled }
        if (-1206 ... -1200).contains(ns.code) {
            // The core sorts the TLS failure (certificate problem, or "the peer does not speak TLS" = a plain
            // http port, u7-2d). It needs the Security framework's own code for that: the stream error
            // (`_kCFStreamErrorCodeKey`, domain 3 = kCFStreamErrorDomainSSL) or the underlying error is an errSSL.
            return .Certificate(code: Int32(ns.code), text: ns.localizedDescription + Self.errSSLMarker(ns))
        }
        NetworkMemory.shared.set(code: Int32(clamping: ns.code), text: ns.localizedDescription, host: host)
        return .Network(code: Int32(clamping: ns.code))
    }
}

/// The servers whose last request did not get through (F-355). Pages with nothing left to load learn from the first answer
/// after it that the server is back: only their pictures failed meanwhile. The same rule as on the desktop (`note_silence`).
final class SilentServers: @unchecked Sendable {
    private let lock = NSLock()
    private var names: Set<String> = []

    /// Host and port of an address.
    static func name(_ address: String) -> String {
        guard let url = URL(string: address) else { return address }
        return "\(url.host ?? ""):\(url.port ?? (url.scheme?.lowercased() == "https" ? 443 : 80))".lowercased()
    }

    /// Notes what a request to `name` brought; `true` when it ends a silence. Any answer does; a request the app itself gave
    /// up says nothing.
    func heard(_ name: String, failure: HttpFailure?) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let failure else { return names.remove(name) != nil }
        if case .Network = failure { names.insert(name) }
        return false
    }
}

/// The system's own sentence of the last network failure. The core knows only the code, but on
/// Apple the app shows `localizedDescription` for a code it has no sentence for; a host that
/// shows a failed call asks ``sentence(_:host:_:)`` with `AccountsModel.failureTextSystem`.
public final class NetworkMemory: @unchecked Sendable {
    public static let shared = NetworkMemory()
    private let lock = NSLock()
    /// Every failure since ``clear()``, not only the last: another call can fail at the same time.
    private var failures: [(host: String?, code: Int32, text: String)] = []
    private var lastStatus: Int?

    /// A new call starts: what was left from an earlier one does not count.
    public func clear() {
        lock.lock()
        failures = []
        lastStatus = nil
        lock.unlock()
    }

    func setStatus(_ status: Int) {
        lock.lock()
        lastStatus = status
        lock.unlock()
    }

    /// The HTTP status of the last refused answer since ``clear()``: the core's sentence for a failed call hides it, a host that
    /// must tell "wrong password" (401) from an unreadable answer asks for it.
    public func takeStatus() -> Int? {
        lock.lock()
        defer { lock.unlock() }
        return lastStatus
    }

    func set(code: Int32, text: String, host: String?) {
        lock.lock()
        failures.append((host, code, text))
        if failures.count > 32 { failures.removeFirst() }
        lock.unlock()
    }

    /// The sentence for a failed call whose core sentence is `message`: `ask` (`AccountsModel.failureTextSystem`) gives it for a
    /// code and the system's text, or `message` back when that code is not the one that failed. `host`: the server the call
    /// went to, when the caller knows it.
    public func sentence(_ message: String, host: String? = nil, _ ask: (_ code: Int32, _ systemText: String) -> String) -> String {
        lock.lock()
        let failures = failures
        lock.unlock()
        for one in failures.reversed() where host == nil || one.host?.lowercased() == host?.lowercased() {
            let text = ask(one.code, one.text)
            if text != message { return text }
        }
        return message
    }
}

/// For the sessions that follow by themselves (pictures of a download, the socket of a shared session, the way of a stream); the
/// core's requests set `noRedirects` and are never led on here.
///
/// Follows redirects like `URLSession` does, but a target on another origin (scheme, host, port)
/// gets only `Accept`, `User-Agent`, `Range` and (with a body) `Content-Type`: the token and the user's own
/// gateway headers belong to the server they were set for, as does the token in the address (`AddressAccess`).
///
/// With `keepMethod` (the Seerr sign-in, `KeepPostRedirects` in the old code) a redirect that would turn the
/// POST into a GET is refused: the 3xx answer comes back as the result instead of a misleading 405.
///
/// With `noRedirects` (a proof of purchase, meant for one service) every redirect is refused in the same way.
///
/// A request that was sent with content never moves from https to http, whatever the status: the 3xx answer is the
/// result there, too (the same rule as in the core's own transport and on Android). The same for content that would go on to
/// another server (307, 308: the method stays).
///
/// It also ends the system's wait for a connection after ``URLSessionHttpClient/waitGrace`` (see there).
final class RedirectGuard: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    private let keepMethod: Bool
    private let noRedirects: Bool
    private let lock = NSLock()
    private var gaveUp = false

    init(keepMethod: Bool = false, noRedirects: Bool = false) {
        self.keepMethod = keepMethod
        self.noRedirects = noRedirects
    }

    /// The call was cancelled because the connection could not be made within the grace time.
    var gaveUpWaiting: Bool {
        lock.lock()
        defer { lock.unlock() }
        return gaveUp
    }

    private func giveUp() {
        lock.lock()
        gaveUp = true
        lock.unlock()
    }

    func urlSession(_ session: URLSession, taskIsWaitingForConnectivity task: URLSessionTask) {
        Task {
            try? await Task.sleep(for: URLSessionHttpClient.waitGrace)
            // Still running after the grace: the system is still waiting for a connection that does not come
            // (the local-network prompt open, a refused connection, no route). A task that has connected
            // meanwhile and is merely slow is not cut off if it already has an answer.
            guard task.state == .running, task.response == nil else { return }
            giveUp()
            task.cancel()
        }
    }

    /// `KeepPostRedirects.keepsMethod`: a missing method counts as GET.
    static func keepsMethod(original: String?, redirected: String?) -> Bool {
        (original ?? "GET").uppercased() == (redirected ?? "GET").uppercased()
    }

    /// Content sent over https stays there. `from` is the address that answered with the redirect.
    static func contentLeavesHttps(hasContent: Bool, from: URL?, to: URL?) -> Bool {
        hasContent && from?.scheme?.lowercased() == "https" && to?.scheme?.lowercased() == "http"
    }

    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest
    ) async -> URLRequest? {
        if noRedirects { return nil }
        let request = RedirectedContent.kept(request, after: response, of: task)
        if keepMethod,
            !Self.keepsMethod(original: task.originalRequest?.httpMethod, redirected: request.httpMethod)
        {
            return nil
        }
        let sent = task.originalRequest
        if Self.contentLeavesHttps(
            hasContent: sent?.httpBody != nil || sent?.httpBodyStream != nil,
            from: response.url ?? sent?.url, to: request.url)
        {
            return nil
        }
        if let from = response.url ?? sent?.url, let to = request.url, !Self.sameServer(from, to),
            sent?.httpBody != nil || sent?.httpBodyStream != nil,
            Self.keepsMethod(original: sent?.httpMethod, redirected: request.httpMethod)
        {
            return nil
        }
        return Self.next(request, after: response, of: task)
    }

    /// Judged step by step, from the address that answered: what another server did not get is gone for the rest of the way,
    /// also when it leads back. The own server keeps everything; `Authorization` the system takes out at every step.
    static func next(_ request: URLRequest, after response: HTTPURLResponse, of task: URLSessionTask) -> URLRequest {
        let sent = task.currentRequest ?? task.originalRequest
        var next = request
        let hasBody = next.httpBody != nil || next.httpBodyStream != nil
        if let from = response.url ?? sent?.url, let to = next.url, !sameServer(from, to) {
            // Without the range the other server would send the whole file.
            // The handshake of a web socket is the system's own; without its key the system ends the app.
            let handshake = ["connection", "upgrade", "sec-websocket-key", "sec-websocket-version", "sec-websocket-extensions"]
            let kept = ["accept", "user-agent", "range"] + handshake + (hasBody ? ["content-type"] : [])
            // One by one: setting `allHTTPHeaderFields` only adds, what is missing in it stays.
            // An own header under one of these names stays behind, too: the system then says what it says for the app.
            for (name, value) in next.allHTTPHeaderFields ?? [:]
            where !kept.contains(name.lowercased()) || AddressAccess.isOwnHeader(name, value) {
                next.setValue(nil, forHTTPHeaderField: name)
            }
            next.url = AddressAccess.without(to, sentBy: task.originalRequest)
        } else {
            if next.value(forHTTPHeaderField: "Authorization") == nil {
                next.setValue(sent?.value(forHTTPHeaderField: "Authorization"), forHTTPHeaderField: "Authorization")
            }
            if !hasBody { next.setValue(nil, forHTTPHeaderField: "Content-Type") }
        }
        return next
    }

    /// The same name on the same port, or the same name moving from http to https on any port; never from https to http.
    /// Nothing goes out over https before the system has accepted the certificate.
    /// A socket counts like the page it belongs to: `ws` as `http`, `wss` as `https`.
    static func sameServer(_ from: URL, _ to: URL) -> Bool {
        func secure(_ url: URL) -> Bool { ["https", "wss"].contains(url.scheme?.lowercased() ?? "") }
        func port(_ url: URL) -> Int { url.port ?? (secure(url) ? 443 : 80) }
        guard from.host?.lowercased() == to.host?.lowercased() else { return false }
        return secure(from) == secure(to) ? port(from) == port(to) : secure(to)
    }
}
