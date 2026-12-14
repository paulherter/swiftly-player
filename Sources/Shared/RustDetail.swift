import Foundation
import JellyfinKit

#if canImport(SwiftlyCore)
import SwiftlyCore
#endif

/// One episode row as the core words it.
struct RustEpisodeLook: Equatable {
    let title: String
    let secondaryLine: String
    let image: URL?
    /// 0 to 1.
    let progress: Double?
    let watched: Bool
    /// The BlurHash of the still, painted in the row's final size until the still is there.
    var blur: String? = nil
    /// The server lists the episode without a file (the missing-episodes switch): dimmed, never played.
    var missing = false
    /// The episode's description (the row shows two lines) and its community rating, as the core words them.
    var overview: String? = nil
    var rating: String? = nil
}
