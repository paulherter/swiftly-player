import Foundation
import Testing
@testable import JellyfinKit
@testable import SwiftlyCore

/// The shared jar and a request that signs in or brings a session of its own.
/// A Seerr stand-in on this machine: a valid session that comes along with a sign-in stays and gets the new person, as Seerr
/// does. Names and values are made up.
@Suite("Cookies of a sign-in", .serialized)
struct SignInCookiesTests {
    private struct Asked {
        let client: URLSessionHttpClient
        let jar: HTTPCookieStorage
        let server: SeerrStandIn

        /// `again`: a sign-in that brings a valid session gets it named once more.
        init(again: Bool) throws {
            let configuration = URLSessionConfiguration.ephemeral
            jar = try #require(configuration.httpCookieStorage)
            client = URLSessionHttpClient(
                configuration: configuration, prepare: { $0.setValue("made-up", forHTTPHeaderField: "X-Gate") })
            server = try SeerrStandIn(again: again)
        }

        func ask(_ path: String, _ headers: [String: String], stored: Bool = true) async throws -> NetResponse {
            try await client.send(request: NetRequest(
                method: path == "/me" ? .get : .post, url: "http://127.0.0.1:\(server.port)\(path)",
                headers: headers.map { NetHeader(name: $0.key, value: $0.value) }, body: nil, timeoutMs: nil,
                noRedirects: true, noStoredCookies: !stored))
        }

        /// The session the answer names, if any.
        func signIn(_ person: String, stored: Bool = false) async throws -> String? {
            let answer = try await ask("/sign-in", ["X-Person": person], stored: stored)
            let set = answer.headers.first { $0.name.lowercased() == "set-cookie" }?.value
            return set.flatMap { $0.split(separator: ";").first.map(String.init) }
        }

        func name(_ session: String) async throws -> String {
            String(decoding: try await ask("/me", ["cookie": session]).body, as: UTF8.self)
        }

        var kept: [String] {
            (URL(string: "http://127.0.0.1:\(server.port)/").flatMap { jar.cookies(for: $0) } ?? []).map(\.value).sorted()
        }

        func fill(_ session: String) throws {
            let pair = session.split(separator: "=", maxSplits: 1).map(String.init)
            jar.setCookie(try #require(HTTPCookie(properties: [
                .name: pair[0], .value: pair[1], .domain: "127.0.0.1", .path: "/",
            ])))
        }
    }

    @Test(arguments: [true, false]) func eachPersonStaysWhoTheyAre(_ again: Bool) async throws {
        let seerr = try Asked(again: again)
        let demo = try #require(try await seerr.signIn("demo"))
        #expect(seerr.kept.isEmpty)
        // As it is after an earlier version: the shared jar holds the session of the first person.
        try seerr.fill(demo)
        let guest = try #require(try await seerr.signIn("guest"))
        #expect(guest != demo)
        #expect(try await seerr.name(guest) == "guest")
        #expect(try await seerr.name(demo) == "demo")
        let anew = try #require(try await seerr.signIn("demo"))
        #expect(try await seerr.name(anew) == "demo")
        #expect(try await seerr.name(guest) == "guest")
        // The own headers for the server went along every time, and the jar is as it was.
        #expect(seerr.server.seen.allSatisfy { $0["x-gate"] == "made-up" })
        #expect(seerr.server.seen.filter { $0["x-person"] != nil }.allSatisfy { $0["cookie"] == nil })
        #expect(seerr.kept == [String(demo.split(separator: "=")[1])])
    }

    /// The stand-in is worth something: with the shared jar the first person's session goes to the second.
    @Test(arguments: [true, false]) func withTheSharedJarTheSessionChangesHands(_ again: Bool) async throws {
        let seerr = try Asked(again: again)
        let demo = try #require(try await seerr.signIn("demo", stored: true))
        #expect(try await seerr.name(demo) == "demo")
        let guest = try await seerr.signIn("guest", stored: true)
        #expect(guest == (again ? demo : nil))
        #expect(try await seerr.name(demo) == "guest")
    }

    /// A full jar, with a cookie of the same name and one of another: the session of the request goes out alone.
    @Test func aSessionOfTheRequestGoesOutAlone() async throws {
        let seerr = try Asked(again: true)
        let demo = try #require(try await seerr.signIn("demo"))
        let guest = try #require(try await seerr.signIn("guest"))
        try seerr.fill(demo)
        try seerr.fill("other=made-up-9")
        let before = seerr.kept
        #expect(try await seerr.name(guest) == "guest")
        #expect(seerr.server.seen.last?["cookie"] == guest)
        #expect(seerr.kept == before)
        // A request without one still gets those of the jar: a gate in front of a server may count on it.
        _ = try await seerr.ask("/me", [:])
        #expect(try #require(seerr.server.seen.last?["cookie"]).contains("other=made-up-9"))
    }
}

/// Knows who each session belongs to; a person signs in with the header `X-Person`, `/me` answers with the name. Every answer
/// to a valid session sets another cookie as well.
private final class SeerrStandIn: @unchecked Sendable {
    /// Outlives the server: its thread holds it.
    private final class State: @unchecked Sendable {
        let lock = NSLock()
        var over = false
        var people: [String: String] = [:]
        var requests: [[String: String]] = []
    }

    let port: UInt16
    private let state = State()
    var seen: [[String: String]] { state.lock.withLock { state.requests } }

    init(again: Bool) throws {
        let grip: Plug.Handle
        (grip, port) = try #require(Plug.eavesdrop(preferred: 0))
        Thread { [state] in
            defer { Plug.close(grip) }
            while let connection = Plug.acceptConnection(grip) {
                if state.lock.withLock({ state.over }) { Plug.close(connection); return }
                Plug.readDeadline(connection, seconds: 5)
                if let request = JellyfinKit.RequestHeader.read(connection) {
                    let (cookies, body) = state.lock.withLock { () -> ([String], String) in
                        state.requests.append(request.headers)
                        let brought = (request.headers["cookie"] ?? "").components(separatedBy: "; ")
                            .first { state.people[$0] != nil }
                        guard let person = request.headers["x-person"] else {
                            return (brought == nil ? [] : ["gate=made-up"], brought.flatMap { state.people[$0] } ?? "")
                        }
                        let session = brought ?? "connect.sid=made-up-\(state.people.count)"
                        state.people[session] = person
                        return (brought == nil || again ? [session] : [], "")
                    }
                    let set = cookies.map { "Set-Cookie: \($0); Path=/\r\n" }.joined()
                    Plug.dispatch(connection, Data(
                        "HTTP/1.1 200 OK\r\n\(set)Content-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)".utf8))
                }
                Plug.close(connection)
            }
        }.start()
    }

    /// Wakes its thread, which then closes the socket itself.
    deinit { state.lock.withLock { state.over = true }; Plug.linkUp(port: port).map(Plug.close) }
}
