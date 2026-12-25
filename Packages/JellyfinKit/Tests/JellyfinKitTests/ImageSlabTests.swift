import Foundation
import Testing
@testable import JellyfinKit

@Suite("Bildplatte")
struct ImageSlabTests {

    private func freshFolder() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("bildplatte-\(UUID().uuidString)", isDirectory: true)
    }

    @Test("Dateiname ist stabil und hängt am Text")
    func fileName() {
        #expect(ImagePlate.fileName("") == "cbf29ce484222325")
        #expect(ImagePlate.fileName("a") == ImagePlate.fileName("a"))
        #expect(ImagePlate.fileName("a") != ImagePlate.fileName("b"))
    }

    @Test("Zwei Adressen desselben Bildes treffen dieselbe Datei, ohne tag keine")
    func name() {
        let atHome = URL(string: "http://192.168.1.5:8096/Items/x/Images/Primary?tag=1&ApiKey=a")!
        let onTheGo = URL(string: "https://s.example/Items/x/Images/Primary?tag=1&api_key=b")!
        #expect(ImagePlate.name(atHome) != nil)
        #expect(ImagePlate.name(atHome) == ImagePlate.name(onTheGo))
        #expect(ImagePlate.name(URL(string: "https://s/Items/x/Images/Primary")!) == nil)
    }

    @Test("Geschrieben wird gelesen, leer nie")
    func toAndBack() throws {
        let slab = ImagePlate(folder: freshFolder(), limit: 1_000)
        defer { try? FileManager.default.removeItem(at: slab.folder) }
        slab.write(Data([1, 2, 3]), "a")
        #expect(slab.read("a") == Data([1, 2, 3]))
        slab.write(Data(), "leer")
        #expect(slab.read("leer") == nil)
        #expect(slab.read("fehlt") == nil)
    }

    @Test("Ein einzelnes Bild geht weg, die anderen bleiben")
    func removeOne() {
        let slab = ImagePlate(folder: freshFolder(), limit: 1_000)
        defer { try? FileManager.default.removeItem(at: slab.folder) }
        slab.write(Data([1]), "a")
        slab.write(Data([2]), "b")
        slab.remove("a")
        #expect(slab.read("a") == nil)
        #expect(slab.read("b") == Data([2]))
    }

    /// The same case as the core's `only_pictures_of_the_named_servers_stay`.
    @Test func onlyPicturesOfTheNamedServersStay() throws {
        let slab = ImagePlate(folder: freshFolder(), limit: 1_000_000)
        let notes = slab.folder.deletingLastPathComponent().appendingPathComponent(slab.folder.lastPathComponent + ".from")
        defer { for file in [slab.folder, notes] { try? FileManager.default.removeItem(at: file) } }
        let shown = try ["https://home.example.de/Items/a/Images/Primary?tag=1&ApiKey=made-up", "https://away.example.de/Items/b/Images/Primary?tag=1",
                         "https://shared.example.de/one/Items/c/Images/Primary?tag=1", "https://shared.example.de/onetwo/Items/d/Images/Primary?tag=1"]
            .map { try #require(URL(string: $0)) }
        let names = try shown.map { try #require(ImagePlate.name($0)) }
        for (name, address) in zip(names, shown) {
            slab.write(Data([1]), name)
            slab.note(name, from: address)
            slab.note(name, from: address)
        }
        let text = try String(contentsOf: notes, encoding: .utf8)
        #expect(text.split(separator: "\n").count == 4, "each once")
        #expect(!text.contains("made-up") && !text.contains("?"))
        // One without a note: nobody knows whose it is.
        slab.write(Data([1]), "0123456789abcdef")

        func left() -> [Bool] { names.map { slab.read($0) != nil } }
        let others = try ["https://away.example.de:443/", "https://shared.example.de/one"].map { try #require(URL(string: $0)) }
        #expect(slab.keepPictures(of: others) == 3)
        #expect(left() == [false, true, true, false])
        // In a new launch too.
        let again = ImagePlate(folder: slab.folder, limit: 1_000_000)
        #expect(again.keepPictures(of: [others[0]]) == 1)
        #expect(left() == [false, true, false, false])
        #expect(again.keepPictures(of: []) == 1)
        #expect(!FileManager.default.fileExists(atPath: notes.path))
    }

    @Test func thePicturesOfOneServerGoAndNothingElse() throws {
        let slab = ImagePlate(folder: freshFolder(), limit: 1_000_000)
        let notes = slab.folder.deletingLastPathComponent().appendingPathComponent(slab.folder.lastPathComponent + ".from")
        defer { for file in [slab.folder, notes] { try? FileManager.default.removeItem(at: file) } }
        let (gone, stays) = (try #require(URL(string: "https://gone.example/a")), try #require(URL(string: "https://stays.example/a")))
        for name in ["one", "both", "other", "nobody knows"] { slab.write(Data([1]), name) }
        slab.note("one", from: gone)
        slab.note("both", from: gone)
        slab.note("both", from: stays)
        slab.note("other", from: stays)
        #expect(slab.removePictures(of: try #require(URL(string: "https://gone.example"))) == 1)
        #expect(["one", "both", "other", "nobody knows"].map { slab.read($0) != nil } == [false, true, true, true])
    }

    @Test("Aufräumen wirft die am längsten nicht gezeigten weg, bis drei Viertel")
    func cleanUp() throws {
        let slab = ImagePlate(folder: freshFolder(), limit: 300)
        defer { try? FileManager.default.removeItem(at: slab.folder) }
        let now = Date()
        for (i, name) in ["alt", "mittel", "neu", "neuer"].enumerated() {
            slab.write(Data(repeating: 7, count: 100), name)
            try FileManager.default.setAttributes(
                [.modificationDate: now.addingTimeInterval(Double(i - 4) * 60)],
                ofItemAtPath: slab.folder.appendingPathComponent(name).path)
        }
        // "alt" was just shown, which makes it the most recent.
        _ = slab.read("alt")
        #expect(slab.cleanUp() == 2)
        #expect(slab.read("alt") != nil)
        #expect(slab.read("neuer") != nil)
        #expect(slab.read("mittel") == nil)
        #expect(slab.read("neu") == nil)
    }

    @Test("Unter der Grenze bleibt alles")
    func underLimit() {
        let slab = ImagePlate(folder: freshFolder(), limit: 1_000)
        defer { try? FileManager.default.removeItem(at: slab.folder) }
        slab.write(Data(repeating: 1, count: 100), "a")
        #expect(slab.cleanUp() == 0)
        #expect(slab.read("a") != nil)
    }
}
