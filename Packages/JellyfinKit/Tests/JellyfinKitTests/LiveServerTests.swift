import Foundation
import Testing
@testable import JellyfinKit

/// Tests against a real server. They run only when SWIFTLY_LIVE_SERVER is
/// set, so the normal test suite stays offline.
@Suite("Live-Server", .enabled(if: ProcessInfo.processInfo.environment["SWIFTLY_LIVE_SERVER"] != nil || swiftlyRequire))
struct LiveServerTests {

    private var serverURL: URL {
        URL(string: ProcessInfo.processInfo.environment["SWIFTLY_LIVE_SERVER"] ?? "http://swiftly-live-server-not-set.invalid")!
    }

    private func makeClient() -> JellyfinClient {
        JellyfinClient(baseURL: serverURL, deviceID: "test-device", deviceName: "TestRunner")
    }

    @Test("Server antwortet und meldet seine Version")
    func publicInfo() async throws {
        let info = try await makeClient().publicSystemInfo()
        let version = try #require(info.version)
        #expect(version.hasPrefix("10."), "Unerwartete Serverversion: \(version)")
        #expect(info.serverName?.isEmpty == false)
        print("  → \(info.serverName ?? "?") · Jellyfin \(version)")
    }

    @Test("Ohne Token wird der Zugriff verweigert")
    func unauthenticatedIsRejected() async throws {
        await #expect(throws: JellyfinError.self) {
            _ = try await makeClient().userViews()
        }
    }
}
