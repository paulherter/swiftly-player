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

    private static let list = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\nseg/0.ts\n/root/1.ts"

    /// What the player reads of a playlist it asks for with a range.
    private func rows(of address: URL) async throws -> [String] {
        var request = URLRequest(url: address)
        request.setValue("bytes=0-", forHTTPHeaderField: "Range")
        let (data, answer) = try await URLSession.shared.data(for: request)
        #expect((answer as? HTTPURLResponse)?.statusCode == 200)
        return String(decoding: data, as: UTF8.self).components(separatedBy: "\n")
    }

    /// A playlist that came from another server names its pieces from there: the player fetches them there itself.
    @Test func aPlaylistFromAnotherServerKeepsItsPiecesThere() async throws {
        let list = Self.list
        let other = try Listener { _ in (200, ["Content-Type": "application/vnd.apple.mpegurl"], Data(list.utf8)) }
        let goal = "http://127.0.0.1:\(other.port)/live/main.m3u8"
        let own = try Listener { _ in (302, ["Location": goal], Data()) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let got = try await rows(of: forwarder.address(for: base.appendingPathComponent("Videos/1/main.m3u8")))
        #expect(got == ["#EXTM3U", "#EXT-X-MAP:URI=\"http://127.0.0.1:\(other.port)/live/init.mp4\"",
                         "http://127.0.0.1:\(other.port)/live/seg/0.ts", "http://127.0.0.1:\(other.port)/root/1.ts"])
        #expect(own.seen.map { $0.contains("range") } == [false])
        #expect(other.seen.allSatisfy { $0.isDisjoint(with: Self.access) })
    }

    /// The same server, another folder: the pieces lie next to the list that answered, and go on with the headers.
    @Test func aPlaylistFromAnotherFolderNamesItsPiecesFromThere() async throws {
        let list = Self.list
        let own = try Listener { path in
            path == "/moved/main.m3u8" ? (200, [:], Data(list.utf8)) : (302, ["Location": "/moved/main.m3u8"], Data())
        }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let asked = forwarder.address(for: base.appendingPathComponent("a/main.m3u8"))
        let here = "http://127.0.0.1:\(forwarder.currentPort)/\(asked.pathComponents[1])"
        let got = try await rows(of: asked)
        #expect(got == ["#EXTM3U", "#EXT-X-MAP:URI=\"\(here)/moved/init.mp4\"", "\(here)/moved/seg/0.ts", "\(here)/root/1.ts"])
        #expect(own.seen.map { $0.contains("x-gate") } == [true, true])
    }

    /// The own server went to https on the way: its pieces are asked for where the headers belong. No request goes out.
    @Test func aPlaylistOfTheOwnServerOnHttpsKeepsTheHeaders() throws {
        let asked = try #require(URL(string: "http://jf.guard.test:8096/a/main.m3u8"))
        let from = try #require(URL(string: "https://jf.guard.test/a/main.m3u8"))
        let base = try #require(URL(string: "http://jf.guard.test:8096"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let mark = forwarder.address(for: asked).pathComponents[1]
        let text = forwarder.listWrite("0.ts?a=1\nhttps://other.guard.test/1.ts", mark: mark, asked: asked, from: from)
        let here = "http://127.0.0.1:\(forwarder.currentPort)"
        #expect(text == "\(here)/\(mark)/a/0.ts?a=1\nhttps://other.guard.test/1.ts")
        #expect(forwarder.target(for: "/\(mark)/a/0.ts?a=1")?.url.absoluteString == "http://jf.guard.test:8096/a/0.ts?a=1")
    }

    /// Its lines may end in either way: every address in it is written anew.
    @Test func aPlaylistWithOtherLineEnds() throws {
        let asked = try #require(URL(string: "http://jf.guard.test:8096/a/main.m3u8"))
        let from = try #require(URL(string: "https://other.guard.test/live/main.m3u8"))
        let text = StreamForwarder().listWrite("#EXTM3U\r\n#EXT-X-MAP:URI=\"init.mp4\"\r\n0.ts\r\n/1.ts\r\n", mark: "mark", asked: asked,
                                               from: from, elsewhere: true)
        #expect(text == "#EXTM3U\r\n#EXT-X-MAP:URI=\"https://other.guard.test/live/init.mp4\"\r\n"
            + "https://other.guard.test/live/0.ts\r\nhttps://other.guard.test/1.ts\r\n")
    }

    /// Another server's list may name the own one: the player opens that itself, and nothing goes along.
    @Test func aPlaylistFromAnotherServerOpensNothingAtTheOwnOne() async throws {
        let way = Way()
        let other = try Listener { _ in (200, [:], Data("#EXTM3U\n\(way.back)/private/0.ts".utf8)) }
        let goal = "http://127.0.0.1:\(other.port)/main.m3u8"
        let own = try Listener { _ in (302, ["Location": goal], Data()) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        way.back = base.absoluteString
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let got = try await rows(of: forwarder.address(for: base.appendingPathComponent("main.m3u8")))
        #expect(got == ["#EXTM3U", "\(base.absoluteString)/private/0.ts"])
    }

    /// The same when neither its type nor its name says that it is a list: it is known by its beginning.
    @Test func aPlaylistWithoutATypeOrANameIsOneAllTheSame() async throws {
        let way = Way()
        let other = try Listener { _ in
            (200, ["Content-Type": "application/octet-stream"], Data("\u{FEFF}\r\n#EXTM3U\n\(way.back)/private/0.ts\n1.ts".utf8))
        }
        let there = "http://127.0.0.1:\(other.port)"
        let own = try Listener { _ in (302, ["Location": "\(there)/watch"], Data()) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        way.back = base.absoluteString
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let got = try await rows(of: forwarder.address(for: base.appendingPathComponent("film")))
        #expect(got.suffix(2) == ["\(base.absoluteString)/private/0.ts", "\(there)/1.ts"])
    }

    /// Of a part of a list nothing goes to the player: it cannot be rewritten.
    @Test func aPartOfAPlaylistIsNotPassedOn() async throws {
        let own = try Listener { _ in (206, ["Content-Range": "bytes 0-19/400"], Data("#EXTM3U\nhttp://a.test".utf8.prefix(20))) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        var request = URLRequest(url: forwarder.address(for: base.appendingPathComponent("film")))
        request.setValue("bytes=0-19", forHTTPHeaderField: "Range")
        let (data, answer) = try await URLSession.shared.data(for: request)
        #expect((answer as? HTTPURLResponse)?.statusCode == 502)
        #expect(data.isEmpty)
    }

    @Test func aPlaylistIsKnownByItsBeginning() {
        for yes in ["#EXTM3U", "\r\n #EXTM3U\n", "\u{FEFF}#EXTM3U\n#EXTINF:4,"] {
            let bytes = Array(yes.utf8)
            #expect(StreamForwarder.startsList(bytes) == true)
            // However the pieces of the body fall.
            let whole = (bytes.firstIndex(of: UInt8(ascii: "U")) ?? 0) + 1
            for n in 0..<whole { #expect(StreamForwarder.startsList(Array(bytes.prefix(n))) == nil, "\(n)") }
        }
        for no in ["#EXTINF:4,", "the film", "1\n00:00:01,000", "\u{FEFF}1", String(repeating: " ", count: 64)] {
            #expect(StreamForwarder.startsList(Array(no.utf8)) == false)
        }
    }

    /// Over another server and back, even to the same address: the own one gets nothing any more, for its list and what that names.
    @Test func aPlaylistOnTheWayBackBringsNothingAlong() async throws {
        let way = Way(), list = Self.list
        let other = try Listener { _ in (302, ["Location": way.back], Data()) }
        let goal = "http://127.0.0.1:\(other.port)/"
        let asked = Followed(URLRequest(url: try #require(URL(string: goal))))
        let own = try Listener { _ in
            if asked.request == nil { return (200, [:], Data(list.utf8)) }
            asked.request = nil
            return (302, ["Location": goal], Data())
        }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        way.back = "\(base.absoluteString)/a/main.m3u8"
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let got = try await rows(of: forwarder.address(for: try #require(URL(string: way.back))))
        let there = base.absoluteString
        #expect(got == ["#EXTM3U", "#EXT-X-MAP:URI=\"\(there)/a/init.mp4\"", "\(there)/a/seg/0.ts", "\(there)/root/1.ts"])
        #expect(own.seen.map { $0.contains("x-gate") } == [true, false])
    }

    /// The own server names an address elsewhere and puts the sign-in there, too: it is left out, everything else stays.
    @Test func aPlaylistGivesNoSignInToAnotherServer() throws {
        let asked = try #require(URL(string: "https://jf.guard.test/a/main.m3u8?ApiKey=made-up-1"))
        let forwarder = StreamForwarder(signIns: true)
        defer { forwarder.end() }
        let mark = forwarder.address(for: asked).pathComponents[1]
        let text = forwarder.listWrite("""
        0.ts
        //jf.guard.test/1.ts
        https://other.guard.test/2.ts?a=b+c%2f&ApiKey=made-up-1&z=1
        http://jf.guard.test/3.ts?ApiKey=made-up-1
        https://other.guard.test/4.ts?token=made-up-2
        """, mark: mark, asked: asked, from: asked, sent: URLRequest(url: asked))
        let here = "http://127.0.0.1:\(forwarder.currentPort)/\(mark)"
        #expect(text.components(separatedBy: "\n") == [
            "0.ts", "\(here)/1.ts", "https://other.guard.test/2.ts?a=b+c%2f&z=1", "http://jf.guard.test/3.ts",
            "https://other.guard.test/4.ts?token=made-up-2",
        ])
    }

    /// The playlist came over https and names a piece over http, or one at another server. There are own headers for all of them;
    /// the player fetches such a piece itself, with nothing.
    @Test func aPieceOutsideTheOwnServerGetsNoOwnHeaders() throws {
        let own = try ["https://jf.guard.test", "http://jf.guard.test", "http://jf.guard.test:443", "https://other.guard.test"]
            .map { try #require(URL(string: $0)) }
        for base in own { OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base) }
        defer { for base in own { OwnHeaders.setDown([], for: base) } }
        let asked = own[0].appendingPathComponent("main.m3u8")
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        let mark = forwarder.address(for: asked).pathComponents[1]
        let outside = ["http://jf.guard.test/1.ts", "http://jf.guard.test:443/2.ts", "https://other.guard.test/3.ts"]
        let text = forwarder.listWrite((outside + ["https://jf.guard.test/4.ts"]).joined(separator: "\n"), mark: mark, asked: asked,
                                       from: asked, sent: URLRequest(url: asked))
        #expect(text.components(separatedBy: "\n") == outside + ["http://127.0.0.1:\(forwarder.currentPort)/\(mark)/4.ts"])
    }

    /// With the sign-ins switched on, an address that carries one goes through, also without own headers; off, it stays.
    @Test func anAddressWithASignInGoesThroughWhenSwitchedOn() async throws {
        let other = try Listener { _ in (200, [:], Data("{}".utf8)) }
        let goal = "http://127.0.0.1:\(other.port)/moved"
        let own = try Listener { _ in (302, ["Location": goal], Data()) }
        let base = "http://127.0.0.1:\(own.port)/a.mkv"
        let signed = try #require(URL(string: base + "?ApiKey=made-up-1")), plain = try #require(URL(string: base))
        let off = StreamForwarder(), on = StreamForwarder(signIns: true)
        defer { on.end() }
        #expect(off.address(for: signed) == signed)
        #expect(off.currentPort == 0)
        #expect(on.address(for: plain) == plain)
        let address = on.address(for: signed)
        #expect(address.port.map(UInt16.init) == on.currentPort)
        _ = try await URLSession.shared.data(from: address)
        #expect(own.seen.count == 1)
        #expect(other.seen.count == 1)
    }

    /// An own header under a name the app uses, too: another server gets the app's value, the own one keeps the user's.
    @Test func anOwnHeaderUnderANameOfTheAppStaysWithItsServer() async throws {
        let agents = Agents()
        let other = try Listener { _ in (200, [:], Data("{}".utf8)) } heard: { agents.other.append($0["user-agent"]) }
        let goal = "http://127.0.0.1:\(other.port)/moved"
        let own = try Listener { _ in (302, ["Location": goal], Data()) } heard: { agents.own.append($0["user-agent"]) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "User-Agent", value: "made-up-agent")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let file = base.appendingPathComponent("a.mkv")
        _ = try await URLSession.shared.guardedData(for: .withOwnHeaders(file))
        let forwarder = StreamForwarder()
        defer { forwarder.end() }
        var player = URLRequest(url: forwarder.address(for: file))
        player.setValue("player", forHTTPHeaderField: "User-Agent")
        _ = try await URLSession.shared.data(for: player)
        #expect(agents.own == ["made-up-agent", "made-up-agent"])
        #expect(agents.other.count == 2)
        #expect(!agents.other.contains("made-up-agent"))
        #expect(agents.other.last == "player")
    }

    /// The cookies the app keeps for this name stay out: they would go to every port of it, after a redirect too.
    @Test func theCookiesOfTheAppStayOut() async throws {
        let cookie = try #require(HTTPCookie(properties: [.name: "made-up", .value: "made-up-value", .domain: "127.0.0.1", .path: "/"]))
        HTTPCookieStorage.shared.setCookie(cookie)
        defer { HTTPCookieStorage.shared.deleteCookie(cookie) }
        let (own, other) = try await redirected(to: "127.0.0.1") { base in
            let forwarder = StreamForwarder()
            defer { forwarder.end() }
            // The player's own request to the forwarder would carry it as well; it is not passed on.
            _ = try await URLSession.shared.data(from: forwarder.address(for: base.appendingPathComponent("a.mkv")))
        }
        #expect(!own.contains("cookie"))
        #expect(!other.contains("cookie"))
    }

    /// The forwarder ends with its player: nobody listens any more, and it hands out no address.
    @Test func theForwarderEndsWithItsPlayer() async throws {
        let own = try Listener { _ in (200, [:], Data("{}".utf8)) }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: base)
        defer { OwnHeaders.setDown([], for: base) }
        let forwarder = StreamForwarder()
        let file = base.appendingPathComponent("a.mkv"), address = forwarder.address(for: file)
        _ = try await URLSession.shared.data(from: address)
        let port = forwarder.currentPort
        #expect(port != 0)
        forwarder.end()
        forwarder.end()
        for _ in 0..<100 where forwarder.currentPort != 0 { try await Task.sleep(for: .milliseconds(20)) }
        #expect(forwarder.currentPort == 0)
        #expect(Plug.linkUp(port: port) == nil)
        #expect(forwarder.address(for: file) == file)
        #expect(own.seen.count == 1)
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
            session.askDelegate(task, answered: answer, next: next) { sent.request = $0 }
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
        session.askDelegate(task, answered: answer, next: next) { sent.request = $0 }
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
            session.askDelegate(task, answered: answer, next: next) { sent.request = $0 }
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
                session.askDelegate(task, answered: answer, next: next) { sent.request = $0 }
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

    // MARK: Whose 401 it is

    /// Counts how often the app would be told to look into the sign-in.
    private final class Told: @unchecked Sendable {
        private let lock = NSLock()
        private var n = 0
        var count: Int { lock.withLock { n } }
        func next() { lock.withLock { n += 1 } }
    }

    /// Whether the sign-in still counts, and how often the app was told while two pages asked.
    private func signIn(at base: URL, _ kind: ServerKind, over session: URLSession = .localNetworkCapable) async -> (applies: Bool, told: Int) {
        let told = Told()
        if kind == .plex {
            let plex = PlexClient(baseURL: base, token: "made-up",
                                  identity: PlexIdentity(clientID: "c", platform: "macOS", device: "Mac", deviceName: "Test"),
                                  urlSession: session)
            await plex.onUnauthorized { told.next() }
            for _ in 0..<2 { _ = try? await plex.userViews(); await plex.unauthorizedHandled() }
            return (await plex.sessionAppliesStill(), told.count)
        }
        let client = JellyfinClient(baseURL: base, deviceID: "d", deviceName: "Test", clientVersion: "1", urlSession: session)
        await client.setSession(Session(accessToken: "made-up", userID: "u1", userName: "Test", serverURL: base, kind: kind))
        await client.onUnauthorized { told.next() }
        for _ in 0..<2 { _ = try? await client.userViews(); await client.unauthorizedHandled() }
        return (await client.sessionAppliesStill(), told.count)
    }

    /// The other server never got the sign-in: its 401 says nothing about it, and nobody has to ask again.
    @Test(arguments: [ServerKind.jellyfin, .emby, .plex], [301, 302, 303, 307, 308])
    func anothers401IsNoRefusal(_ kind: ServerKind, _ status: Int) async throws {
        let other = try Listener { _ in (401, [:], Data()) }
        let own = try Listener { path in (status, ["Location": "http://localhost:\(other.port)\(path)"], Data()) }
        let (applies, told) = await signIn(at: try #require(URL(string: "http://127.0.0.1:\(own.port)")), kind)
        #expect(!other.seen.isEmpty, "the redirect was followed")
        #expect(applies)
        #expect(told == 0)
    }

    /// own -> another -> own: the own server says 401 because the sign-in stayed behind on the way.
    @Test(arguments: [ServerKind.jellyfin, .emby, .plex])
    func a401AfterAWayOverAnotherServerIsNoRefusal(_ kind: ServerKind) async throws {
        let way = Way()
        let other = try Listener { _ in (302, ["Location": way.back], Data()) }
        let own = try Listener { path in
            path == "/back" ? (401, [:], Data()) : (302, ["Location": "http://localhost:\(other.port)/there"], Data())
        }
        way.back = "http://127.0.0.1:\(own.port)/back"
        let (applies, told) = await signIn(at: try #require(URL(string: "http://127.0.0.1:\(own.port)")), kind)
        #expect(!other.seen.isEmpty, "the way led there")
        #expect(applies)
        #expect(told == 0)
    }

    /// The own server's 401 still counts, at once and after a redirect on the same server.
    @Test(arguments: [ServerKind.jellyfin, .emby, .plex], [false, true])
    func theOwnServers401Counts(_ kind: ServerKind, _ redirected: Bool) async throws {
        let own = try Listener { path in
            redirected && !path.hasPrefix("/moved") ? (301, ["Location": "/moved"], Data()) : (401, [:], Data())
        }
        let (applies, told) = await signIn(at: try #require(URL(string: "http://127.0.0.1:\(own.port)")), kind)
        #expect(!applies)
        #expect(told > 0)
    }

    /// The calls of a page that change something at the server.
    private func changes(at base: URL, _ kind: ServerKind) async -> [(String, () async throws -> Void)] {
        let server: any MediaServer
        if kind == .plex {
            server = PlexClient(baseURL: base, token: "made-up",
                                identity: PlexIdentity(clientID: "c", platform: "macOS", device: "Mac", deviceName: "Test"))
        } else {
            let client = JellyfinClient(baseURL: base, deviceID: "d", deviceName: "Test", clientVersion: "1")
            await client.setSession(Session(accessToken: "made-up", userID: "u1", userName: "Test", serverURL: base, kind: kind))
            server = client
        }
        var calls: [(String, () async throws -> Void)] = [
            ("watched", { try await server.setWatched(itemID: "7", an: true) }),
            ("not watched", { try await server.setWatched(itemID: "7", an: false) }),
        ]
        if kind != .plex {
            calls.append(("remembered", { try await server.setWatchlist(itemID: "7", an: true) }))
            calls.append(("not remembered", { try await server.setWatchlist(itemID: "7", an: false) }))
        }
        return calls
    }

    /// Whatever another server says to a change, the server asked has not answered.
    @Test(arguments: [ServerKind.jellyfin, .emby, .plex], [301, 302, 307, 308])
    func anothersAnswerToAChangeDoesNotCount(_ kind: ServerKind, _ status: Int) async throws {
        for says in [200, 401, 404] {
            let other = try Listener { _ in (says, [:], Data("{}".utf8)) }
            let own = try Listener { path in (status, ["Location": "http://localhost:\(other.port)\(path)"], Data()) }
            let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
            for (name, change) in await changes(at: base, kind) {
                do {
                    try await change()
                    Issue.record("\(name) counted as done, \(status) \(says)")
                } catch JellyfinError.transport {
                    // No answer: the page takes its tick back.
                } catch {
                    Issue.record("\(name): \(error), \(status) \(says)")
                }
            }
            #expect(!other.seen.isEmpty, "the redirect was followed")
        }
    }

    /// The own server's answer counts, at once and after a redirect on the same server.
    @Test(arguments: [ServerKind.jellyfin, .emby, .plex], [false, true])
    func theOwnServersAnswerToAChangeCounts(_ kind: ServerKind, _ redirected: Bool) async throws {
        let own = try Listener { path in
            redirected && !path.hasPrefix("/moved") ? (307, ["Location": "/moved"], Data()) : (200, [:], Data("{}".utf8))
        }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        for (_, change) in await changes(at: base, kind) { try await change() }
    }

    /// A report left over is dropped only when the server asked does not know the title.
    @Test(arguments: [ServerKind.jellyfin, .emby], [false, true])
    func aReportLeftOverIsDroppedByTheOwnServersAnswerOnly(_ kind: ServerKind, _ elsewhere: Bool) async throws {
        let other = try Listener { _ in (404, [:], Data()) }
        let own = try Listener { path in
            elsewhere ? (302, ["Location": "http://localhost:\(other.port)\(path)"], Data()) : (404, [:], Data())
        }
        let base = try #require(URL(string: "http://127.0.0.1:\(own.port)"))
        let client = JellyfinClient(baseURL: base, deviceID: "d", deviceName: "Test", clientVersion: "1")
        await client.setSession(Session(accessToken: "made-up", userID: "u1", userName: "Test", serverURL: base, kind: kind))
        let report = PendingReport(itemID: "f1", account: "u1", ticks: 1, moment: Date())
        let settled = await client.reportLater([report])
        #expect(settled == (elsewhere ? [] : [report.id]))
    }

    #if os(macOS)
    /// Also when it has moved to https.
    @available(macOS 15, *)
    @Test(arguments: [ServerKind.jellyfin, .emby, .plex])
    func theOwnServers401CountsOverHttps(_ kind: ServerKind) async throws {
        let secure = try await UntrustedServer(status: 401)
        let own = try Listener { path in (301, ["Location": "https://127.0.0.1:\(secure.port)\(path)"], Data()) }
        let session = URLSession(configuration: .ephemeral, delegate: Trusting(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (applies, _) = await signIn(at: try #require(URL(string: "http://127.0.0.1:\(own.port)")), kind, over: session)
        #expect(!secure.text.isEmpty, "it was asked over https")
        #expect(!applies)
    }
    #endif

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

private extension URLSession {
    /// Puts a redirect to the session's own delegate, as the system does. Its method is optional on Apple's systems and always there on
    /// Linux, so `?` after its name does not build there.
    func askDelegate(_ task: URLSessionTask, answered: HTTPURLResponse, next: URLRequest,
                     then: @escaping @Sendable (URLRequest?) -> Void) {
        let own = delegate as? any URLSessionTaskDelegate
        #if canImport(FoundationNetworking)
        own?.urlSession(self, task: task, willPerformHTTPRedirection: answered, newRequest: next, completionHandler: then)
        #else
        own?.urlSession?(self, task: task, willPerformHTTPRedirection: answered, newRequest: next, completionHandler: then)
        #endif
    }
}

/// Whether a test server has ended.
private final class Over: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false
    func withLock<T>(_ work: (inout Bool) -> T) -> T { lock.withLock { work(&value) } }
}

/// A server on 127.0.0.1 that writes down the names of the headers of every request.
/// What the servers of one test were told as `User-Agent`; written before each answer, read after it.
private final class Agents: @unchecked Sendable { var own: [String?] = [], other: [String?] = [] }

private final class Listener: @unchecked Sendable {
    let port: UInt16
    private let over = Over()
    private let lock = NSLock()
    private var requests: [Set<String>] = []
    var seen: [Set<String>] { lock.withLock { requests } }

    init(answer: @escaping @Sendable (String) -> (Int, [String: String], Data),
         heard: @escaping @Sendable ([String: String]) -> Void = { _ in }) throws {
        let grip: Plug.Handle
        (grip, port) = try #require(Plug.eavesdrop(preferred: 0))
        Thread { [weak self, over] in
            defer { Plug.close(grip) }
            while let connection = Plug.acceptConnection(grip) {
                if over.withLock({ $0 }) { Plug.close(connection); return }
                Plug.readDeadline(connection, seconds: 5)
                if let request = RequestHeader.read(connection) {
                    self?.lock.withLock { self?.requests.append(Set(request.headers.keys)) }
                    heard(request.headers)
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
    /// What it answers with, nothing when it only listens.
    private let status: Int?
    var connections: Int { lock.withLock { came } }
    var received: Int { lock.withLock { bytes } }
    /// What came, as text.
    var text: String { lock.withLock { String(decoding: all, as: UTF8.self) } }
    var port: UInt16 { listener.port?.rawValue ?? 0 }

    init(status: Int? = nil) async throws {
        self.status = status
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
            if first, let status {
                connection.send(content: Data("HTTP/1.1 \(status) Answer\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".utf8), completion: .idempotent)
            }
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
