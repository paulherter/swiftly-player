import Foundation
import Testing

/// "6 Reihen" beside "Startseite" (iPhone, iPad and Mac share one page, the Apple TV has its own): the core counts the rows that
/// are on. Counting in the page took "Meine Anfragen" along although it was off. Reads the sources; the number itself is
/// covered by the core (`settings_home_names.rs`).
@Suite struct HomeRowCountTests {
    @Test(arguments: ["Sources/Shared/ProfileGroups.swift", "Sources/tvOS/ProfileView.swift"])
    func theCoreCountsTheHomeRows(_ path: String) throws {
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        let source = try String(contentsOf: root.appendingPathComponent(path), encoding: .utf8)
        #expect(source.contains("feed.profileLinkValue(\"startseite\", model)"))
        #expect(!source.contains(".count) Reihen\""))
    }
}
