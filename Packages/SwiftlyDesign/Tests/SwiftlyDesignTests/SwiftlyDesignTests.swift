import CoreText
import CryptoKit
import Foundation
import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class SwiftlyDesignTests: XCTestCase {
    private var root: URL {
        URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    }

    private var repoRoot: URL { root.deletingLastPathComponent().deletingLastPathComponent() }

    func testGeneratedFileMatchesJSON() throws {
        let json = try Data(contentsOf: repoRoot.appendingPathComponent("design/tokens/tokens-final.json"))
        let sha = SHA256.hash(data: json).map { String(format: "%02x", $0) }.joined()
        XCTAssertEqual(SwiftlyTokens.sourceSHA256, sha, "Tokens.generated.swift is stale: run cargo run -p swiftly-design --bin gen_look")
    }

    func testFontRegistersAndResolves() {
        XCTAssertTrue(SwiftlyDesign.registerFonts())
        XCTAssertTrue(SwiftlyDesign.registerFonts())
        let font = CTFontCreateWithName(SwiftlyTokens.fontFamily as CFString, 16, nil)
        let family = CTFontCopyFamilyName(font) as String
        XCTAssertEqual(family, "Onest")
    }

    func testFixedFontIsItsOwnVariant() {
        let token = SwiftlyTokens.TypeScale.titleLarge
        XCTAssertNotEqual(Font.swiftlyFixed(token), Font.swiftly(token), "the fixed variant must not scale with Dynamic Type")
        XCTAssertEqual(Font.swiftlyFixed(token), Font.swiftlyFixed(token))
    }

    func testTokensSpotValues() {
        XCTAssertEqual(SwiftlyTokens.Colors.surfaceBase.dark, 0x0A0A0B)
        XCTAssertEqual(SwiftlyTokens.TypeScale.titleLarge.size, 28)
        XCTAssertEqual(SwiftlyTokens.Spacing.xs, 4)
        XCTAssertEqual(SwiftlyTokens.Size.tabBar, 83)
        XCTAssertEqual(SwiftlyTokens.Motion.spring.damping, 0.8)
        XCTAssertEqual(SwiftlyTokens.Motion.spring.response, 0.36)
    }

    func testNoRawValuesOutsideGeneratedFile() throws {
        let src = root.appendingPathComponent("Sources/SwiftlyDesign")
        let files = try FileManager.default.contentsOfDirectory(at: src, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "swift" && !$0.lastPathComponent.hasSuffix(".generated.swift") }
        let hex = try NSRegularExpression(pattern: "0x[0-9A-Fa-f]{6}\\b|#[0-9A-Fa-f]{6}\\b")
        for f in files {
            let text = try String(contentsOf: f, encoding: .utf8)
            // Colour literals only; TokenTypes.swift contains bit masks like 0xFF, which are not 6 digits.
            XCTAssertEqual(hex.numberOfMatches(in: text, range: NSRange(text.startIndex..., in: text)), 0, f.lastPathComponent)
        }
    }
}
