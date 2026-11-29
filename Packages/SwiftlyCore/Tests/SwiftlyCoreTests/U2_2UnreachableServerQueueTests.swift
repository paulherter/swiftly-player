import Foundation
import Testing

@testable import SwiftlyCore

/// u2-2: a server that cannot be reached must not turn every queued title into an error within one pass.
@Suite(.serialized) struct U2_2UnreachableServerQueueTests {

    private func request(_ id: String, _ created: Double) -> DownloadRequest {
        DownloadRequest(
            id: id, account: "u1", episodeKind: false, title: "Film \(id)", series: nil, seriesId: nil, season: nil,
            episode: nil, runtimeTicks: nil, container: "mkv", source: nil, bytes: 1000, created: created, image: nil,
            quality: nil, audioIndex: nil, audioLanguage: nil, videoCodec: nil, replaces: nil)
    }

    private func folder(_ list: String?) throws -> (URL, UserDefaultsKeyValueStore, UserDefaults, String) {
        let name = TestDefaults.name(for: Self.self)
        let defaults = TestDefaults.make(for: Self.self)
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("u2-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        if let list { try Data(list.utf8).write(to: dir.appendingPathComponent("liste.json")) }
        return (dir, UserDefaultsKeyValueStore(defaults: defaults, downloadsFolder: dir), defaults, name)
    }

    private func states(_ vm: DownloadsVm) throws -> [String: String] {
        let items = try #require(JSONSerialization.jsonObject(with: vm.itemsJson()) as? [[String: Any]])
        return Dictionary(uniqueKeysWithValues: items.compactMap { i in
            guard let id = i["id"] as? String, let s = i["stand"] as? String else { return nil }
            return (id, s)
        })
    }

    @Test @MainActor func aServerThatIsDownDoesNotFailTheWholeQueue() async throws {
        let (dir, store, defaults, name) = try folder(nil)
        defer {
            defaults.removePersistentDomain(forName: name)
            try? FileManager.default.removeItem(at: dir)
        }
        let host = FakeDownloadHost()
        let vm = makeCore(store: store).downloadsVm(host: host, locale: "de", onlyOverWlan: true, nextAuto: false)
        let model = DownloadsModel(vm: vm)
        try await signInAndWait(model, vm)
        try model.send(.networkChanged(wlan: true, none: false))
        try model.send(.start(items: [request("a", 1), request("b", 2), request("c", 3)], images: [], checkSpace: false))
        // The server is down: every address request fails, as the hosts report it.
        var answered = 0
        for _ in 0..<3 {
            let asked = host.log.filter { $0.hasPrefix("address ") }.map { String($0.dropFirst(8)) }
            guard asked.count > answered else { break }
            let id = asked[answered]
            answered += 1
            let generation = try #require(host.generation(id))
            try model.send(.addressFailed(id: id, generation: generation, reason: "Keine Adresse vom Server."))
        }
        // The loop must have run: with no address request at all the check below would hold without meaning.
        #expect(answered > 0, "no title asked for an address; host log: \(host.log)")
        let now = try states(vm)
        let failed = now.values.filter { $0 == "fehler" }.count
        #expect(failed <= 1, "the queue must wait for the server, not fail title by title: \(failed) of 3 failed, \(now)")
    }

    @Test @MainActor func withoutAnyNetworkNothingAsksTheServer() async throws {
        let (dir, store, defaults, name) = try folder(nil)
        defer {
            defaults.removePersistentDomain(forName: name)
            try? FileManager.default.removeItem(at: dir)
        }
        let host = FakeDownloadHost()
        let vm = makeCore(store: store).downloadsVm(host: host, locale: "de", onlyOverWlan: false, nextAuto: false)
        let model = DownloadsModel(vm: vm)
        try await signInAndWait(model, vm)
        try model.send(.networkChanged(wlan: false, none: true))   // airplane mode
        try model.send(.start(items: [request("a", 1), request("b", 2)], images: [], checkSpace: false))
        #expect(!host.log.contains { $0.hasPrefix("address ") }, "offline, yet the server is asked: \(host.log)")
    }
}
