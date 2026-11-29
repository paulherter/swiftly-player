import Foundation
import Testing

@testable import SwiftlyCore

/// u2-4: a transfer the system finished while the app was closed reports after the launch pass. It counts; the
/// film is not loaded a second time.
@Suite(.serialized) struct U2_4FinishedWhileClosedTests {
    private static let list = """
        [{"id":"a","konto":"u1","art":"film","titel":"Film","container":"mkv","bytes":100,"geladen":10,
          "stand":"laedt","gesehen":false,"nochAufDemServer":true,"angelegt":700000000}]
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

    @Test @MainActor func aTransferThatFinishedWhileTheAppWasClosedCounts() async throws {
        let (dir, store, defaults, name) = try folder(Self.list)
        defer {
            defaults.removePersistentDomain(forName: name)
            try? FileManager.default.removeItem(at: dir)
        }
        let host = FakeDownloadHost()   // runningTransfers() is empty: a finished task is no longer listed
        let vm = makeCore(store: store).downloadsVm(host: host, locale: "de", onlyOverWlan: false, nextAuto: false)
        let model = DownloadsModel(vm: vm)
        try await signInAndWait(model, vm)
        // The delegate's event of the old process arrives one main-actor hop later (generation 7 of the last run).
        try model.send(.transferFinished(id: "a", generation: 7, file: "u1-a.mkv", worked: true, realSize: 100))
        let state = try states(vm)["a"]
        #expect(state == "fertig", "the finished film is \(state ?? "nil") and is fetched again; host log: \(host.log)")
    }
}
