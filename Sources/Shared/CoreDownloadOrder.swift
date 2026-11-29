import Foundation
import JellyfinKit
import func SwiftlyCore.legacyDownloadEpisodeOrder
import func SwiftlyCore.legacyDownloadNextEpisode
import func SwiftlyCore.legacyDownloadEpisodePost
import func SwiftlyCore.legacyDownloadFollowingEpisode
import func SwiftlyCore.legacyOfflineSpec
import struct SwiftlyCore.EpisodeOrderEntry

/// Offline episode order and the play button's pick come from the core (`DownloadRules::episode_order`,
/// `DownloadRules::next_episode`), the same rule as Android and the desktop. No sort of our own.
enum CoreDownloadOrder {
    private static func listJSON(_ items: [DownloadItem]) -> String? {
        (try? JSONEncoder().encode(items)).flatMap { String(data: $0, encoding: .utf8) }
    }

    /// The downloads in play order. If the core answer cannot be read, the list stays as it came.
    static func sorted(_ items: [DownloadItem]) -> [DownloadItem] {
        guard let list = listJSON(items),
              let data = legacyDownloadEpisodeOrder(list: list).data(using: .utf8),
              let ids = try? JSONDecoder().decode([String].self, from: data) else { return items }
        let rank = Dictionary(ids.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
        return items.sorted { (rank[$0.id] ?? .max) < (rank[$1.id] ?? .max) }
    }

    /// The episode the play button takes (first finished, unwatched one; else the first), or `nil`.
    static func next(from items: [DownloadItem]) -> DownloadItem? {
        guard let list = listJSON(items),
              let data = legacyDownloadNextEpisode(list: list, locale: Locale.current.identifier).data(using: .utf8),
              let answer = try? JSONDecoder().decode([String: String?].self, from: data),
              let id = answer["id"] ?? nil else { return nil }
        return items.first { $0.id == id }
    }

    /// The one offline play spec from the core (`offline_spec_json`): the plan of the stored file and the downloaded
    /// episode that follows it. The only place in the shells that makes a plan for a stored file.
    static func offlineSpec(for entry: DownloadItem?, file: URL, in items: [DownloadItem]) -> (plan: PlaybackPlan, next: DownloadItem?)? {
        guard let entry, let entryText = (try? JSONEncoder().encode(entry)).flatMap({ String(data: $0, encoding: .utf8) }),
              let list = listJSON(items),
              let data = legacyOfflineSpec(entry: entryText, list: list, path: file.path).data(using: .utf8),
              let spec = try? JSONDecoder().decode(OfflineSpec.self, from: data),
              let url = URL(string: spec.url) else { return nil }
        let plan = PlaybackPlan.fromSlab(url, container: spec.container, mediaSourceID: spec.source, videoCodec: spec.videoCodec)
        return (plan, spec.next.isEmpty ? nil : items.first { $0.id == spec.next })
    }

    private struct OfflineSpec: Decodable {
        let url: String
        let container: String?
        let source: String?
        let videoCodec: String?
        let next: String
    }

    /// The downloaded episode after `id` (finished, same account and series), or `nil`: the offline "next episode".
    static func post(after id: String, in items: [DownloadItem]) -> DownloadItem? {
        guard let list = listJSON(items) else { return nil }
        let next = legacyDownloadEpisodePost(id: id, list: list)
        return next.isEmpty ? nil : items.first { $0.id == next }
    }

    /// The episode after the download `item` in the server's list, or `nil` after the last one.
    static func following(after item: DownloadItem, in episodes: [Item]) -> Item? {
        guard let one = listJSON([item]) else { return nil }
        let listed = episodes.map {
            EpisodeOrderEntry(id: $0.id, season: $0.parentIndexNumber.map(Int64.init), number: $0.indexNumber.map(Int64.init))
        }
        let next = legacyDownloadFollowingEpisode(item: one, listed: listed)
        return next.isEmpty ? nil : episodes.first { $0.id == next }
    }
}
