import Foundation
import Testing

@testable import SwiftlyCore

/// u2-15e: a sign-in sent from the main actor must not wait for the transfer layer's answer on the main thread.
/// The host answers `runningTransfers` slowly (like a busy URLSession); the main actor may be held for 50 ms at most.
private final class SlowRunningHost: DownloadHost, @unchecked Sendable {
    func startTransfer(id: String, generation: Int64, file: String, address: String, resume: Data?) {}
    func cancelTransfer(id: String, taskGeneration: Int64?, newGeneration: Int64, wantResumeData: Bool) {}
    func resumeTransfer(id: String) {}
    func runningTransfers() -> [RunningTransferInfo] {
        Thread.sleep(forTimeInterval: 0.6)
        return []
    }
    func requestAddress(id: String, generation: Int64, source: String?, quality: String, audioIndex: Int64?) {}
    func deleteFile(kind: String, name: String) {}
    func fetchImage(name: String, url: String) {}
    func measureSpace() {}
    func fetchSubtitles(id: String, source: String?) {}
    func fetchSections(id: String) {}
    func lookupSuccessor(id: String, seriesId: String) {}
    func listFolder() {}
}

@Suite(.serialized) struct U2_15eMainThreadTests {
    @Test @MainActor func signInDoesNotBlockTheMainThreadOnTheTransferLayer() async throws {
        let name = TestDefaults.name(for: Self.self)
        let defaults = TestDefaults.make(for: Self.self)
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("u2-15e-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer {
            defaults.removePersistentDomain(forName: name)
            try? FileManager.default.removeItem(at: dir)
        }
        let store = UserDefaultsKeyValueStore(defaults: defaults, downloadsFolder: dir)
        let vm = makeCore(store: store).downloadsVm(host: SlowRunningHost(), locale: "de", onlyOverWlan: false, nextAuto: false)
        let model = DownloadsModel(vm: vm)
        let start = ContinuousClock.now
        try model.send(.signIn(account: "u1", client: true))
        let held = ContinuousClock.now - start
        #expect(held < .milliseconds(50), "the main actor was blocked for \(held) by the sign-in")
    }
}
