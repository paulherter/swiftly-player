import SwiftUI

/// A name inside a row or tile that can be a way of its own: the quiet second line, or the album in its own column.
public enum SwiftlyWord: Hashable, CaseIterable, Sendable { case line, album }

/// Where these names stand, for whoever lays a button over them.
public struct SwiftlyWordKey: PreferenceKey {
    public static let defaultValue: [SwiftlyWord: Anchor<CGRect>] = [:]
    public static func reduce(value: inout [SwiftlyWord: Anchor<CGRect>], nextValue: () -> [SwiftlyWord: Anchor<CGRect>]) {
        value.merge(nextValue()) { first, _ in first }
    }
}

extension View {
    /// This text is that name.
    public func swiftlyWord(_ word: SwiftlyWord) -> some View {
        anchorPreference(key: SwiftlyWordKey.self, value: .bounds) { [word: $0] }
    }
}
