import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import JellyfinKit

/// **A token that runs out in the middle of a session is reported once** (r12-r8, as on Plex): the app then checks the
/// session and signs in again, instead of every page saying "Server ist abgetaucht".
@Suite("401 mitten in der Sitzung (Jellyfin)", .serialized)
struct UnauthorizedTests {

    final class Refuse: URLProtocol, @unchecked Sendable {
        nonisolated(unsafe) static var status = 401
        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for r: URLRequest) -> URLRequest { r }
        override func startLoading() {
            let response = HTTPURLResponse(url: request.url!, statusCode: Self.status,
                                           httpVersion: nil, headerFields: nil)!
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: Data("{}".utf8))
            client?.urlProtocolDidFinishLoading(self)
        }
        override func stopLoading() {}
    }

    final class Count: @unchecked Sendable {
        private let lock = NSLock()
        private var n = 0
        var count: Int { lock.lock(); defer { lock.unlock() }; return n }
        func next() { lock.lock(); n += 1; lock.unlock() }
    }

    private func client() async -> JellyfinClient {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [Refuse.self]
        let c = JellyfinClient(baseURL: URL(string: "https://tv.example.de")!,
                               deviceID: "dev-42", deviceName: "Prüfgerät",
                               urlSession: URLSession(configuration: config))
        await c.setSession(Session(accessToken: "tok", userID: "u1", userName: "Testnutzer",
                                   serverURL: URL(string: "https://tv.example.de")!))
        return c
    }

    @Test("Ein 401 wird einmal gemeldet, bis es geprüft ist; ein 403 nicht")
    func told() async throws {
        let c = await client()
        let told = Count()
        await c.onUnauthorized { told.next() }
        Refuse.status = 403
        _ = try? await c.userViews()
        #expect(told.count == 0)
        Refuse.status = 401
        _ = try? await c.userViews()
        _ = try? await c.userViews()
        #expect(told.count == 1)
        await c.unauthorizedHandled()
        _ = try? await c.userViews()
        #expect(told.count == 2)
    }

    /// The Swiftly Engine answers 403 to everything outside a child's hours. The app asks this at every start and deletes
    /// the account when the answer is `false`.
    @Test("Ein 403 lässt die Anmeldung stehen, danach geht es ohne neue Anmeldung weiter; ein 401 beendet sie")
    func hoursOverKeepsTheSession() async throws {
        let c = await client()
        Refuse.status = 403
        #expect(await c.sessionAppliesStill())
        #expect(await c.currentSession()?.accessToken == "tok")
        Refuse.status = 200
        #expect(await c.sessionAppliesStill())
        #expect(await c.currentSession()?.accessToken == "tok")
        Refuse.status = 401
        #expect(await c.sessionAppliesStill() == false)
    }
}
