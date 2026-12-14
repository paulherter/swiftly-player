import Foundation
import JellyfinKit
#if canImport(SwiftlyCore)
import SwiftlyCore
#endif

/// The poster of a title that carries no picture tag. The rule lives once in the Rust core
/// (`ImageSelection::portrait`: named fallback pictures, then the untagged poster for media
/// types), the same one Android and the desktop apps use; this only hands the item over.
enum PosterFallback {
    static func address(for item: Item, base: URL, token: String, kind: JellyfinKit.ServerKind,
                        maxHeight: Int) -> URL? {
        #if canImport(SwiftlyCore)
        guard let data = try? JSONEncoder().encode(item), let json = String(data: data, encoding: .utf8)
        else { return nil }
        let coreKind: SwiftlyCore.ServerKind = switch kind {
        case .jellyfin: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
        return rulePosterAddress(itemJson: json, base: base.absoluteString, token: token,
                                 kind: coreKind, maxHeight: Int64(maxHeight)).flatMap(URL.init(string:))
        #else
        return nil
        #endif
    }
}
