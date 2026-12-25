import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import JellyfinKit

/// What the system keeps of the app's requests. Every folder is a fresh one in the temporary directory.
@Suite("System cache", .serialized)
struct SystemCacheTests {
    private let folder = FileManager.default.temporaryDirectory.appendingPathComponent("system-cache-\(UUID().uuidString)", isDirectory: true)

    @Test func theSessionsKeepNoAnswers() {
        let all = [
            URLSession.localNetworkConfiguration(), URLSession.localNetworkCapable.configuration, AddressCheck.settingsConfig(wait: false),
            AddressCheck.settingsConfig(wait: true), RemoteControl.durationSession.configuration, PlexConnector.probeSession.configuration,
        ]
        for (at, one) in all.enumerated() {
            #expect(one.urlCache == nil, "\(at)")
            #expect(one.requestCachePolicy == .reloadIgnoringLocalCacheData, "\(at)")
        }
    }

    #if canImport(Darwin)
    private func files() -> [String] {
        (FileManager.default.enumerator(atPath: folder.path)?.allObjects as? [String]) ?? []
    }

    private func answer(_ address: String) throws -> (CachedURLResponse, URLRequest) {
        let request = URLRequest(url: try #require(URL(string: address)))
        let response = try #require(HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil,
                                                    headerFields: ["Cache-Control": "max-age=3600"]))
        return (CachedURLResponse(response: response, data: Data(repeating: 7, count: 400)), request)
    }

    @Test func whatIsKeptStaysOffTheDisk() async throws {
        let before = URLCache.shared
        defer { URLCache.shared = before; try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // The system's files, with a file that belongs to somebody else.
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("fsCachedData"), withIntermediateDirectories: true)
        for name in ["Cache.db", "Cache.db-wal", "Cache.db-shm", "fsCachedData/one", "other"] {
            try Data("made-up".utf8).write(to: folder.appendingPathComponent(name))
        }
        SystemCache.inMemoryOnly(bytes: 1 << 20, folder: folder)
        #expect(!files().contains { $0.hasPrefix("Cache.db") || $0.hasPrefix("fsCachedData") }, "gone at once, whatever the background does")

        let (stored, request) = try answer("http://127.0.0.1:1/a.jpg?ApiKey=made-up")
        URLCache.shared.storeCachedResponse(stored, for: request)
        for _ in 0..<50 where files() != ["other"] { try await Task.sleep(for: .milliseconds(100)) }
        // The system writes with a delay.
        try await Task.sleep(for: .seconds(2))
        #expect(files() == ["other"])
        #expect(URLCache.shared.cachedResponse(for: request) != nil, "still kept for scrolling back")
    }

    @Test func aLaunchThatEndedTooEarlyIsFinishedByTheNext() async throws {
        let before = URLCache.shared
        defer { URLCache.shared = before; try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data("made-up".utf8).write(to: folder.appendingPathComponent("Cache.db"))
        #expect(SystemCache.moveAside(in: folder) != nil)
        #expect(files().contains { $0.hasSuffix("/Cache.db") })
        SystemCache.inMemoryOnly(bytes: 1 << 20, folder: folder)
        for _ in 0..<50 where !files().isEmpty { try await Task.sleep(for: .milliseconds(100)) }
        #expect(files().isEmpty)
        #expect(SystemCache.moveAside(in: folder) == nil)
    }
    #endif
}
