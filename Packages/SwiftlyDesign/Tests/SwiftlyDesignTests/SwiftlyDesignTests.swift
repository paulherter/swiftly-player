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

    func testGeneratedFileMatchesJSON() throws {
        let json = try Data(contentsOf: root.appendingPathComponent("Design/tokens-final.json"))
        let sha = SHA256.hash(data: json).map { String(format: "%02x", $0) }.joined()
        XCTAssertEqual(SwiftlyTokens.sourceSHA256, sha, "Tokens.generated.swift is stale: run python3 -I Tools/gen-tokens.py")
    }

    func testPackageCopyMatchesSourceSHA() throws {
        let json = try Data(contentsOf: root.appendingPathComponent("Design/tokens-final.json"))
        let sha = SHA256.hash(data: json).map { String(format: "%02x", $0) }.joined()
        let recorded = try String(contentsOf: root.appendingPathComponent("Design/tokens-source.sha"), encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        XCTAssertEqual(sha, recorded, "package copy differs from the design source: run Werkzeuge/sync-tokens.sh")
    }

    #if os(macOS)
    func testGeneratorCheckPasses() throws {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        p.arguments = ["-I", root.appendingPathComponent("Tools/gen-tokens.py").path, "--check"]
        p.standardOutput = Pipe()
        try p.run()
        p.waitUntilExit()
        XCTAssertEqual(p.terminationStatus, 0, "generated file differs from generator output")
    }
    #endif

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
