import Foundation
import JellyfinKit
import Synchronization
import Testing

@testable import SwiftlyCore

/// A server that answers from another address than the typed one: what goes there, and what the app keeps for it. The core runs
/// for real, with the app's HTTP client and header table; the servers are made up and nothing leaves this process.
@Suite("The address of a server that has moved", .serialized)
struct MovedAddressTests {
    /// Answers for scheme, name and port; an address with a goal leads there, path and query unchanged.
    final class Servers: URLProtocol, @unchecked Sendable {
        struct Seen: Sendable { let origin: String; let path: String; let gate: String?; let body: String }
        private static let state = Mutex<(leads: [String: String], seen: [Seen])>(([:], []))

        static func set(_ leads: [String: String]) { state.withLock { $0 = (leads, []) } }
        static var seen: [Seen] { state.withLock { $0.seen } }

        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
        override func stopLoading() {}
        override func startLoading() {
            let url = request.url!
            let origin = "\(url.scheme!)://\(url.host!)" + (url.port.map { ":\($0)" } ?? "")
            var body = request.httpBody ?? Data()
            if let stream = request.httpBodyStream {
                stream.open()
                var buffer = [UInt8](repeating: 0, count: 4096)
                while case let n = stream.read(&buffer, maxLength: buffer.count), n > 0 { body.append(buffer, count: n) }
                stream.close()
            }
            let seen = Seen(origin: origin, path: url.path, gate: request.value(forHTTPHeaderField: "X-Gate"), body: String(decoding: body, as: UTF8.self))
            let lead = Self.state.withLock { s in s.seen.append(seen); return s.leads[origin] }
            var status = 200, fields = ["Content-Type": "application/json"], text = ""
            if let lead {
                status = 307
                fields["Location"] = lead + url.path + (url.query.map { "?\($0)" } ?? "")
            } else if url.path == "/System/Info/Public" {
                text = #"{"ServerName":"Home","Version":"10.10.7","Id":"srv1","ProductName":"Jellyfin Server"}"#
            } else if url.path == "/Users/AuthenticateByName" {
                text = #"{"AccessToken":"tok","User":{"Id":"u1","Name":"anna"}}"#
            } else {
                status = 404
            }
            client?.urlProtocol(self, didReceive: HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: fields)!,
                                cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: Data(text.utf8))
            client?.urlProtocolDidFinishLoading(self)
        }
    }

    private struct Linked: Decodable { let adresse: String; let moved: ServerMoved? }
    private static let gate = [JellyfinKit.OwnHeader(name: "X-Gate", value: "made-up")]

    private func model() throws -> AccountsModel {
        // As the app does when it starts (`AppCore`).
        OwnHeaders.follow { SwiftlyCore.legacyOwnHeadersLoad(panel: String(decoding: $0, as: UTF8.self)) }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [Servers.self]
        let http = URLSessionHttpClient(configuration: configuration, prepare: { $0.ownHeadersSet() })
        return try Core(platform: FakePlatform(), secrets: FakeSecrets(), store: MemoryKeyValue(), http: http)
            .accountsModel(deviceId: "test-device", locale: "en")
    }

    /// The check as the pages make it: the headers down, the core asked, then what is kept for the address that answered.
    private func check(_ typed: String, headers: [JellyfinKit.OwnHeader], in model: AccountsModel) async throws
        -> (linked: Linked, kept: [JellyfinKit.OwnHeader]?, address: URL)
    {
        let down = CheckHeaders(headers, for: [try #require(URL(string: typed))])
        let text = try await model.legacyLogin().onboardingConnect(address: typed, headers: "[]")
        let linked = try JSONDecoder().decode(Linked.self, from: Data(text.utf8))
        let address = try #require(URL(string: linked.adresse))
        return (linked, down.settled(at: address, moved: linked.moved), address)
    }

    @Test(arguments: [("http://a.moved.example", "https://a.moved.example"), ("http://b.moved.example:8096", "https://b.moved.example:8920")])
    func toHttpsOfTheSameNameTheHeadersGoAlong(_ typed: String, _ to: String) async throws {
        Servers.set([typed: to])
        let (linked, kept, address) = try await check(typed, headers: Self.gate, in: try model())
        #expect(linked.adresse == to)
        #expect(linked.moved == ServerMoved(from: typed, to: to, ask: false, ownHeaders: true))
        #expect(kept == Self.gate)
        let there = Servers.seen.filter { $0.origin == to }
        #expect(!there.isEmpty && there.allSatisfy { $0.gate == "made-up" })
        // The typed address keeps nothing: it is not the one that is stored.
        #expect(OwnHeaders.registered(for: try #require(URL(string: typed))).isEmpty)
        #expect(OwnHeaders.registered(for: address).isEmpty, "the page stores them")
    }

    /// Headers saved earlier for the old address, none typed.
    @Test func savedHeadersGoAlongToo() async throws {
        let old = try #require(URL(string: "http://c.moved.example"))
        Servers.set(["http://c.moved.example": "https://c.moved.example"])
        let model = try model()
        OwnHeaders.setDown(Self.gate, for: old)
        defer { OwnHeaders.setDown([], for: old) }
        let (_, kept, _) = try await check("http://c.moved.example", headers: [], in: model)
        #expect(kept == Self.gate)
        #expect(OwnHeaders.registered(for: old) == Self.gate)
        #expect(Servers.seen.allSatisfy { $0.gate == "made-up" })
    }

    /// The same name on another https port is taken as the new address, but it is another server for the headers.
    @Test func atAnotherPortTheHeadersStayBehind() async throws {
        Servers.set(["https://d.moved.example": "https://d.moved.example:8443"])
        let (linked, kept, address) = try await check("https://d.moved.example", headers: Self.gate, in: try model())
        #expect(linked.adresse == "https://d.moved.example:8443")
        #expect(linked.moved?.ownHeaders == false)
        #expect(kept == nil)
        #expect(OwnHeaders.registered(for: address).isEmpty)
        #expect(Servers.seen.filter { $0.origin.hasSuffix(":8443") }.allSatisfy { $0.gate == nil })
        #expect(Servers.seen.contains { $0.origin.hasSuffix(":8443") })
    }

    /// Another name is only reported: the address stays the typed one, and a sign-in there sends the password nowhere else.
    @Test func anotherNameGetsNeitherHeadersNorPassword() async throws {
        Servers.set(["https://e.moved.example": "https://other.example"])
        let model = try model()
        let (linked, kept, _) = try await check("https://e.moved.example", headers: Self.gate, in: model)
        #expect(linked.adresse == "https://e.moved.example")
        #expect(linked.moved?.ask == true)
        #expect(kept == nil)
        await #expect(throws: (any Error).self) {
            _ = try await model.signIn(address: linked.adresse, kind: .jellyfin, user: "anna", password: "made-up-3")
        }
        #expect(Servers.seen.contains { $0.origin == "https://e.moved.example" && $0.body.contains("made-up-3") })
        #expect(Servers.seen.filter { $0.origin == "https://other.example" }.allSatisfy { $0.gate == nil && !$0.body.contains("made-up-3") })
    }

    /// The whole check of the sign-in pages names the move as well.
    @Test func theServerCheckNamesTheMove() async throws {
        Servers.set(["http://f.moved.example": "https://f.moved.example", "https://g.moved.example": "https://other.example"])
        let model = try model()
        for kind in [SwiftlyCore.ServerKind.jellyfin, .emby] {
            let own = try await model.checkServer(address: "http://f.moved.example", kind: kind)
            #expect(own.moved?.to == "https://f.moved.example" && own.moved?.ask == false)
            let other = try await model.checkServer(address: "https://g.moved.example", kind: kind)
            #expect(other.moved?.ask == true)
        }
    }

    /// A known account that signs in again where the server answers now stays the one it was: saved under the address it had,
    /// with the headers typed for this check, and nothing is left at the other address.
    @Test func aKnownAccountKeepsItsAddress() async throws {
        let old = "http://i.moved.example", new = "https://i.moved.example"
        let oldURL = try #require(URL(string: old))
        Servers.set([:])
        let model = try model()
        _ = try await model.signIn(address: old, kind: .jellyfin, user: "anna", password: "made-up-3")
        let key = try #require(model.accounts().first?.key)
        Servers.set([old: new])
        let down = CheckHeaders(Self.gate, for: [oldURL])
        let text = try await model.legacyLogin().onboardingConnect(address: old, headers: "[]")
        let linked = try JSONDecoder().decode(Linked.self, from: Data(text.utf8))
        let address = try #require(URL(string: linked.adresse))
        OwnHeaders.setDown(try #require(down.settled(at: address, moved: linked.moved)), for: address)
        defer { for at in [oldURL, address] { OwnHeaders.setDown([], for: at) } }
        let from = try #require(down.signInFrom(linked.moved))
        #expect(from.asked == old && from.typed.map(\.name) == ["X-Gate"])
        let signed = try await model.signIn(address: linked.adresse, kind: .jellyfin, user: "anna", password: "made-up-3", from: from)
        #expect(signed.savedAddress(asked: address) == oldURL)
        #expect(model.accounts().map(\.key) == [key])
        for (headers, at) in signed.headersToStore(asked: address, from: from, accounts: model.accounts().map(\.serverUrl)) {
            OwnHeaders.setDown(headers, for: at)
        }
        #expect(OwnHeaders.registered(for: oldURL) == Self.gate)
        #expect(OwnHeaders.registered(for: address).isEmpty)
    }

    /// The same for an account the server refused: only its row "sign in again" is left, and that names the address.
    @Test func aRefusedAccountKeepsItsAddress() async throws {
        let old = "http://j.moved.example", new = "https://j.moved.example"
        Servers.set([:])
        let model = try model()
        _ = try await model.signIn(address: old, kind: .jellyfin, user: "anna", password: "made-up-4")
        let key = try #require(model.accounts().first?.key)
        _ = try model.remove(key: key)
        model.noteRefused(kind: .jellyfin, serverUrl: old, userName: "anna")
        #expect(model.accounts().isEmpty)
        Servers.set([old: new])
        let down = CheckHeaders([], for: [try #require(URL(string: old))])
        let text = try await model.legacyLogin().onboardingConnect(address: old, headers: "[]")
        let linked = try JSONDecoder().decode(Linked.self, from: Data(text.utf8))
        let from = try #require(down.signInFrom(linked.moved))
        let signed = try await model.signIn(address: linked.adresse, kind: .jellyfin, user: "anna", password: "made-up-4", from: from)
        #expect(signed.savedAddress(asked: try #require(URL(string: linked.adresse))).absoluteString == old)
        #expect(model.accounts().map(\.key) == [key])
        #expect(model.signInRows(elsewhere: []).isEmpty)
    }

    /// The core forgets the headers of a server nobody needs any more together with the app.
    @Test func forgottenHeadersAreGoneInTheCoreToo() throws {
        let address = "http://k.moved.example", server = try #require(URL(string: address))
        _ = try model()
        OwnHeaders.setDown(Self.gate, for: server)
        #expect(SwiftlyCore.legacyOwnHeadersNames(address: address).contains("X-Gate"))
        #expect(OwnHeaders.forget(server, others: []))
        #expect(!SwiftlyCore.legacyOwnHeadersNames(address: address).contains("X-Gate"))
    }

    /// What is stored after a sign-in, and where.
    @Test func headersAfterASignIn() throws {
        let asked = try #require(URL(string: "https://j.moved.example")), saved = "http://j.moved.example"
        func signed(_ address: String) -> SwiftlyCore.SignedIn {
            SignedIn(account: AccountRef(baseUrl: address, userId: "u1", token: "tok", serverKind: .jellyfin, deviceId: "d"),
                     wasSwitch: true, newServer: false)
        }
        func stored(_ address: String, _ typed: [SwiftlyCore.OwnHeader]?, _ accounts: [String] = []) -> [String] {
            signed(address).headersToStore(asked: asked, from: typed.map { SignInFrom(asked: saved, typed: $0) }, accounts: accounts)
                .map { "\($0.address.absoluteString) \($0.headers.map(\.name))" }
        }
        let typed = [SwiftlyCore.OwnHeader(name: "X-Gate", value: "made-up")]
        #expect(signed("").savedAddress(asked: asked) == asked)
        #expect(stored(saved, typed, [saved]) == [#"http://j.moved.example ["X-Gate"]"#, "https://j.moved.example []"])
        // Nothing typed: what the account has stays. Another account lives at the new address: its headers stay.
        #expect(stored(saved, [], [saved]) == ["https://j.moved.example []"])
        #expect(stored(saved, typed, [saved, "https://j.moved.example/"]) == [#"http://j.moved.example ["X-Gate"]"#])
        // Saved where it signed in, or no move: the check has stored them already.
        #expect(stored("https://j.moved.example/", typed).isEmpty)
        #expect(stored(saved, nil).isEmpty)
    }

    /// No move: typed headers are kept for the address, and a check that found nothing leaves the table as it was.
    @Test func withoutAMove() throws {
        let address = try #require(URL(string: "https://h.moved.example"))
        let before = [JellyfinKit.OwnHeader(name: "X-Old", value: "made-up-0")]
        OwnHeaders.setDown(before, for: address)
        defer { OwnHeaders.setDown([], for: address) }
        let check = CheckHeaders(Self.gate, for: [address])
        #expect(OwnHeaders.registered(for: address) == Self.gate)
        check.undo()
        #expect(OwnHeaders.registered(for: address) == before)
        #expect(CheckHeaders(Self.gate, for: [address]).settled(at: address, moved: nil) == Self.gate)
        #expect(CheckHeaders([], for: [address]).settled(at: address, moved: nil) == nil)
    }
}
