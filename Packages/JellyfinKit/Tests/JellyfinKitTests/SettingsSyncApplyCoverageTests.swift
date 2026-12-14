import Foundation
import Testing

@testable import JellyfinKit

/// `AppModel.applySynced` (Sources/Shared/SettingsSyncRun.swift) lives in the app target and has no unit host, so
/// this reads its source: every synced entry that needs an explicit write (a list or JSON document, or one kept
/// per server) must have its own `case`, otherwise the generic bool/int/text cases drop it silently.
@Suite struct SettingsSyncApplyCoverageTests {
    private static func applySource() throws -> String {
        // .../Packages/JellyfinKit/Tests/JellyfinKitTests/<this file> -> repo root
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        return try String(contentsOf: url.appendingPathComponent("Sources/Shared/SettingsSyncRun.swift"), encoding: .utf8)
    }

    @Test func everyListJsonOrPerServerEntryHasAnExplicitApplyCase() throws {
        let source = try Self.applySource()
        var missing: [String] = []
        for entry in SettingsSync.entries {
            let pattern: String
            switch entry.kind {
            case .list: pattern = "case (\"\(entry.name)\", .list("
            case .json: pattern = "case (\"\(entry.name)\", .json("
            case .bool, .int, .text:
                guard entry.perServer else { continue }
                pattern = "case (\"\(entry.name)\", ."
            }
            if !source.contains(pattern) { missing.append(entry.name) }
        }
        #expect(missing.isEmpty, "applySynced drops these synced settings: \(missing)")
    }

    @Test func theLiveHiddenListIsWrittenUnderTheServerKey() throws {
        let source = try Self.applySource()
        #expect(source.contains("store.set(l, forKey: \"liveVersteckt\" + (session?.serverSuffix ?? \"\"))"))
    }
}
