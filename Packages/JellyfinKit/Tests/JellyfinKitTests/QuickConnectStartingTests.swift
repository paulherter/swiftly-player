import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import JellyfinKit

/// A server that is starting answers Quick Connect with 503 as well: that is not "switched off".
@Suite("Quick Connect while the server starts")
struct QuickConnectStartingTests {

    static let code = #"{"code":"starting","message":"Der Server startet gerade.","requestId":""}"#

    /// Every call is a 503; the host name says what the bodies are.
    final class StartingServer: URLProtocol, @unchecked Sendable {
        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for r: URLRequest) -> URLRequest { r }
        override func startLoading() {
            let url = request.url!
            let engine = url.path.hasSuffix("swiftly/v1/system")
            let body = switch url.host {
            case "says.test": QuickConnectStartingTests.code
            case "engine.test": engine ? QuickConnectStartingTests.code : "Migrating"
            case "other.test": engine ? "" : "Migrating"
            default: ""
            }
            let reply = HTTPURLResponse(url: url, statusCode: 503, httpVersion: nil, headerFields: nil)!
            client?.urlProtocol(self, didReceive: reply, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: Data(body.utf8))
            client?.urlProtocolDidFinishLoading(self)
        }
        override func stopLoading() {}
    }

    private func client(_ host: String) throws -> JellyfinClient {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [StartingServer.self]
        let url = try #require(URL(string: "https://\(host)"))
        return JellyfinClient(baseURL: url, deviceID: "dev", deviceName: "Test",
                              session: Session(accessToken: "tok", userID: "u1", userName: "T", serverURL: url),
                              urlSession: URLSession(configuration: config))
    }

    @Test(arguments: ["says.test", "engine.test"])
    func startIsNotSwitchedOff(host: String) async throws {
        let client = try client(host)
        let share = await #expect(throws: JellyfinError.self) { try await client.quickConnectShare(code: "482915") }
        #expect(share?.saysStarting == true)
        let start = await #expect(throws: JellyfinError.self) { _ = try await client.quickConnectStart() }
        #expect(start?.saysStarting == true)
    }

    @Test(arguments: ["off.test", "other.test"])
    func everyOther503StaysSwitchedOff(host: String) async throws {
        let client = try client(host)
        let off = JellyfinError.transport(translated("Der Server hat Quick Connect abgeschaltet."))
        await #expect(throws: off) { try await client.quickConnectShare(code: "482915") }
        await #expect(throws: off) { _ = try await client.quickConnectStart() }
    }

    @Test func onlyTheCodeOfA503NamesTheStart() {
        #expect(JellyfinError.http(status: 503, body: Self.code).saysStarting)
        #expect(!JellyfinError.http(status: 500, body: Self.code).saysStarting)
        #expect(!JellyfinError.http(status: 503, body: "Migrating").saysStarting)
        #expect(!JellyfinError.http(status: 503, body: nil).saysStarting)
    }
}
