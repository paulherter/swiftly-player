import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Own headers and the sign-in stay with the server they are for, through every step of a redirect. This delegate
/// decides what each request holds; `Authorization` is set again for the own server. The sign-in in the address itself:
/// ``AddressAccess``. The same rule as `RedirectGuard` in `SwiftlyCore`.
///
/// For default and ephemeral sessions; a download asks for its way first (`DownloadWay` in `SwiftlyCore`).
class OriginGuard: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(Self.next(request, after: response, of: task))
    }

    /// What goes out after a redirect; `nil` where it is not followed and the 3xx answer is the result: content is for the server
    /// it was sent to, and what was sent with content over https stays on https.
    ///
    /// Judged step by step, from the address that answered: what another server did not get is gone for the rest of the way,
    /// also when it leads back.
    static func next(_ request: URLRequest, after response: HTTPURLResponse, of task: URLSessionTask) -> URLRequest? {
        let request = RedirectedContent.kept(request, after: response, of: task)
        let sent = task.currentRequest ?? task.originalRequest
        let first = task.originalRequest
        guard let from = response.url ?? sent?.url, let goal = request.url else { return request }
        let hasContent = first?.httpBody != nil || first?.httpBodyStream != nil
        if hasContent, from.scheme?.lowercased() == "https", goal.scheme?.lowercased() == "http" { return nil }
        var next = request
        if sameServer(from, goal) {
            if next.value(forHTTPHeaderField: "Authorization") == nil {
                next.setValue(sent?.value(forHTTPHeaderField: "Authorization"), forHTTPHeaderField: "Authorization")
            }
            return next
        }
        // The method stays (307, 308), and so does the content. A POST that goes on as a GET has none any more.
        if hasContent, request.httpMethod == first?.httpMethod { return nil }
        let hasBody = next.httpBody != nil || next.httpBodyStream != nil
        // The handshake of a web socket is the system's own; without its key the system ends the app.
        let handshake = ["connection", "upgrade", "sec-websocket-key", "sec-websocket-version", "sec-websocket-extensions"]
        let kept = ["accept", "user-agent", "range"] + handshake + (hasBody ? ["content-type"] : [])
        // An own header under one of these names stays behind, too: the system then says what it says for the app.
        for (name, value) in next.allHTTPHeaderFields ?? [:]
        where !kept.contains(name.lowercased()) || AddressAccess.isOwnHeader(name, value) {
            next.setValue(nil, forHTTPHeaderField: name)
        }
        next.url = AddressAccess.without(goal, sentBy: first)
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

/// ``OriginGuard`` that also notes whether the way led away from the server asked: from then on the sign-in was not sent.
private final class NotedWay: OriginGuard, @unchecked Sendable {
    private let lock = NSLock()
    private var away = false
    var left: Bool { lock.withLock { away } }

    override func urlSession(_ session: URLSession, task: URLSessionTask,
                             willPerformHTTPRedirection response: HTTPURLResponse,
                             newRequest request: URLRequest,
                             completionHandler: @escaping (URLRequest?) -> Void) {
        let next = Self.next(request, after: response, of: task)
        // Not followed: the 3xx answer is still the own server's.
        if next != nil, let from = response.url ?? task.currentRequest?.url, let goal = request.url, !Self.sameServer(from, goal) {
            lock.withLock { away = true }
        }
        completionHandler(next)
    }
}

extension URLSession {
    /// ``data(for:)`` for a request with the sign-in to a media server. After a way over another server the answer is none of
    /// the server asked, and this throws: a call that changes something is neither done nor refused, and a status in `refusals`
    /// refuses nothing (a `401` says something about the sign-in only when the sign-in went along to the end). The same rule as
    /// the core's `HttpResponse::of_server`.
    func signedData(for request: URLRequest, refusals: Set<Int> = [401]) async throws -> (Data, URLResponse) {
        #if canImport(Darwin)
        let way = NotedWay()
        let (data, response) = try await data(for: request, delegate: way)
        let left = way.left
        #else
        let (data, response) = try await data(for: request)
        var left = false
        if let from = request.url, let to = response.url { left = !OriginGuard.sameServer(from, to) }
        #endif
        if left, let http = response as? HTTPURLResponse,
           (request.httpMethod ?? "GET") != "GET" || refusals.contains(http.statusCode) {
            throw JellyfinError.transport(OwnHeaders.loginPage(http) ? OwnHeaders.loginPageText
                                                                     : translated("Der Server hat nicht geantwortet."))
        }
        return (data, response)
    }
}

public extension URLSession {
    /// ``data(for:)`` for a request that may carry the user's own headers or a sign-in (pictures, subtitles, single calls):
    /// after a redirect to another server they do not go along (``OriginGuard``).
    func guardedData(for request: URLRequest) async throws -> (Data, URLResponse) {
        #if canImport(Darwin)
        try await data(for: request, delegate: OriginGuard())
        #else
        try await data(for: request)
        #endif
    }
}
