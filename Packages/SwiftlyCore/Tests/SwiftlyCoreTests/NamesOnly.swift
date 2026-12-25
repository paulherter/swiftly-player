import Foundation
import Testing

@testable import JellyfinKit

/// Whether a test server has ended.
private final class Over: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    func withLock<T>(_ work: (inout Bool) -> T) -> T { lock.withLock { work(&value) } }
}

/// A server on 127.0.0.1 that keeps the header names of every request, and redirects to `goal` if there is one.
/// With `steps` it redirects first to itself, then `elsewhere`, and answers at `/back`.
final class NamesOnly: @unchecked Sendable {
    let port: UInt16
    private let over = Over()
    private let lock = NSLock()
    private var requests: [Set<String>] = [], asked: [String] = []
    var targets: [String] { lock.withLock { asked } }
    var seen: [Set<String>] { lock.withLock { requests } }

    private var target = ""
    var elsewhere: String { get { lock.withLock { target } } set { lock.withLock { target = newValue } } }

    init(goal: String? = nil, steps: Bool = false, status: Int = 200, cookie: String? = nil) throws {
        let grip: Plug.Handle
        (grip, port) = try #require(Plug.eavesdrop(preferred: 0))
        Thread { [weak self, over] in
            defer { Plug.close(grip) }
            while let connection = Plug.acceptConnection(grip) {
                if over.withLock({ $0 }) { Plug.close(connection); return }
                Plug.readDeadline(connection, seconds: 5)
                if let request = JellyfinKit.RequestHeader.read(connection) {
                    self?.lock.withLock { self?.requests.append(Set(request.headers.keys)); self?.asked.append(request.target) }
                    let path = request.target.prefix { $0 != "?" }
                    let next = !steps ? goal : path == "/in" ? "/second" : path == "/second" ? self?.elsewhere : nil
                    let head = next.map { "HTTP/1.1 302 Found\r\nLocation: \($0)\r\nContent-Length: 0\r\n" }
                        ?? "HTTP/1.1 \(status) Answer\r\nContent-Length: 2\r\n" + (cookie.map { "Set-Cookie: \($0); Path=/\r\n" } ?? "")
                    Plug.dispatch(connection, Data((head + "Connection: close\r\n\r\n" + (next == nil ? "{}" : "")).utf8))
                }
                Plug.close(connection)
            }
        }.start()
    }

    /// Its thread closes the socket, woken by a last connection: closed from here, the number could already belong to the next
    /// server while the thread still waits on it, and would take that one's request.
    deinit { over.withLock { $0 = true }; Plug.linkUp(port: port).map(Plug.close) }
}
