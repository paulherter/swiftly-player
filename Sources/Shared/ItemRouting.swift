import JellyfinKit
import func SwiftlyCore.ruleTileTarget

extension Item {
    /// Whether a tap on this item opens the collection page (a collection lists its movies):
    /// the core's tile rule, so no platform decides by itself.
    var opensCollection: Bool {
        ruleTileTarget(rail: .other, itemType: type, hasSeries: false, collectionType: collectionType) == .openCollection
    }
}
