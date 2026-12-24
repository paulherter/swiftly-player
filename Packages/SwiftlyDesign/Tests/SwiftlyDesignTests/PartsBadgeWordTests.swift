#if canImport(AppKit)
import AppKit
import SwiftUI
import XCTest
@testable import SwiftlyDesign

/// The state word of a Seerr mark stands whole on the narrowest tile, in every language (22.12.: "fehlgeschlagen" was cut).
final class PartsBadgeWordTests: XCTestCase {
    /// The catalogue keys of `SeerrStatus::word` (crates/swiftly-seerr/src/status.rs) that can be long.
    private static let words = ["wartet", "wird gesucht", "wird geholt", "teilweise", "verfügbar", "abgelehnt", "fehlgeschlagen", "gesperrt"]

    private static var root: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        return url
    }

    func testTheLongestWordFitsTheNarrowestTile() throws {
        let token = SwiftlyTokens.TypeScale.captionStrong
        let font = NSFont.systemFont(ofSize: token.size, weight: .semibold)
        let spacing = SwiftlyTokens.Spacing.xs
        let dot = spacing + 2
        let room = SwiftlyTileMetrics.width(.poster, .phone) - 2 * SwiftlyTileTheme.badgeInset
            - 2 * SwiftlyTokens.Size.tileBadgePadH - dot - spacing
        for language in ["de", "en", "ru"] {
            let data = try Data(contentsOf: Self.root.appendingPathComponent("translations/\(language)/app.json"))
            let texts = try XCTUnwrap(try JSONSerialization.jsonObject(with: data) as? [String: Any])
            for key in Self.words {
                let word = try XCTUnwrap(texts[key] as? String, "\(language) \(key)")
                let width = (word as NSString).size(withAttributes: [.font: font, .kern: token.tracking]).width
                XCTAssertLessThanOrEqual(width * SwiftlyTileTheme.badgeWordMinScale, room, "\(language): \(word)")
            }
        }
    }

    /// The mark is drawn by the app, so its use of the value is read from the source.
    func testTheMarkUsesIt() throws {
        let source = try String(contentsOf: Self.root.appendingPathComponent("Sources/Shared/SeerrMark.swift"), encoding: .utf8)
        XCTAssertTrue(source.contains(".lineLimit(1).minimumScaleFactor(SwiftlyTileTheme.badgeWordMinScale)"))
    }
}
#endif
