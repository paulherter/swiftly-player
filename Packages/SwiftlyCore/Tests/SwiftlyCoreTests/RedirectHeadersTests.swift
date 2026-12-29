import Foundation
import Testing

#if os(macOS)
import Network
import Security
#endif
@testable import JellyfinKit
@testable import SwiftlyCore

/// What each server gets when the own one redirects.
/// Two servers on this machine; another port and another name are both another server. Only header names are looked at.
@Suite("Headers at a redirect", .serialized)
struct RedirectHeadersTests {
    private static let access = ["x-gate", "authorization", "cookie", "x-plex-token"]

    private func check(_ ask: (String) async throws -> Void) async throws {
        for name in ["127.0.0.1", "localhost"] {
            let other = try NamesOnly(goal: nil)
            let own = try NamesOnly(goal: "http://\(name):\(other.port)/moved")
            try? await ask("http://127.0.0.1:\(own.port)/in")
            #expect(try #require(own.seen.first).contains("x-gate"), "the own server gets them")
            let extra = try #require(other.seen.first, "the redirect was not followed").intersection(Self.access).sorted()
            #expect(extra.isEmpty, "to \(name)")
        }
    }

    @Test func aRequestOfTheCore() async throws {
        try await check { _ = try await Self.core($0) }
    }

    private static func core(_ address: String) async throws -> NetResponse {
        let client = URLSessionHttpClient(prepare: { $0.setValue("made-up", forHTTPHeaderField: "X-Gate") })
        return try await client.send(request: NetRequest(
            method: .get, url: address,
            headers: ["Authorization", "Cookie", "X-Plex-Token"].map { NetHeader(name: $0, value: "made-up") }, body: nil, timeoutMs: nil))
    }

    /// A request for a part stays one: without the range the other server would send the whole file.
    @Test func aPartStaysAPartAtTheOtherServer() async throws {
        let other = try NamesOnly(), own = try NamesOnly(goal: "http://localhost:\(other.port)/moved")
        _ = try await URLSessionHttpClient().send(request: NetRequest(
            method: .get, url: "http://127.0.0.1:\(own.port)/in", headers: [NetHeader(name: "Range", value: "bytes=5-9")],
            body: nil, timeoutMs: nil))
        #expect(try #require(own.seen.first).contains("range"))
        #expect(try #require(other.seen.first).contains("range"))
    }

    /// Once the way has led over another server, the shared cookies stay out as well, and none are kept.
    @Test(arguments: [false, true]) func cookiesAfterAnotherServer(_ elsewhere: Bool) async throws {
        let own = try NamesOnly(cookie: "new=made-up-2")
        let address = try #require(URL(string: "http://127.0.0.1:\(own.port)/in"))
        let configuration = URLSessionConfiguration.ephemeral
        let jar = try #require(configuration.httpCookieStorage)
        jar.setCookie(try #require(HTTPCookie(properties: [.name: "old", .value: "made-up-1", .domain: "127.0.0.1", .path: "/"])))
        let client = URLSessionHttpClient(configuration: configuration, prepare: { $0.setValue("made-up", forHTTPHeaderField: "X-Gate") })
        _ = try await client.send(request: NetRequest(
            method: .get, url: address.absoluteString, headers: [], body: nil, timeoutMs: nil, noRedirects: true, noOwnHeaders: elsewhere))
        #expect(try #require(own.seen.first).intersection(Self.access).sorted() == (elsewhere ? [] : ["cookie", "x-gate"]))
        #expect(Set((jar.cookies(for: address) ?? []).map(\.name)) == (elsewhere ? ["old"] : ["old", "new"]))
    }

    /// The core's guard asked as `URLSession` does: the system has already taken `Authorization` out.
    private func names(_ from: String, _ to: String) async throws -> Set<String> {
        let start = try #require(URL(string: from))
        var first = URLRequest(url: start)
        for name in Self.access { first.setValue("made-up", forHTTPHeaderField: name) }
        var next = first
        next.url = try #require(URL(string: to))
        next.setValue(nil, forHTTPHeaderField: "Authorization")
        let answer = try #require(HTTPURLResponse(url: start, statusCode: 302, httpVersion: nil, headerFields: nil))
        let task = URLSession.shared.dataTask(with: first)
        defer { task.cancel() }
        let sent = await RedirectGuard().urlSession(
            URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)
        return Set((sent?.allHTTPHeaderFields ?? [:]).keys.map { $0.lowercased() }).intersection(Self.access)
    }

    /// The same name moves to https, whatever the ports: still the own server.
    @Test(arguments: [("http://a.test:8096/a", "https://a.test/a"), ("http://a.test/a", "https://a.test:8443/a"),
                      ("http://a.test/a", "https://a.test/a"), ("http://a.test:80/a", "https://A.test:443/a"),
                      ("http://a.test:8096/a", "https://a.test:8096/a"), ("https://a.test/a", "https://a.test/b")])
    func toHttpsOfTheSameNameTheyGoAlong(_ from: String, _ to: String) async throws {
        #expect(try await names(from, to) == Set(Self.access))
    }

    @Test(arguments: [("https://a.test/a", "http://a.test/a"), ("https://a.test:8096/a", "http://a.test:8096/a"),
                      ("http://a.test:8096/a", "https://other.test/a"), ("http://a.test/a", "https://www.a.test/a"),
                      ("https://a.test/a", "https://a.test:8443/a")])
    func anythingElseIsAnotherServer(_ from: String, _ to: String) async throws {
        #expect(try await names(from, to).isEmpty)
    }

    /// An own header under a name the app uses, too, stays with its server; what the app says there goes along.
    @Test func anOwnHeaderUnderANameOfTheApp() async throws {
        let start = try #require(URL(string: "https://a.test/a"))
        let answer = try #require(HTTPURLResponse(url: start, statusCode: 302, httpVersion: nil, headerFields: nil))
        func agent(_ request: URLRequest, _ goal: String) async throws -> String? {
            var next = request
            next.url = try #require(URL(string: goal))
            let task = URLSession.shared.dataTask(with: request)
            defer { task.cancel() }
            return await RedirectGuard().urlSession(
                URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: next)?.value(forHTTPHeaderField: "User-Agent")
        }
        var plain = URLRequest(url: start)
        plain.setValue("app", forHTTPHeaderField: "User-Agent")
        var own = plain
        OwnHeaders.apply([OwnHeader(name: "User-Agent", value: "made-up-agent")], on: &own)
        #expect(try await agent(own, "https://a.test/b") == "made-up-agent")
        #expect(try await agent(own, "https://other.test/b") == nil)
        #expect(try await agent(plain, "https://other.test/b") == "app")
        // A download with nothing else is asked for its way, too.
        #expect(DownloadWay.headersCarryAccess(own))
        #expect(!DownloadWay.headersCarryAccess(plain))
    }

    /// The server redirects with the query unchanged: the token in it stays with the own server, too.
    @Test(arguments: [("https://other.test/a?ApiKey=made-up-1&b=a+b%2f", "https://other.test/a?b=a+b%2f"),
                      ("http://a.test/a?ApiKey=made-up-1&b=a+b%2f", "http://a.test/a?b=a+b%2f"),
                      ("https://a.test/c?ApiKey=made-up-1", "https://a.test/c?ApiKey=made-up-1")])
    func theAddressForEachServer(_ goal: String, _ expected: String) async throws {
        let start = try #require(URL(string: "https://a.test/a?ApiKey=made-up-1&b=a+b%2f"))
        let answer = try #require(HTTPURLResponse(url: start, statusCode: 302, httpVersion: nil, headerFields: nil))
        let task = URLSession.shared.dataTask(with: URLRequest(url: start))
        defer { task.cancel() }
        let sent = await RedirectGuard().urlSession(
            URLSession.shared, task: task, willPerformHTTPRedirection: answer, newRequest: URLRequest(url: try #require(URL(string: goal))))
        #expect(sent?.url?.absoluteString == expected)
    }

    /// own -> own -> another -> own: the second step still has them; once the way led elsewhere they do not come back.
    @Test func aWayOverAnotherServer() async throws {
        let own = try NamesOnly(steps: true)
        let other = try NamesOnly(goal: "http://127.0.0.1:\(own.port)/back")
        own.elsewhere = "http://localhost:\(other.port)/there"
        _ = try await Self.core("http://127.0.0.1:\(own.port)/in")
        let steps = own.seen.map { $0.intersection(Self.access) }
        try #require(steps.count == 3 && other.seen.count == 1)
        #expect(steps[0] == Set(Self.access))
        #expect(steps[1] == steps[0])
        #expect(other.seen[0].isDisjoint(with: Self.access))
        #expect(steps[2].isEmpty)
    }

    #if os(macOS)
    /// http leads to https of the same name, but nobody vouches for the certificate: not one byte is sent, and the core gets the
    /// failure it asks the user about.
    @Test func withoutAValidCertificateNothingIsSent() async throws {
        let secure = try await UntrustedServer()
        let own = try NamesOnly(goal: "https://127.0.0.1:\(secure.port)/in")
        let failure = await #expect(throws: HttpFailure.self) { try await Self.core("http://127.0.0.1:\(own.port)/in") }
        guard case .Certificate = failure else { Issue.record("not a certificate failure"); return }
        #expect(secure.connections > 0)
        #expect(secure.received == 0)
    }

    /// The question a download asks first does not send anything either.
    @Test func aDownloadWithoutAValidCertificateSendsNothing() async throws {
        let secure = try await UntrustedServer()
        let own = try NamesOnly(goal: "https://127.0.0.1:\(secure.port)/in")
        var request = URLRequest(url: try #require(URL(string: "http://127.0.0.1:\(own.port)/in")))
        request.setValue("made-up", forHTTPHeaderField: "X-Gate")
        guard case .failed = await DownloadWay.find(request) else { Issue.record("it went on"); return }
        #expect(secure.connections > 0)
        #expect(secure.received == 0)
    }
    #endif

    /// The socket of a shared session: the address each server gets.
    @Test func theSocketOfASharedSession() async throws {
        let other = try NamesOnly(), own = try NamesOnly(goal: "http://localhost:\(other.port)/socket?ApiKey=made-up-1&deviceId=d")
        try? await URLSessionWebSocketLink().connect(url: "ws://127.0.0.1:\(own.port)/socket?ApiKey=made-up-1&deviceId=d")
        #expect(own.targets == ["/socket?ApiKey=made-up-1&deviceId=d"])
        #expect(other.targets == ["/socket?deviceId=d"])
        #expect(try #require(other.seen.first).contains("sec-websocket-key"))
    }

    /// The film of the own server at another one: the player opens that address, and only the own server was asked.
    @Test(arguments: [("stream?static=true", false, false), ("master.m3u8?a=1", true, false), ("master.m3u8?LiveStreamId=l", false, true)])
    func aStreamAtAnotherServer(_ path: String, _ converted: Bool, _ live: Bool) async throws {
        let other = try NamesOnly(), own = try NamesOnly(goal: "http://localhost:\(other.port)/film?ApiKey=made-up-1&sig=a%2fb")
        let way = await StreamWay.find(
            try #require(URL(string: "http://127.0.0.1:\(own.port)/Videos/f/\(path)&ApiKey=made-up-1")), headers: ["X-Gate": "made-up"],
            converted: converted, live: live)
        #expect(way.address.absoluteString == "http://localhost:\(other.port)/film?sig=a%2fb")
        #expect(way.headers.isEmpty)
        #expect(way.elsewhere)
        #expect(own.seen.count == 1)
        #expect(try #require(own.seen.first).contains("x-gate"))
        // One byte of a file; a playlist is asked for as the player does.
        #expect(own.seen.first?.contains("range") == path.hasPrefix("stream"))
        #expect(other.seen.isEmpty)
    }

    /// The own server gives the title itself, leads to itself, refuses or is away: the player opens what it always did.
    @Test func aStreamAtTheOwnServer() async throws {
        let plain = try NamesOnly(), steps = try NamesOnly(steps: true), refusing = try NamesOnly(status: 403), broken = try NamesOnly(status: 500)
        steps.elsewhere = "/back"
        var gone: NamesOnly? = try NamesOnly()
        let away = try #require(gone?.port)
        gone = nil
        for port in [plain.port, steps.port, refusing.port, broken.port, away] {
            let address = try #require(URL(string: "http://127.0.0.1:\(port)/in?static=true&ApiKey=made-up-1"))
            let way = await StreamWay.find(address, headers: ["X-Gate": "made-up"])
            #expect(way == StreamWay(address: address, headers: ["X-Gate": "made-up"], elsewhere: false))
        }
        #expect(plain.seen.count == 1)
        #expect(steps.targets.count == 3)
    }

    /// What starts something on the server with its first request is not asked for, nor is a title without any access.
    @Test(arguments: [("live.m3u8?ApiKey=made-up-1", true, false), ("start.m3u8?X-Plex-Token=made-up-1", true, false),
                      ("stream.mp4?static=false&ApiKey=made-up-1", true, false), ("stream.ts?ApiKey=made-up-1", false, true),
                      ("index.m3u8?ApiKey=made-up-1", false, true), ("stream?static=true", false, false)])
    func aStreamThatIsNotAskedFor(_ path: String, _ converted: Bool, _ live: Bool) async throws {
        let own = try NamesOnly(goal: "http://localhost:1/film")
        let address = try #require(URL(string: "http://127.0.0.1:\(own.port)/Videos/f/\(path)"))
        let way = await StreamWay.find(address, headers: [:], converted: converted, live: live)
        #expect(way.address == address && !way.elsewhere)
        #expect(own.seen.isEmpty)
    }

    /// The test server itself: one that is gone takes no request from the next, which may stand on the same socket number.
    @Test func aServerThatIsGoneTakesNothing() async throws {
        for _ in 0 ..< 60 {
            do { _ = try NamesOnly() }
            let server = try NamesOnly()
            _ = try await URLSession.shared.data(from: try #require(URL(string: "http://127.0.0.1:\(server.port)/in")))
            #expect(server.seen.count == 1)
        }
    }

    @Test func thePictureOfADownload() async throws {
        try await check { address in
            var request = URLRequest(url: try #require(URL(string: address)))
            request.setValue("made-up", forHTTPHeaderField: "X-Gate")
            _ = await URLSessionDownloadHost.picture(request)
        }
    }
}

#if os(macOS)
/// An https server on 127.0.0.1 with a certificate nobody vouches for. Counts connections and the bytes that came through the
/// encryption: the first ones would be the request.
private final class UntrustedServer: @unchecked Sendable {
    private let listener: NWListener
    private let lock = NSLock()
    private var came = 0, bytes = 0
    var connections: Int { lock.withLock { came } }
    var received: Int { lock.withLock { bytes } }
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
            connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { [weak self] data, _, _, _ in
                self?.lock.withLock { self?.bytes += data?.count ?? 0 }
                connection.cancel()
            }
        }
        listener.start(queue: .global())
        for _ in 0 ..< 200 where port == 0 { try await Task.sleep(for: .milliseconds(10)) }
        try #require(port != 0)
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
