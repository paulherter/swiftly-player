import Foundation
import Synchronization
import Testing

@testable import SwiftlyCore

/// F-355: the return of a server is noticed with the requests the core makes anyway.
struct SilentServersTests {
    /// The same cases as `a_server_returns_with_its_first_answer_after_a_silence` on the desktop.
    @Test func aServerReturnsWithItsFirstAnswerAfterASilence() {
        let silent = SilentServers()
        #expect(!silent.heard("a:1", failure: nil))
        #expect(!silent.heard("a:1", failure: .Cancelled))
        #expect(!silent.heard("a:1", failure: nil), "nothing was silent")
        #expect(!silent.heard("a:1", failure: .Network(code: -1005)))
        #expect(!silent.heard("a:1", failure: .Network(code: -1005)))
        #expect(!silent.heard("b:1", failure: nil), "another server")
        #expect(silent.heard("a:1", failure: nil))
        #expect(!silent.heard("a:1", failure: nil), "once")
    }

    @Test func aServerIsItsHostAndPort() {
        #expect(SilentServers.name("https://Films.invalid/Items?a=1") == "films.invalid:443")
        #expect(SilentServers.name("http://films.invalid:8096/x") == "films.invalid:8096")
    }

    /// Through the client itself: away, back, and an answer that is a refusal counts as an answer.
    @Test func theClientTellsOfTheReturnOnce() async throws {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [ComingServer.self]
        let returns = Mutex(0)
        let client = URLSessionHttpClient(configuration: configuration, returned: { returns.withLock { $0 += 1 } })
        func ask() async { _ = try? await client.send(request: NetRequest(
            method: .get, url: "http://coming.invalid/Items", headers: [], body: nil, timeoutMs: nil)) }
        ComingServer.status.withLock { $0 = 200 }
        await ask()
        #expect(returns.withLock { $0 } == 0)
        ComingServer.status.withLock { $0 = nil }
        await ask()
        await ask()
        #expect(returns.withLock { $0 } == 0)
        ComingServer.status.withLock { $0 = 404 }
        await ask()
        await ask()
        #expect(returns.withLock { $0 } == 1)
    }
}

private final class ComingServer: URLProtocol, @unchecked Sendable {
    /// `nil`: the connection breaks off.
    static let status = Mutex<Int?>(200)

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        guard let status = Self.status.withLock({ $0 }) else {
            client?.urlProtocol(self, didFailWithError: URLError(.networkConnectionLost))
            return
        }
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: nil)!,
                            cacheStoragePolicy: .notAllowed)
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}
