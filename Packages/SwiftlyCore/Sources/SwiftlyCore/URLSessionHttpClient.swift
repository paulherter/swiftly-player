import Foundation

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
/// own timeout replaces both, redirects are followed and keep the token on the server it was meant
/// for (see ``RedirectGuard``), no response cache. Cookies use the shared jar, as the Swift app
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
        prepare?(&urlRequest)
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
                NetworkMemory.shared.set(code: Int32(offline.errorCode), text: offline.localizedDescription)
                throw HttpFailure.Network(code: Int32(offline.errorCode))
            }
            throw Self.failure(error)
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
    static func failure(_ error: Error) -> HttpFailure {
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
        NetworkMemory.shared.set(code: Int32(clamping: ns.code), text: ns.localizedDescription)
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
/// shows a failed call asks ``take()`` and hands both to `AccountsModel.failureTextSystem`.
public final class NetworkMemory: @unchecked Sendable {
    public static let shared = NetworkMemory()
    private let lock = NSLock()
    private var last: (code: Int32, text: String)?
    private var lastStatus: Int?

    /// A new call starts: what was left from an earlier one does not count.
    public func clear() {
        lock.lock()
        last = nil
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

    func set(code: Int32, text: String) {
        lock.lock()
        last = (code, text)
        lock.unlock()
    }

    /// The last failure since ``clear()``.
    public func take() -> (code: Int32, text: String)? {
        lock.lock()
        defer { lock.unlock() }
        return last
    }
}

/// Follows redirects like `URLSession` does, but a target on another origin (scheme, host, port)
/// gets only `Accept`, `User-Agent` and (with a body) `Content-Type`: the token and the user's own
/// gateway headers never leave the server they were meant for.
///
/// With `keepMethod` (the Seerr sign-in, `KeepPostRedirects` in the old code) a redirect that would turn the
/// POST into a GET is refused: the 3xx answer comes back as the result instead of a misleading 405.
///
/// With `noRedirects` (a proof of purchase, meant for one service) every redirect is refused in the same way.
///
/// A request that was sent with content never moves from https to http, whatever the status: the 3xx answer is the
/// result there, too (the same rule as in the core's own transport and on Android).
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
        var next = request
        let from = task.originalRequest?.url
        let hasBody = next.httpBody != nil || next.httpBodyStream != nil
        if let from, let to = next.url, !Self.sameOrigin(from, to) {
            let kept = ["accept", "user-agent"] + (hasBody ? ["content-type"] : [])
            next.allHTTPHeaderFields = (next.allHTTPHeaderFields ?? [:]).filter { kept.contains($0.key.lowercased()) }
        } else if !hasBody {
            next.setValue(nil, forHTTPHeaderField: "Content-Type")
        }
        return next
    }

    static func sameOrigin(_ a: URL, _ b: URL) -> Bool {
        func port(_ u: URL) -> Int { u.port ?? (u.scheme?.lowercased() == "https" ? 443 : 80) }
        return a.scheme?.lowercased() == b.scheme?.lowercased() && a.host?.lowercased() == b.host?.lowercased()
            && port(a) == port(b)
    }
}
