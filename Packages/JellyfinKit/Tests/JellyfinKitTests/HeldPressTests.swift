import Foundation
import Testing

/// After a hold the click of the release may never come: an opened menu takes it. A flag that waits for that click stays set and
/// eats the next real press (Apple TV guide, 22.12.). So no page keeps a "skip the next press" flag. Reads the sources: the tvOS
/// app has no unit host.
@Suite struct HeldPressTests {
    private static var sources: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        return url.appendingPathComponent("Sources")
    }

    /// `if flag { flag = false; return }`, on one line or several.
    private static func eatsTheNextPress(_ source: String) throws -> Bool {
        let flag = try Regex(#"if\s+(\w+)\s*\{\s*\1\s*=\s*false\s*;?\s*return\b"#)
        return source.firstMatch(of: flag) != nil
    }

    @Test func thePatternIsFound() throws {
        #expect(try Self.eatsTheNextPress("if longPressed { longPressed = false; return }"))
        #expect(try Self.eatsTheNextPress("if held {\n    held = false\n    return\n}"))
        #expect(try !Self.eatsTheNextPress("guard menuFor == nil else { return }"))
    }

    @Test(arguments: ["tvOS", "Shared"])
    func noPageWaitsForAReleaseThatMayNeverCome(_ folder: String) throws {
        let files = try #require(FileManager.default.enumerator(at: Self.sources.appendingPathComponent(folder), includingPropertiesForKeys: nil))
        var read = 0
        for case let file as URL in files where file.pathExtension == "swift" {
            read += 1
            #expect(try !Self.eatsTheNextPress(String(contentsOf: file, encoding: .utf8)), "\(file.lastPathComponent)")
        }
        #expect(read > 0)
    }

    /// The guide: with the channel menu open a press does not tune, and closing the menu is what ends that.
    @Test func theOpenChannelMenuIsTheOnlyMark() throws {
        let guide = try String(contentsOf: Self.sources.appendingPathComponent("tvOS/TVLiveGuide.swift"), encoding: .utf8)
        let press = try #require(guide.range(of: ".wrappedAsGridButton(press: {"))
        let act = try #require(guide.range(of: "activate()", range: press.upperBound..<guide.endIndex))
        #expect(guide[press.upperBound..<act.lowerBound].contains("guard menuFor == nil else { return }"))
        #expect(guide.contains("set: { if !$0 { menuFor = nil } }"))
    }
}
