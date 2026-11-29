import Foundation
import Testing

@testable import SwiftlyCore

/// u2-3: a transfer the network broke (the host hands resume data) is not a pause by the user: it continues by
/// itself once the network is back.
@Suite(.serialized) struct U2_3BrokenTransferResumesTests {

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

    @Test @MainActor func aTransferBrokenByTheNetworkContinuesByItself() async throws {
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
        try model.send(.start(items: [request("a", 1)], images: [], checkSpace: false))
        let generation = try #require(host.generation("a"))
        try model.send(.addressReady(id: "a", generation: generation, address: "http://server/a"))
        let file = try #require(host.file("a"))
        // The connection dies mid-transfer; nobody pressed pause.
        try model.send(.transferFailed(id: "a", generation: generation, file: file, reason: "reset", resume: Data("teil".utf8)))
        try model.send(.networkChanged(wlan: false, none: true))
        try model.send(.networkChanged(wlan: true, none: false))
        try model.send(.tick)
        let state = try states(vm)["a"]
        #expect(state == "laedt", "nobody paused it, the network is back, and it stays \(state ?? "nil"); host log: \(host.log)")
    }
}
