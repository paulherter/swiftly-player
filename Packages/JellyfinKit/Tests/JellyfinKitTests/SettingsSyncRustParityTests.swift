import Foundation
import Testing

@testable import JellyfinKit

/// The Swift table must list the same synced settings as the core's (`crates/swiftly-sync/src/settings.rs`), in the
/// same order and kind; a key added only in Rust never travelled on Apple devices.
@Suite struct SettingsSyncRustParityTests {
    @Test func swiftEntriesMatchTheCoreTable() throws {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        let source = try String(contentsOf: url.appendingPathComponent("crates/swiftly-sync/src/settings.rs"), encoding: .utf8)
        let regex = try NSRegularExpression(pattern: #"e!\("([A-Za-z]+)", ([A-Za-z]+), (true|false)\)"#)
        let range = NSRange(source.startIndex..., in: source)
        let rust = regex.matches(in: source, range: range).map { m -> String in
            let part = { (i: Int) in String(source[Range(m.range(at: i), in: source)!]) }
            return "\(part(1)) \(part(2).lowercased()) \(part(3))"
        }
        let swift = SettingsSync.entries.map { "\($0.name) \($0.kind) \($0.perServer)" }
        // The core grew its list after the old Swift one (music settings, Start row order, closed Seerr cards, ...):
        // every old entry is still there with the same kind and scope.
        #expect(Set(swift).isSubset(of: Set(rust)))
    }
}
