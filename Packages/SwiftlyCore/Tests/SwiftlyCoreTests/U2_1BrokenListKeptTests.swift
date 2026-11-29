import Foundation
import Testing

@testable import SwiftlyCore

/// u2-1: a `liste.json` that is a valid JSON array but holds one entry this build cannot decode (a state a newer
/// build wrote) must not be replaced: the finished downloads of every account are in it.
@Suite(.serialized) struct U2_1BrokenListKeptTests {
    private static let list = """
        [
         {"id":"f1","konto":"u1","art":"film","titel":"Film Eins","container":"mkv","bytes":850,"geladen":850,
          "stand":"fertig","gesehen":false,"nochAufDemServer":true,"angelegt":700000000},
         {"id":"z1","konto":"u1","art":"film","titel":"Von einer neueren Fassung","container":"mkv","bytes":10,"geladen":1,
          "stand":"zukunft","gesehen":false,"nochAufDemServer":true,"angelegt":700000001},
         {"id":"x1","konto":"other","art":"film","titel":"Anderes Konto","container":"mp4","bytes":500,"geladen":500,
          "stand":"fertig","gesehen":false,"nochAufDemServer":true,"angelegt":700000004}
        ]
        """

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

    @Test @MainActor func aListWithOneEntryThisBuildCannotReadIsNotReplaced() async throws {
        let (dir, store, defaults, name) = try folder(Self.list)
        defer {
            defaults.removePersistentDomain(forName: name)
            try? FileManager.default.removeItem(at: dir)
        }
        let file = dir.appendingPathComponent("liste.json")
        let vm = makeCore(store: store).downloadsVm(host: FakeDownloadHost(), locale: "de", onlyOverWlan: false, nextAuto: false)
        let model = DownloadsModel(vm: vm)
        try await signInAndWait(model, vm)
        try model.send(.networkChanged(wlan: true, none: false))
        // The user loads one more title: the list is written.
        try model.send(.start(items: [request("neu", 800_000_000)], images: [], checkSpace: false))
        store.flush()

        let written = (try? JSONSerialization.jsonObject(with: Data(contentsOf: file))) as? [[String: Any]] ?? []
        let ids = Set(written.compactMap { $0["id"] as? String })
        let setAside = (try? FileManager.default.contentsOfDirectory(atPath: dir.path))?
            .contains { $0 != "liste.json" && $0.hasPrefix("liste") } ?? false
        #expect(
            ids.isSuperset(of: ["f1", "x1"]) || setAside,
            "the finished downloads of both accounts left the list, nothing was set aside; list now: \(ids.sorted())")
    }
}
