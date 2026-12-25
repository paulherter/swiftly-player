import CoreGraphics
import Foundation
import ImageIO
import Testing

/// The Top Shelf's list and its pictures, in a folder of its own. `ShelfPreview.swift` here is the app's file.
@Suite("Top Shelf")
struct ShelfTests {
    private let folder = FileManager.default.temporaryDirectory.appendingPathComponent("shelf-\(UUID().uuidString)", isDirectory: true)
    private var list: URL { folder.appendingPathComponent("regal.json") }
    private var text: String { (try? String(contentsOf: list, encoding: .utf8)) ?? "" }
    private var pictures: [String] { ((try? FileManager.default.contentsOfDirectory(atPath: folder.appendingPathComponent("regalbilder").path)) ?? []).sorted() }

    private final class Notes: @unchecked Sendable {
        private let lock = NSLock()
        private var all: [String] = []
        var seen: [String] { lock.withLock { all } }
        func add(_ one: String) { lock.withLock { all.append(one) } }
    }

    private func entry(_ id: String) -> ShelfEntry { .init(id: id, title: "Title \(id)", subline: nil, picture: "p\(id)", progress: 0.5) }
    private func preview(_ ids: [String]) -> ShelfPreview {
        .init(categories: [.init(title: "Continue", landscape: true, entries: ids.map(entry)), .init(title: "New", landscape: false, entries: [entry("9")])])
    }

    private static func picture(_ width: Int = 1200, _ height: Int = 675) -> Data {
        let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
        context.setFillColor(CGColor(red: 0.8, green: 0.2, blue: 0.1, alpha: 1))
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        let out = NSMutableData()
        let target = CGImageDestinationCreateWithData(out, "public.png" as CFString, 1, nil)!
        CGImageDestinationAddImage(target, context.makeImage()!, nil)
        CGImageDestinationFinalize(target)
        return out as Data
    }

    @Test func aMissingPictureLeavesTheEntryWithItsTitle() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let shelf = Shelf(folder: folder, notice: {})
        await shelf.fill(preview(["1", "2", "3"]), turn: shelf.now, name: \.picture) { entry in
            switch entry.id {
            case "2": nil
            case "3": Data("<html>sign in</html>".utf8)
            default: Self.picture()
            }
        }
        let read = try #require(shelf.read())
        #expect(read.categories.map(\.title) == ["Continue", "New"])
        #expect(read.categories[0].entries.map(\.id) == ["1", "2", "3"], "all of them, in their order")
        #expect(read.categories[0].entries.map(\.title) == ["Title 1", "Title 2", "Title 3"])
        #expect(read.categories[0].entries.map { shelf.picture($0) != nil } == [true, false, false])
        let file = try #require(shelf.picture(read.categories[0].entries[0]))
        #expect(file.isFileURL && file.path.hasPrefix(folder.path))
        let source = try #require(CGImageSourceCreateWithURL(file as CFURL, nil))
        #expect((CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any])?[kCGImagePropertyPixelWidth] as? Int == 900)
        #expect(!text.contains("://") && !text.contains("bild\""))
    }

    @Test func aPictureThatIsHereIsNotLoadedAgainAndOldOnesGo() async {
        defer { try? FileManager.default.removeItem(at: folder) }
        let asked = Notes(), told = Notes()
        let shelf = Shelf(folder: folder, notice: { told.add("") })
        let load: @Sendable (ShelfEntry) async -> Data? = { asked.add($0.id); return Self.picture(300, 200) }
        await shelf.fill(preview(["1", "2"]), turn: shelf.now, name: \.picture, load: load)
        #expect(asked.seen.sorted() == ["1", "2", "9"])
        let before = told.seen.count
        await shelf.fill(preview(["1", "2"]), turn: shelf.now, name: \.picture, load: load)
        #expect(asked.seen.count == 3)
        #expect(told.seen.count == before, "nothing changed, nobody is told")
        await shelf.fill(preview(["2"]), turn: shelf.now, name: \.picture, load: load)
        #expect(pictures == ["p2-q.jpg", "p9-h.jpg"])
    }

    @Test func thePicturesStayBelowTheLimit() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let one = try #require(Shelf.shrink(Self.picture(), to: 900)).count
        let shelf = Shelf(folder: folder, limit: one * 2 + one / 2, notice: {})
        await shelf.fill(preview(["1", "2", "3", "4"]), turn: shelf.now, name: \.picture) { _ in Self.picture() }
        #expect((1...3).contains(pictures.count))
        #expect(shelf.read()?.categories[0].entries.count == 4)
    }

    /// The account changes (or signs out) while the pictures of the one before are on their way.
    @Test func whatWasBegunForTheAccountBeforeIsNotWritten() async {
        defer { try? FileManager.default.removeItem(at: folder) }
        let shelf = Shelf(folder: folder, notice: {})
        await shelf.fill(preview(["1"]), turn: shelf.now, name: \.picture) { entry in
            if entry.id == "9" { shelf.wipe() }
            return Self.picture()
        }
        #expect(shelf.read() == nil)
        #expect(pictures.isEmpty)
        await shelf.fill(preview(["5"]), turn: shelf.now, name: \.picture) { _ in Self.picture() }
        #expect(shelf.read()?.categories[0].entries.map(\.id) == ["5"])
        #expect(pictures == ["p5-q.jpg", "p9-h.jpg"])
    }

    @Test func aSignOutTakesListAndPictures() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let told = Notes()
        let shelf = Shelf(folder: folder, notice: { told.add("") })
        await shelf.fill(preview(["1"]), turn: shelf.now, name: \.picture) { _ in Self.picture() }
        #expect(pictures.count == 2)
        let before = told.seen.count
        shelf.wipe()
        #expect(shelf.read() == nil)
        #expect(pictures.isEmpty)
        #expect(told.seen.count == before + 1)
        for _ in 0..<50 where try !FileManager.default.contentsOfDirectory(atPath: folder.path).isEmpty { try await Task.sleep(for: .milliseconds(50)) }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).isEmpty, "nor anywhere else")
    }

    @Test func aListWithAddressesIsWrittenAnewWithoutThem() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let old = #"{"rubriken":[{"titel":"Continue","quer":true,"eintraege":[{"id":"1","titel":"One","fortschritt":0.5,"bild":"http:\/\/127.0.0.1:1\/a?api_key=made-up"}]}]}"#
        try Data(old.utf8).write(to: list)
        let shelf = Shelf(folder: folder, notice: {})
        shelf.replaceOld()
        #expect(!text.isEmpty && !text.contains("made-up") && !text.contains("127.0.0.1"))
        let entry = try #require(shelf.read()?.categories.first?.entries.first)
        #expect(entry == .init(id: "1", title: "One", subline: nil, picture: nil, progress: 0.5))
        let after = text
        shelf.replaceOld()
        #expect(text == after)
        // One nobody can read goes.
        try Data("http://127.0.0.1:1/a?api_key=made-up".utf8).write(to: list)
        shelf.replaceOld()
        #expect(!FileManager.default.fileExists(atPath: list.path))
    }
}
