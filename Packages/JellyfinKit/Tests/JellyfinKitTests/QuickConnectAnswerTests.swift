import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import JellyfinKit

/// The servers' own answers to a Quick Connect code: Jellyfin says 404 for a code it does not know and a 401 with a sentence
/// for Quick Connect switched off, the Engine a 401 without a word for a wrong code.
@Suite("Quick Connect: the server's answers")
struct QuickConnectAnswerTests {

    /// The host name says what is answered.
    final class Answers: URLProtocol, @unchecked Sendable {
        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for r: URLRequest) -> URLRequest { r }
        override func startLoading() {
            let url = request.url!
            let user = url.path.contains("/Users/")
            if user, url.host == "lost.test" {
                client?.urlProtocol(self, didFailWithError: URLError(.networkConnectionLost))
                return
            }
            let (status, body): (Int, String) = switch (url.host ?? "", user) {
            case ("unknown.test", false): (404, "Error processing request.")
            case ("off.test", false): (401, "\"Quick connect is disabled\"")
            case ("plain.test", false): (401, "Quick connect is disabled")
            case ("engine.test", true): (200, #"{"Id":"U1"}"#)
            case ("unclear.test", true): (200, "{}")
            case ("busy.test", true): (503, "")
            default: (401, "")
            }
            let reply = HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)!
            client?.urlProtocol(self, didReceive: reply, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: Data(body.utf8))
            client?.urlProtocolDidFinishLoading(self)
        }
        override func stopLoading() {}
    }

    actor Told {
        private(set) var count = 0
        func add() { count += 1 }
    }

    private func client(_ host: String) throws -> JellyfinClient {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [Answers.self]
        let url = try #require(URL(string: "https://\(host)"))
        return JellyfinClient(baseURL: url, deviceID: "dev", deviceName: "Test",
                              session: Session(accessToken: "made-up", userID: "u1", userName: "T", serverURL: url),
                              urlSession: URLSession(configuration: config))
    }

    @Test(arguments: ["unknown.test", "engine.test"])
    func aWrongCodeIsSaid(host: String) async throws {
        let client = try client(host)
        await #expect(throws: JellyfinError.transport(translated("Der Code ist abgelaufen oder falsch."))) {
            try await client.quickConnectShare(code: "123456")
        }
    }

    /// Switched off is no refused sign-in: nobody is told that the session ended.
    @Test(arguments: ["off.test", "plain.test"])
    func switchedOffDoesNotSignOut(host: String) async throws {
        let client = try client(host)
        let told = Told()
        await client.onUnauthorized { Task { await told.add() } }
        let off = JellyfinError.transport(translated("Der Server hat Quick Connect abgeschaltet."))
        await #expect(throws: off) { try await client.quickConnectShare(code: "123456") }
        await #expect(throws: off) { _ = try await client.quickConnectStart() }
        try await Task.sleep(for: .milliseconds(50))
        #expect(await told.count == 0)
    }

    /// The question for the user got no answer that says anything: nothing is claimed about the sign-in.
    @Test(arguments: ["unclear.test", "busy.test", "lost.test"])
    func anUnclearSignInIsNotCalledEnded(host: String) async throws {
        let client = try client(host)
        await #expect(throws: JellyfinError.transport(translated("Der Server hat nicht geantwortet."))) {
            try await client.quickConnectShare(code: "123456")
        }
    }

    @Test func anyOther401StaysASignInThatEnded() async throws {
        let client = try client("ended.test")
        await #expect(throws: JellyfinError.http(status: 401, body: "")) {
            try await client.quickConnectShare(code: "123456")
        }
    }
}
