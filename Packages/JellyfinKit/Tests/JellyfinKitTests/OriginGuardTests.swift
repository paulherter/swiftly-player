import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
#if os(macOS)
import Network
import Security
#endif
@testable import JellyfinKit

/// What each server gets when the own one redirects.
///
/// Two servers on this machine. Another port and another name (`localhost` instead of `127.0.0.1`) are both another server.
/// All values are made up, and the checks only ever say whether a header came, never what it held.
extension SharedHeaderPanel {
@Suite("Kopfzeilen bei Weiterleitungen", .serialized)
struct OriginGuardTests {
    static let access = ["x-gate", "authorization", "cookie", "x-plex-token", "x-emby-token"]

    /// Runs `ask` against a server that redirects to `name` on another port, and gives what the two servers were sent.
    private func redirected(
        to name: String, status: Int = 302, ask: (URL) async throws -> Void
    ) async throws -> (own: Set<String>, other: Set<String>) {
        let other = try Listener { _ in (200, [:], Data("{}".utf8)) }
        let goal = "http://\(name):\(other.port)/moved"
        let own = try Listener { _ in (status, ["Location": goal], Data()) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        try? await ask(base)
        return (try #require(own.seen.first, "the own server was not asked"),
                try #require(other.seen.first, "the redirect was not followed"))
    }

    private func check(status: Int = 302, carries: String = "x-gate", _ ask: (URL) async throws -> Void) async throws {
        for name in ["127.0.0.1", "localhost"] {
            let (own, other) = try await redirected(to: name, status: status, ask: ask)
            #expect(own.contains(carries), "the own server gets them")
            let extra = other.intersection(Self.access).sorted()
            #expect(extra.isEmpty, "to \(name)")
        }
    }

    @Test func aPicture() async throws {
        try await check { _ = try await URLSession.shared.guardedData(for: .withOwnHeaders($0.appendingPathComponent("a.jpg"))) }
    }

    @Test func aCallWithTheSignIn() async throws {
        try await check { base in
            var request = URLRequest.withOwnHeaders(base.appendingPathComponent("Users/Me"))
            request.setValue("made-up", forHTTPHeaderField: "Authorization")
            _ = try await URLSession.shared.guardedData(for: request)
        }
    }

    @Test func aCallOfTheMediaServer() async throws {
        try await check { base in
            let client = JellyfinClient(baseURL: base, deviceID: "d", deviceName: "Test", clientVersion: "1")
            _ = try await client.publicSystemInfo()
        }
    }

    @Test func theCheckOfAnAddress() async throws {
        try await check { _ = try await AddressCheck.session.data(for: .withOwnHeaders($0.appendingPathComponent("System/Info/Public"))) }
    }

    @Test func aCallOfSeerr() async throws {
        try await check { base in
            let access = SeerrAccess(address: base, cookie: "connect.sid=made-up",
                                     headers: [OwnHeader(name: "X-Gate", value: "made-up")])
            _ = await SeerrClient(access: access).searching("a")
        }
    }

    @Test func aCallOfPlex() async throws {
        try await check(carries: "x-plex-token") { base in _ = try await Self.plex(base).tokenWorks() }
    }

    private static func plex(_ base: URL) -> PlexClient {
        PlexClient(baseURL: base, token: "made-up",
                   identity: PlexIdentity(clientID: "c", platform: "macOS", device: "Mac", deviceName: "Test"))
    }

    /// Content is for the server it was sent to: with 307 and 308 the answer of the own server is the result.
    @Test(arguments: [307, 308]) func theSignInToSeerrStaysWithItsServer(_ status: Int) async throws {
        for name in ["127.0.0.1", "localhost"] {
            let other = try Listener { _ in (200, [:], Data("{}".utf8)) }
            let goal = "http://\(name):\(other.port)/moved"
            let own = try Listener { _ in (status, ["Location": goal], Data()) }
            let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
            await #expect(throws: (any Error).self) {
                try await SeerrClient.signIn(an: base, user: "a", password: "made-up", headers: [OwnHeader(name: "X-Gate", value: "made-up")])
            }
            #expect(own.seen.count == 1, "to \(name)")
            #expect(other.seen.isEmpty, "to \(name)")
        }
    }

    /// On the same server content goes along with 307 and 308, and a POST that goes on as a GET (303) has none to keep back.
    @Test(arguments: [(307, true), (308, true), (303, false)]) func contentFollowsOnItsServer(_ status: Int, _ same: Bool) async throws {
        let other = try Listener { _ in (200, [:], Data("{}".utf8)) }
        let goal = "http://localhost:\(other.port)/moved"
        let own = try Listener { path in
            path == "/moved" ? (200, [:], Data("{}".utf8)) : (status, ["Location": same ? "/moved" : goal], Data())
        }
        var request = URLRequest(url: try #require(URL(string: "http://127.0.0.1:\(own.port)/in")))
        request.httpMethod = "POST"
        request.httpBody = Data("{}".utf8)
        let (_, answer) = try await URLSession.shared.guardedData(for: request)
        #expect((answer as? HTTPURLResponse)?.statusCode == 200)
        #expect(own.seen.count == (same ? 2 : 1))
        #expect(other.seen.count == (same ? 0 : 1))
    }

    @Test func theStartOfAFile() async throws {
        try await check { _ = try await Prebuffer.startRequest($0.appendingPathComponent("a.mkv")) }
    }

    @Test func theStreamForVLC() async throws {
        try await check { base in
            let forwarder = StreamForwarder()
            _ = try await URLSession.shared.data(from: forwarder.address(for: base.appendingPathComponent("a.mkv")))
        }
    }

    @Test func theRemoteControl() async throws {
        try await check { base in
            var parts = try #require(URLComponents(url: base.appendingPathComponent("socket"), resolvingAgainstBaseURL: false))
            parts.scheme = "ws"
            var request = URLRequest(url: try #require(parts.url))
            request.ownHeadersSet()
            request.setValue("made-up", forHTTPHeaderField: "Authorization")
            let socket = RemoteControl.durationSession.webSocketTask(with: request)
            socket.resume()
            _ = try await socket.receive()
        }
    }

    /// A redirect on the same server keeps them.
    @Test func onTheSameServerTheyStay() async throws {
        let own = try Listener { path in
            path == "/moved" ? (200, [:], Data("{}".utf8)) : (302, ["Location": "/moved"], Data())
        }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        _ = try await URLSession.shared.guardedData(for: .withOwnHeaders(base.appendingPathComponent("a.jpg")))
        #expect(own.seen.map { $0.contains("x-gate") } == [true, true])
    }

    /// The step from https to http on the same host is another server too. Asked the way `URLSession` asks the delegate; no
    /// request goes out.
    @Test func fromHttpsToHttpTheyStayBehind() throws {
        let secure = try #require(URL(string: "https://jf.guard.test/a")), plain = try #require(URL(string: "http://jf.guard.test/a"))
        let answer = try #require(HTTPURLResponse(url: secure, statusCode: 302, httpVersion: nil, headerFields: nil))
        for session in [URLSession.localNetworkCapable, SeerrClient.signInSession, RemoteControl.durationSession] {
            var first = URLRequest(url: secure)
            for name in Self.access { first.setValue("made-up", forHTTPHeaderField: name) }
            var next = first
            next.url = plain
            let task = session.dataTask(with: first)
            defer { task.cancel() }
            let sent = Followed(next)
            (session.delegate as? any URLSessionTaskDelegate)?.urlSession?(
                session, task: task, willPerformHTTPRedirection: answer, newRequest: next) { sent.request = $0 }
            let names = Set((sent.request?.allHTTPHeaderFields ?? [:]).keys.map { $0.lowercased() })
            #expect(names.isDisjoint(with: Self.access))
        }
    }

    private static func sessions() -> [URLSession] {
        [.localNetworkCapable, SeerrClient.signInSession, RemoteControl.durationSession, AddressCheck.session]
    }

    /// Asks the delegate of `session` as `URLSession` does: the system has already taken `Authorization` out.
    private static func names(_ session: URLSession, _ from: URL, _ to: URL) throws -> Set<String> {
        var first = URLRequest(url: from)
        for name in access { first.setValue("made-up", forHTTPHeaderField: name) }
        var next = first
        next.url = to
        next.setValue(nil, forHTTPHeaderField: "Authorization")
        let answer = try #require(HTTPURLResponse(url: from, statusCode: 302, httpVersion: nil, headerFields: nil))
        let task = session.dataTask(with: first)
        defer { task.cancel() }
        let sent = Followed(next)
        (session.delegate as? any URLSessionTaskDelegate)?.urlSession?(
            session, task: task, willPerformHTTPRedirection: answer, newRequest: next) { sent.request = $0 }
        return Set((sent.request?.allHTTPHeaderFields ?? [:]).keys.map { $0.lowercased() }).intersection(access)
    }

    /// The same name moves to https, whatever the ports: still the own server.
    @Test(arguments: [("http://jf.guard.test:8096/a", "https://jf.guard.test/a"), ("http://jf.guard.test/a", "https://jf.guard.test:8443/a"),
                      ("http://jf.guard.test/a", "https://jf.guard.test/a"), ("http://jf.guard.test:80/a", "https://JF.guard.test:443/a"),
                      ("http://jf.guard.test:8096/a", "https://jf.guard.test:8096/a"), ("https://jf.guard.test/a", "https://jf.guard.test/b")])
    func toHttpsOfTheSameNameTheyGoAlong(_ from: String, _ to: String) throws {
        for session in Self.sessions() {
            #expect(try Self.names(session, #require(URL(string: from)), #require(URL(string: to))) == Set(Self.access))
        }
    }

    @Test(arguments: [("https://jf.guard.test/a", "http://jf.guard.test/a"), ("https://jf.guard.test:8096/a", "http://jf.guard.test:8096/a"),
                      ("http://jf.guard.test:8096/a", "https://other.test/a"), ("http://jf.guard.test/a", "https://www.jf.guard.test/a"),
                      ("https://jf.guard.test/a", "https://guard.test/a"), ("https://jf.guard.test/a", "https://jf.guard.test:8443/a")])
    func anythingElseIsAnotherServer(_ from: String, _ to: String) throws {
        for session in Self.sessions() {
            #expect(try Self.names(session, #require(URL(string: from)), #require(URL(string: to))).isEmpty)
        }
    }

    /// What a changing call becomes: with 301 and 302 it stays what it was only where the own server leads from http to https.
    @Test(arguments: [("http://jf.guard.test/a", "https://jf.guard.test/a", [301, 302]), ("http://jf.guard.test:8096/a", "https://JF.guard.test:8096/b", [301, 302]),
                      ("http://jf.guard.test/a", "https://jf.guard.test/a", [303]), ("http://jf.guard.test/a", "https://other.test/a", [301, 302, 303]),
                      ("http://jf.guard.test/a", "https://www.jf.guard.test/a", [301, 302]), ("https://jf.guard.test/a", "http://jf.guard.test/a", [301, 302, 303]),
                      ("http://jf.guard.test/a", "http://jf.guard.test/b", [301, 302]), ("https://jf.guard.test/a", "https://jf.guard.test/b", [301, 302])])
    func aChangingCall(_ from: String, _ to: String, _ statuses: [Int]) throws {
        let stays = from.hasPrefix("http:") && to.lowercased().hasPrefix("https://jf.guard.test") && statuses != [303]
        for (session, status, method) in Self.sessions().flatMap({ s in statuses.flatMap { [(s, $0, "POST"), (s, $0, "DELETE")] } }) {
            var first = URLRequest(url: try #require(URL(string: from)))
            first.httpMethod = method
            first.setValue("application/json", forHTTPHeaderField: "Content-Type")
            if method == "POST" { first.httpBody = Data("{}".utf8) }
            // As the system prepares it.
            let next = URLRequest(url: try #require(URL(string: to))), sent = Followed(next)
            let answer = try #require(HTTPURLResponse(url: first.url!, statusCode: status, httpVersion: nil, headerFields: nil))
            let task = session.dataTask(with: first)
            defer { task.cancel() }
            (session.delegate as? any URLSessionTaskDelegate)?.urlSession?(
                session, task: task, willPerformHTTPRedirection: answer, newRequest: next) { sent.request = $0 }
            if stays {
                #expect(sent.request?.httpMethod == method, "\(status)")
                #expect(sent.request?.httpBody == first.httpBody, "\(status)")
                #expect(sent.request?.value(forHTTPHeaderField: "Content-Type") == "application/json", "\(status)")
            } else {
                // The sign-in to Seerr is not led on as a GET.
                #expect([nil, "GET"].contains(sent.request?.httpMethod), "\(status)")
                #expect(sent.request?.httpBody == nil, "\(status)")
            }
        }
    }

    /// The server redirects with the query unchanged: the token in it stays with the own server, too.
    @Test func theAddressForEachServer() throws {
        let from = try #require(URL(string: "https://jf.guard.test/a?ApiKey=made-up-1&b=a+b%2f")), first = URLRequest(url: from)
        let answer = try #require(HTTPURLResponse(url: from, statusCode: 302, httpVersion: nil, headerFields: nil))
        for session in Self.sessions() {
            let task = session.dataTask(with: first)
            defer { task.cancel() }
            for (goal, expected) in [("https://other.test/a?ApiKey=made-up-1&b=a+b%2f", "https://other.test/a?b=a+b%2f"),
                                     ("http://jf.guard.test/a?ApiKey=made-up-1&b=a+b%2f", "http://jf.guard.test/a?b=a+b%2f"),
                                     ("https://jf.guard.test/c?ApiKey=made-up-1", "https://jf.guard.test/c?ApiKey=made-up-1")] {
                let next = URLRequest(url: try #require(URL(string: goal))), sent = Followed(next)
                (session.delegate as? any URLSessionTaskDelegate)?.urlSession?(
                    session, task: task, willPerformHTTPRedirection: answer, newRequest: next) { sent.request = $0 }
                #expect(sent.request?.url?.absoluteString == expected)
            }
        }
    }

    /// own -> own -> another -> own: the second step still has them; once the way led elsewhere they do not come back.
    @Test func aWayOverAnotherServer() async throws {
        let calls: [(String, Set<String>, (URL) async throws -> Void)] = [
            ("media server", ["x-gate", "authorization"], { base in
                var request = URLRequest.withOwnHeaders(base.appendingPathComponent("a"))
                request.setValue("made-up", forHTTPHeaderField: "Authorization")
                _ = try await URLSession.localNetworkCapable.data(for: request)
            }),
            ("seerr", ["x-gate", "cookie"], { base in
                let access = SeerrAccess(address: base, cookie: "connect.sid=made-up",
                                         headers: [OwnHeader(name: "X-Gate", value: "made-up")])
                _ = await SeerrClient(access: access).searching("a")
            }),
            ("plex", ["x-plex-token"], { base in _ = try await Self.plex(base).tokenWorks() }),
        ]
        for (name, expected, ask) in calls {
            let way = Way()
            let other = try Listener { _ in (302, ["Location": way.back], Data()) }
            let own = try Listener { path in
                switch path {
                case "/second": (302, ["Location": "http://localhost:\(other.port)/there"], Data())
                case "/back": (200, [:], Data("{}".utf8))
                default: (302, ["Location": "/second"], Data())
                }
            }
            way.back = "http://127.0.0.1:\(own.port)/back"
            let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
            OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
            defer { OwnHeaders.setDown([], for: base) }
            try? await ask(base)
            let steps = own.seen.map { $0.intersection(Self.access) }
            try #require(steps.count == 3 && other.seen.count == 1, "\(name)")
            #expect(steps[0].isSuperset(of: expected), "\(name)")
            #expect(steps[1] == steps[0], "\(name)")
            #expect(other.seen[0].isDisjoint(with: Self.access), "\(name)")
            #expect(steps[2].isEmpty, "\(name)")
        }
    }

    private final class Way: @unchecked Sendable { var back = "" }

    #if os(macOS)
    /// http leads to https of the same name, but nobody vouches for the certificate: the call fails, and not one byte is sent.
    @available(macOS 15, *)
    @Test func withoutAValidCertificateNothingIsSent() async throws {
        let calls: [(String, (URL) async -> Void)] = [
            ("media server", { base in
                let client = JellyfinClient(baseURL: base, deviceID: "d", deviceName: "Test", clientVersion: "1")
                await #expect(throws: (any Error).self) { try await client.publicSystemInfo() }
            }),
            ("picture", { base in
                await #expect(throws: (any Error).self) { try await URLSession.shared.guardedData(for: .withOwnHeaders(base)) }
            }),
            ("seerr", { base in
                let access = SeerrAccess(address: base, cookie: "connect.sid=made-up",
                                         headers: [OwnHeader(name: "X-Gate", value: "made-up")])
                _ = await SeerrClient(access: access).searching("a")
            }),
            ("plex", { base in await #expect(throws: (any Error).self) { try await Self.plex(base).tokenWorks() } }),
        ]
        for (name, ask) in calls {
            let secure = try await UntrustedServer()
            let goal = "https://127.0.0.1:\(secure.port)/in"
            let own = try Listener { _ in (302, ["Location": goal], Data()) }
            let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
            OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
            defer { OwnHeaders.setDown([], for: base) }
            await ask(base)
            #expect(secure.connections > 0, "\(name)")
            #expect(secure.received == 0, "\(name)")
        }
    }

    /// The same over the network, up to what arrives behind the encryption.
    @available(macOS 15, *)
    @Test(arguments: [(301, "POST"), (302, "POST"), (302, "DELETE"), (303, "GET")])
    func aChangingCallArrivesOverHttps(_ status: Int, _ arrives: String) async throws {
        let secure = try await UntrustedServer()
        let goal = "https://127.0.0.1:\(secure.port)/in"
        let own = try Listener { _ in (status, ["Location": goal], Data()) }
        var request = URLRequest(url: try #require(URL(string: "http://127.0.0.1:\(own.port)/in")))
        request.httpMethod = arrives == "DELETE" ? "DELETE" : "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        if arrives != "DELETE" { request.httpBody = Data(#"{"made":"up"}"#.utf8) }
        let session = URLSession(configuration: .ephemeral, delegate: Trusting(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        _ = try? await session.data(for: request)
        let text = secure.text
        #expect(text.hasPrefix("\(arrives) /in "))
        #expect(text.hasSuffix(#"{"made":"up"}"#) == (arrives == "POST"))
        #expect(text.lowercased().contains("content-type: application/json") == (arrives != "GET"))
    }

    /// The remote control's socket goes on over https too.
    @available(macOS 15, *)
    @Test func theSocketFollowsToHttps() async throws {
        let secure = try await UntrustedServer()
        let goal = "https://127.0.0.1:\(secure.port)/socket?deviceId=d"
        let own = try Listener { _ in (301, ["Location": goal], Data()) }
        var request = URLRequest(url: try #require(URL(string: "ws://127.0.0.1:\(own.port)/socket?deviceId=d")))
        request.setValue("made-up", forHTTPHeaderField: "Authorization")
        let session = URLSession(configuration: .ephemeral, delegate: Trusting(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let socket = session.webSocketTask(with: request)
        socket.resume()
        _ = try? await socket.receive()
        let text = secure.text.lowercased()
        #expect(text.hasPrefix("get /socket?deviceid=d "))
        #expect(text.contains("upgrade: websocket"))
        #expect(text.contains("authorization: made-up"))
    }

    /// The delegate of the app's sessions, which vouches for the test certificate.
    private final class Trusting: OriginGuard, @unchecked Sendable {
        func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                        completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
            completionHandler(.useCredential, challenge.protectionSpace.serverTrust.map(URLCredential.init(trust:)))
        }
    }
    #endif

    /// What goes out after a redirect; without a delegate that answers it is what the system prepared.
    private final class Followed: @unchecked Sendable {
        var request: URLRequest?
        init(_ request: URLRequest) { self.request = request }
    }
}
}

/// Whether a test server has ended.
private final class Over: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    func withLock<T>(_ work: (inout Bool) -> T) -> T { lock.withLock { work(&value) } }
}

/// A server on 127.0.0.1 that writes down the names of the headers of every request.
private final class Listener: @unchecked Sendable {
    let port: UInt16
    private let over = Over()
    private let lock = NSLock()
    private var requests: [Set<String>] = []
    var seen: [Set<String>] { lock.withLock { requests } }

    init(answer: @escaping @Sendable (String) -> (Int, [String: String], Data)) throws {
        let grip: Plug.Handle
        (grip, port) = try #require(Plug.eavesdrop(preferred: 0))
        Thread { [weak self, over] in
            defer { Plug.close(grip) }
            while let connection = Plug.acceptConnection(grip) {
                if over.withLock({ $0 }) { Plug.close(connection); return }
                Plug.readDeadline(connection, seconds: 5)
                if let request = RequestHeader.read(connection) {
                    self?.lock.withLock { self?.requests.append(Set(request.headers.keys)) }
                    let (status, fields, body) = answer(request.target)
                    var head = "HTTP/1.1 \(status) Answer\r\nContent-Length: \(body.count)\r\nConnection: close\r\n"
                    for (name, value) in fields { head += "\(name): \(value)\r\n" }
                    Plug.dispatch(connection, Data((head + "\r\n").utf8) + body)
                }
                Plug.close(connection)
            }
        }.start()
    }

    /// Its thread closes the socket, woken by a last connection: closed from here, the number could already belong to the next
    /// server while the thread still waits on it, and would take that one's request.
    deinit { over.withLock { $0 = true }; Plug.linkUp(port: port).map(Plug.close) }
}

#if os(macOS)
/// An https server on 127.0.0.1 with a certificate nobody vouches for. Counts connections and the bytes that came through the
/// encryption: the first ones would be the request.
@available(macOS 15, *)
private final class UntrustedServer: @unchecked Sendable {
    private let listener: NWListener
    private let lock = NSLock()
    private var came = 0, bytes = 0, all = Data()
    var connections: Int { lock.withLock { came } }
    var received: Int { lock.withLock { bytes } }
    /// What came, as text.
    var text: String { lock.withLock { String(decoding: all, as: UTF8.self) } }
    var port: UInt16 { listener.port?.rawValue ?? 0 }

    init() async throws {
        let options = NWProtocolTLS.Options()
        sec_protocol_options_set_local_identity(options.securityProtocolOptions, try Self.identity())
        let parameters = NWParameters(tls: options)
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        listener.newConnectionHandler = { [weak self] connection in
            self?.lock.withLock { self?.came += 1 }
            connection.start(queue: .global())
            self?.read(connection, first: true)
        }
        listener.start(queue: .global())
        for _ in 0 ..< 200 where port == 0 { try await Task.sleep(for: .milliseconds(10)) }
        try #require(port != 0)
    }

    /// Everything that comes within a moment of the first bytes: the content can come after the head.
    private func read(_ connection: NWConnection, first: Bool) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { [weak self] data, _, ended, error in
            guard let self, let data, !ended, error == nil else { return connection.cancel() }
            lock.withLock { bytes += data.count; all += data }
            if first { DispatchQueue.global().asyncAfter(deadline: .now() + 0.3) { connection.cancel() } }
            read(connection, first: false)
        }
    }

    deinit { listener.cancel() }

    /// Made for this one run in a folder of its own, and read without the keychain.
    private static func identity() throws -> sec_identity_t {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("untrusted-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        func openssl(_ arguments: String) throws {
            let run = Process()
            run.executableURL = URL(fileURLWithPath: "/usr/bin/openssl")
            run.arguments = arguments.split(separator: " ").map(String.init)
            run.currentDirectoryURL = folder
            run.standardError = FileHandle.nullDevice
            try run.run()
            run.waitUntilExit()
            try #require(run.terminationStatus == 0)
        }
        try openssl("req -x509 -newkey rsa:2048 -nodes -keyout k.pem -out c.pem -days 2 -subj /CN=127.0.0.1")
        try openssl("pkcs12 -export -inkey k.pem -in c.pem -out i.p12 -passout pass:test")
        var items: CFArray?
        let options: [CFString: Any] = [kSecImportExportPassphrase: "test", kSecImportToMemoryOnly: true]
        let status = SecPKCS12Import(try Data(contentsOf: folder.appendingPathComponent("i.p12")) as CFData, options as CFDictionary, &items)
        try #require(status == errSecSuccess)
        let first = try #require((items as? [[CFString: Any]])?.first?[kSecImportItemIdentity])
        return try #require(sec_identity_create(first as! SecIdentity))
    }
}
#endif
