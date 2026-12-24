import Foundation
import Testing

/// The page lists libraries and collections, so on every Apple device the button and the page say "Reihe hinzufügen" (as on
/// Android TV and in the core's settings tree), never "Bibliothek hinzufügen". Reads the sources: the app has no unit host here.
@Suite struct AddRowWordingTests {
    private static var root: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        return url
    }

    @Test(arguments: ["Sources/tvOS/ProfileView.swift", "Sources/macOS/AppearanceView.swift", "Sources/Shared/AppearanceView.swift"])
    func theButtonAndThePageSayAddRow(_ file: String) throws {
        let source = try String(contentsOf: Self.root.appendingPathComponent(file), encoding: .utf8)
        #expect(source.contains("\"Reihe hinzufügen\""))
        #expect(!source.contains("\"Bibliothek hinzufügen\""))
    }

    @Test(arguments: ["de", "en", "ru"])
    func theWordingIsThereInEveryLanguage(_ language: String) throws {
        let data = try Data(contentsOf: Self.root.appendingPathComponent("translations/\(language)/app.json"))
        let texts = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect((texts["Reihe hinzufügen"] as? String)?.isEmpty == false)
    }
}
