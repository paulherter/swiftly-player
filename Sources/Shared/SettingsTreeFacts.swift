import JellyfinKit
import SwiftUI
#if canImport(SwiftlyCore)
import SwiftlyCore

/// The core's `SettingsTreeInput`, built from the raw app facts, for the native pages that read a page of the core's
/// settings tree (Wiedergabe, Server und Abgleich). The shell decides nothing about it.
@MainActor enum SettingsTreeFacts {
    /// The same input for any native page that reads a tree page of the core (Wiedergabe, Server und Abgleich).
    static func make(_ model: AppModel, admin: Bool = false,
                      addable: SwiftlyCore.SettingsAddable = SwiftlyCore.SettingsAddable(loaded: false, offline: false, libraries: [], genres: [], collections: []),
                      seerr seerrInfo: SwiftlyCore.SeerrSetupInfo? = nil) -> SwiftlyCore.SettingsTreeInput {
        let session = model.session
        let kind: SwiftlyCore.ServerKind = switch session?.kind { case .plex: .plex; case .emby: .emby; default: .jellyfin }
        _ = model.settingsSync.on // re-read the tree when the sync switch moves
        let look: SwiftlyCore.LookCardPart = LookStore.shared.isSupporter ? .supporter : .noLook
        let hub = model.seerr.connected ? model.seerr.hub.info() : nil
        let facts = SwiftlyCore.SettingsAppFactsNow(
            kind: kind, liveTv: model.liveTvOffered, look: look, accountName: session?.userName ?? "",
            isAdministrator: admin, hub: hub,
            downloadsRunning: UInt32(model.downloads.entries.filter { $0.state == .loads }.count),
            version: VersionNumber.outBundle, supporter: LookStore.shared.isSupporter, cloudAvailable: false,
            addable: addable, seerr: seerrInfo,
            diskTotalBytes: diskTotal, severalServers: model.accounts.count > 1)
        return AppCore.shared.raw.settingsTreeInputNow(facts: facts, locale: AppCore.language)
    }

    private static var diskTotal: Int64 {
        let values = try? URL(fileURLWithPath: NSHomeDirectory()).resourceValues(forKeys: [.volumeTotalCapacityKey])
        return Int64(values?.volumeTotalCapacity ?? 0)
    }
}
#endif
