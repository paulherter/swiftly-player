import Foundation
import Testing

@testable import SwiftlyCore

/// u2-1b on Apple: the host lists the folder, the core asks for it on sign-in, the answer sorts the
/// files, and only the explicit action deletes.
@Suite struct U2_1BShellListingTests {
    @Test func theHostListsOnlyPlainFilesOfTheFolder() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("u2-1b-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir.appendingPathComponent("sub"), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        for name in ["stray.mkv", ".hidden"] {
            try Data([1]).write(to: dir.appendingPathComponent(name))
        }
        try Data(count: 139_000).write(to: dir.appendingPathComponent("u1-abc.mkv"))
        let listed = DownloadFiles.files(in: dir)
        #expect(listed.map(\.name) == ["stray.mkv", "u1-abc.mkv"])
        #expect(listed.map(\.bytes) == [1, 139_000], "the listing carries the size on disk")
        #expect(DownloadFiles.files(in: dir.appendingPathComponent("missing")).isEmpty)
    }

    @Test @MainActor func theListingReachesTheCoreAndOnlyTheActionDeletes() throws {
        let host = FakeDownloadHost()
        let vm = makeCore().downloadsVm(host: host, locale: "de", onlyOverWlan: false, nextAuto: false)
        let model = DownloadsModel(vm: vm)
        try model.send(.signIn(account: "u1", client: false))
        #expect(host.log.contains("list"), "sign-in asks the host to list the folder; log: \(host.log)")
        try model.send(.folderListed(files: ["u1-abc.mkv", "stray.mkv", "cover.jpg"].map { DownloadFolderFile(name: $0, bytes: 1) }))
        let found = vm.orphans()
        #expect(found.offers.map(\.id) == ["abc"])
        #expect(found.unknown == ["stray.mkv"])
        #expect(!host.log.contains { $0.hasPrefix("delete") }, "listing deletes nothing")
        try model.send(.removeUnknownFiles)
        #expect(host.log.contains("delete media stray.mkv"))
    }
}
