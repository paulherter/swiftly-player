import Foundation
import Testing

/// Apple TV settings: after a choice in an unfolded list the focus stays on the row that opened it. One focus value shared by
/// several rows sent it to the first of them ("Reihe hinzufügen", at the top of the page). Reads the sources: focus itself needs
/// the running app.
@Suite struct TVChoiceFocusTests {
    private static func source(_ file: String) throws -> String {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        return try String(contentsOf: url.appendingPathComponent(file), encoding: .utf8)
    }

    @Test func everyRowHasAFocusValueOfItsOwn() throws {
        let source = try Self.source("Sources/tvOS/ProfileView.swift")
        // A bare case besides `.top` would be the same value on every row that carries it.
        let start = try #require(source.range(of: "private enum RightTarget: Hashable {")).upperBound
        let end = try #require(source.range(of: "\n    }\n", range: start..<source.endIndex)).lowerBound
        let cases = source[start..<end].split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { $0.hasPrefix("case ") }.flatMap { $0.dropFirst(5).components(separatedBy: ", ") }
        #expect(cases.contains("top") && cases.count > 1)
        for name in cases where name != "top" { #expect(name.hasSuffix("(String)"), "\(name)") }
        let bound = source.matches(of: #/\.focused\(\$right, equals: (.+)\)/#).map { String($0.output.1) }
        #expect(!bound.isEmpty)
        for value in bound {
            #expect(value.contains(".top") || value.contains(#/\.(row|rail|genre)\(/#) || value == "place" || value == "railTarget(id)", "\(value)")
        }
    }

    /// The row takes the focus before its options go, in every view that unfolds options under a row.
    @Test(arguments: [("Sources/tvOS/ProfileView.swift", "select(entryRecord)", "right = place"),
                      ("Sources/tvOS/TVSubtitleLook.swift", "set { step.apply(&$0) }", "focus = .row(group)")])
    func theRowTakesTheFocusBeforeTheOptionsGo(_ file: String, _ choice: String, _ focus: String) throws {
        let source = try Self.source(file)
        let start = try #require(source.range(of: choice)).upperBound
        let rest = source[start...]
        let row = try #require(rest.range(of: focus)).lowerBound
        let close = try #require(rest.range(of: "opened = nil")).lowerBound
        #expect(row < close)
    }
}
