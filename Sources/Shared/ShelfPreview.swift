import CoreGraphics
import Foundation
import ImageIO
#if os(tvOS)
import TVServices
#endif

/// What is on the Top Shelf: the row above the app icon on the Apple TV home
/// screen.
///
/// **The app writes, the extension reads.** The extension runs in its own process,
/// has no access to the app's keychain and should not talk to the server itself: it
/// is called every time someone moves over the icon on the home screen and must show
/// something immediately. So the app puts a finished list into the shared folder
/// every time the home page loads, and the extension only draws it.
///
/// **The pictures lie next to the list**, loaded by the app and named by their file. The system never asks the media server for
/// one, and the list holds no address of it.
struct ShelfEntry: Codable, Sendable, Identifiable, Equatable {
    enum CodingKeys: String, CodingKey {
        case id
        case title = "titel"
        case subline = "unterzeile"
        case picture = "datei"
        case progress = "fortschritt"
    }
    let id: String
    let title: String
    let subline: String?
    /// The name of the picture's file in the shared folder (`Shelf.picture(_:)`); without one the entry shows its title only.
    var picture: String?
    /// Fraction between 0 and 1, only for started items.
    let progress: Double?
}

/// A section with its entries: "Continue Watching", "Next Up", "Recently Added".
struct ShelfCategory: Codable, Sendable, Equatable {
    enum CodingKeys: String, CodingKey {
        case title = "titel"
        case landscape = "quer"
        case entries = "eintraege"
    }
    let title: String
    /// Landscape stills instead of portrait posters. Only "Continue Watching" shows stills, as in the app.
    let landscape: Bool
    var entries: [ShelfEntry]
}

struct ShelfPreview: Codable, Sendable, Equatable {
    enum CodingKeys: String, CodingKey {
        case categories = "rubriken"
    }
    var categories: [ShelfCategory]
}

/// The shared storage location.
final class Shelf: @unchecked Sendable {
    /// Must be in the entitlements of **both** targets, otherwise the folder does not exist for one of them and everything stays silent.
    static let group = "group.de.paulherter.swiftly"

    /// **In `Library/Caches` of the group folder, not its root.**
    ///
    /// tvOS lets apps write only there (plus preferences via UserDefaults). The app
    /// wrote to the root all along, and tvOS rejected it silently. Measured on Apple TV:
    /// group folder reachable, two sections built, "file missing after writing". The
    /// Top Shelf therefore stayed empty; when it ever showed anything, it was an old
    /// leftover.
    static let shared = Shelf(folder: FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?
        .appendingPathComponent("Library/Caches", isDirectory: true))

    /// All pictures together stay below this; one is around 100 KB, and the shelf has at most 40.
    static let limit = 12 * 1024 * 1024
    private static let picturesName = "regalbilder"

    private let folder: URL?
    private let limit: Int
    /// Told after every change of the list.
    private let notice: @Sendable () -> Void
    private let lock = NSLock()
    /// Counts the wipes: what was begun for the account before must not be written afterwards.
    private var turn = 0
    /// The last write error, for ``finding()``.
    private var lastError: String?

    init(folder: URL?, limit: Int = Shelf.limit, notice: @escaping @Sendable () -> Void = Shelf.giveNotice) {
        self.folder = folder
        self.limit = limit
        self.notice = notice
    }

    private var file: URL? { folder?.appendingPathComponent("regal.json") }
    private var pictures: URL? { folder?.appendingPathComponent(Self.picturesName, isDirectory: true) }

    // MARK: The app

    /// To be asked when the list is made: ``fill(_:turn:name:load:)`` writes only while it is the same.
    var now: Int { lock.withLock { turn } }

    /// Stores `preview` with its pictures. First the list with the pictures that are here already, then once more when the missing
    /// ones have come. An entry whose picture does not come stays, with its title.
    ///
    /// `name` gives a picture's file name (`nil`: the entry has none), `load` its bytes from the app's own store or the server.
    /// Never on the main thread.
    func fill(_ preview: ShelfPreview, turn: Int, name: (ShelfEntry) -> String?,
              load: @escaping @Sendable (ShelfEntry) async -> Data?) async {
        guard let pictures else { return }
        var wanted: [(entry: ShelfEntry, landscape: Bool, name: String)] = []
        var named: [String: String] = [:]
        for category in preview.categories {
            for entry in category.entries {
                guard let base = name(entry) else { continue }
                // The same title can stand in two categories with two pictures.
                let file = base + (category.landscape ? "-q.jpg" : "-h.jpg")
                named[Self.place(category, entry)] = file
                wanted.append((entry, category.landscape, file))
            }
        }
        func complete() -> ShelfPreview {
            var out = preview
            for c in out.categories.indices {
                for e in out.categories[c].entries.indices {
                    let file = named[Self.place(out.categories[c], out.categories[c].entries[e])]
                    out.categories[c].entries[e].picture = file.flatMap {
                        FileManager.default.fileExists(atPath: pictures.appendingPathComponent($0).path) ? $0 : nil
                    }
                }
            }
            return out
        }
        write(complete(), turn: turn)
        var missing: [String: (entry: ShelfEntry, landscape: Bool)] = [:]
        for one in wanted where !FileManager.default.fileExists(atPath: pictures.appendingPathComponent(one.name).path) {
            missing[one.name] = (one.entry, one.landscape)
        }
        if !missing.isEmpty {
            // Few at a time: the pages of the app ask for pictures as well.
            var left = Array(missing)
            await withTaskGroup(of: Void.self) { group in
                func next() {
                    guard !Task.isCancelled, now == turn, let one = left.popLast() else { return }
                    group.addTask {
                        guard let data = await load(one.value.entry),
                              let small = Self.shrink(data, to: one.value.landscape ? 900 : 600) else { return }
                        self.keep(small, one.key, turn: turn)
                    }
                }
                for _ in 0..<3 { next() }
                while await group.next() != nil { next() }
            }
            write(complete(), turn: turn)
        }
        // A round that was cut short leaves the tidying to the next one.
        if !Task.isCancelled { tidy(keeping: Set(wanted.map(\.name)), turn: turn) }
    }

    private static func place(_ category: ShelfCategory, _ entry: ShelfEntry) -> String { category.title + "\n" + entry.id }

    private func keep(_ data: Data, _ name: String, turn: Int) {
        guard let pictures else { return }
        lock.withLock {
            guard self.turn == turn, Self.size(pictures) + data.count <= limit else { return }
            try? FileManager.default.createDirectory(at: pictures, withIntermediateDirectories: true)
            try? data.write(to: pictures.appendingPathComponent(name), options: .atomic)
        }
    }

    private func write(_ preview: ShelfPreview, turn: Int) {
        guard let file, let folder, let data = Self.encoded(preview) else { return }
        let changed = lock.withLock { () -> Bool in
            guard self.turn == turn else { return false }
            // Continue only on a real change: the notification below makes tvOS ask the extension again, and that need not happen on every opening of the home page.
            guard (try? Data(contentsOf: file)) != data else { return false }
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                try data.write(to: file, options: .atomic)
                lastError = nil
            } catch {
                lastError = error.localizedDescription
                return false
            }
            return true
        }
        if changed { notice() }
    }

    /// Always the same bytes for the same list, or every load would count as a change.
    private static func encoded(_ preview: ShelfPreview) -> Data? {
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        return try? encoder.encode(preview)
    }

    /// The pictures of titles that left the shelf go.
    private func tidy(keeping names: Set<String>, turn: Int) {
        guard let pictures else { return }
        lock.withLock {
            guard self.turn == turn else { return }
            for name in (try? FileManager.default.contentsOfDirectory(atPath: pictures.path)) ?? [] where !names.contains(name) {
                try? FileManager.default.removeItem(at: pictures.appendingPathComponent(name))
            }
        }
    }

    private static func size(_ folder: URL) -> Int {
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.fileSizeKey])) ?? []
        return files.reduce(0) { $0 + ((try? $1.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0) }
    }

    /// The width of a still, the height of a poster at most `edge`; never larger than it came. `nil` when it is no picture.
    static func shrink(_ data: Data, to edge: Int) -> Data? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let small = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceThumbnailMaxPixelSize: edge,
              ] as CFDictionary) else { return nil }
        let out = NSMutableData()
        guard let target = CGImageDestinationCreateWithData(out, "public.jpeg" as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(target, small, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        return CGImageDestinationFinalize(target) ? out as Data : nil
    }

    /// **Tell the system the shelf has changed.**
    ///
    /// Without this line the app wrote the file and nobody asked for it: tvOS queries
    /// the extension on its own only rarely and remembers the last answer. If the first
    /// query fell in the time before any data existed, the home screen stayed at "empty"
    /// permanently, until a random re-query. That is exactly how it looked in testing:
    /// mostly just the icon, sometimes the right shelf.
    static let giveNotice: @Sendable () -> Void = {
        #if os(tvOS)
        NotificationCenter.default.post(name: NSNotification.Name.TVTopShelfItemsDidChange,
                                        object: nil)
        #endif
    }

    /// **Clearing on sign-out and account switch is mandatory, not cosmetic.**
    ///
    /// The files live in the shared group and survive signing out. Without clearing,
    /// the Top Shelf keeps showing the previous account's movies and series, visible on
    /// the TV home screen to everyone in the room, even after someone explicitly signed
    /// out.
    ///
    /// Gone when this returns; the pictures are only moved aside here and deleted in the background.
    func wipe() {
        lock.withLock {
            turn += 1
            if let file { try? FileManager.default.removeItem(at: file) }
            if let folder, let pictures {
                try? FileManager.default.moveItem(at: pictures, to: folder.appendingPathComponent(Self.picturesName + "-" + UUID().uuidString))
            }
        }
        Task.detached(priority: .utility) { self.removeAside() }
        // Clearing must arrive too: otherwise the home screen keeps showing the previous account's titles after signing out.
        notice()
    }

    /// At the launch: a list that names pictures by their address on the server stays with its titles and is written anew
    /// without the addresses; the next load of the home page brings the pictures. Not on the main thread.
    func replaceOld() {
        removeAside()
        guard let file else { return }
        let changed = lock.withLock { () -> Bool in
            guard let data = try? Data(contentsOf: file) else { return false }
            guard let preview = try? JSONDecoder().decode(ShelfPreview.self, from: data), let new = Self.encoded(preview) else {
                return (try? FileManager.default.removeItem(at: file)) != nil
            }
            guard new != data else { return false }
            do { try new.write(to: file, options: .atomic) } catch { try? FileManager.default.removeItem(at: file) }
            return true
        }
        if changed { notice() }
    }

    private func removeAside() {
        guard let folder else { return }
        for name in (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? [] where name.hasPrefix(Self.picturesName + "-") {
            try? FileManager.default.removeItem(at: folder.appendingPathComponent(name))
        }
    }

    /// For the app's log: whether the app reaches the folder, whether the file is there, how big. The extension has no log, so only a text here and no writing.
    func finding() -> String {
        guard let file else { return "kein Gruppenordner (Berechtigung?)" }
        let size = (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? Int) ?? nil
        let count = pictures.flatMap { try? FileManager.default.contentsOfDirectory(atPath: $0.path).count } ?? 0
        return size.map { "Datei da, \($0) Bytes, \(count) Bilder" }
            ?? "Datei fehlt: \(lock.withLock { lastError } ?? "kein Fehler gemeldet")"
    }

    // MARK: The extension

    func read() -> ShelfPreview? {
        guard let file, let data = try? Data(contentsOf: file) else { return nil }
        return try? JSONDecoder().decode(ShelfPreview.self, from: data)
    }

    /// The picture's file as this process reaches it. `nil` when it is gone (the system empties the folder when space is short):
    /// then the entry shows its title.
    func picture(_ entry: ShelfEntry) -> URL? {
        guard let name = entry.picture, !name.contains("/"), let file = pictures?.appendingPathComponent(name),
              FileManager.default.fileExists(atPath: file.path) else { return nil }
        return file
    }
}
