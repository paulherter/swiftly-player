import Foundation
import Testing

/// System dialogs on Apple TV take no tint from the app: light blue on the white focus surface could not be read. Every `alert`
/// and `confirmationDialog` hangs on `swiftlyDialogHost`. Reads the sources: the colours themselves need the running app.
@Suite struct TVDialogTintTests {
    private static var root: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        return url
    }

    @Test func everyDialogOfTheTVAppHangsOnTheHost() throws {
        let folder = Self.root.appendingPathComponent("Sources/tvOS")
        let files = try #require(FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil))
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        #expect(!files.isEmpty)
        for file in files {
            let source = try String(contentsOf: file, encoding: .utf8)
            for line in source.split(separator: "\n") where line.contains(".alert(") || line.contains("confirmationDialog(") {
                #expect(line.contains("$0.alert(") || line.contains("$0.confirmationDialog("), "\(file.lastPathComponent): \(line)")
            }
        }
        let insecure = try String(contentsOf: Self.root.appendingPathComponent("Sources/Shared/InsecureServerAlert.swift"), encoding: .utf8)
        #expect(insecure.contains("swiftlyDialogHost { $0.insecureAlert("))
    }

    @Test func theHostTakesTheTintAway() throws {
        let menu = try String(contentsOf: Self.root.appendingPathComponent("Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/Menu.swift"), encoding: .utf8)
        #expect(menu.contains("background { dialog(Color.clear).tint(nil as Color?) }"))
        #expect(menu.components(separatedBy: "$0.confirmationDialog(").count == 3)
    }
}
