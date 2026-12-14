#if DEBUG || SWIFTLY_PROBE
import SwiftUI
import UIKit
import SwiftlyMusicCore

/// **DEBUG-only stand-in for the player** (steps A3/A4), so the mini player and the sheet can be shown and driven
/// in the simulator before any real source exists: a short queue of test songs with their own covers and tints,
/// previous/next with the signed `step`, shuffle and repeat flags, a position that runs and a seek bar that can
/// be dragged.
///
/// **What A5/R6 replace:** `make()` is called only from `MusicRoot` in DEBUG builds. A5 feeds `tints` from the
/// core's `cover_tint`; A6/R4 provide the song, `step`, position and play state from the player model. Then
/// this file and `DebugCover.png` are deleted. The pictures are neutral generated test cards, never real covers.
///
/// Proof runs can load other songs with the launch argument `-DebugSongs <file.json>` (title, artist, cover file,
/// quality, `tints` mini/top/deep as hex, optional `position`, `duration`, `playing`); the file stays outside the repo.
@MainActor
final class DebugNowPlaying {
    struct Song {
        let id: String
        let title: String
        let artist: String
        let cover: UIImage?
        let tints: SheetTints
        let quality: String?
    }

    private(set) var songs: [Song]
    private var index = 0
    let source: NowPlayingSource
    private var ticker: Task<Void, Never>?

    static func make() -> NowPlayingSource {
        let fake = DebugNowPlaying()
        retained = fake
        return fake.source
    }

    /// The stand-in lives as long as the app.
    private static var retained: DebugNowPlaying?

    private init() {
        var duration: TimeInterval = 214
        var position: TimeInterval = 83
        var playing = true
        var loaded: [Song] = []
        if let path = UserDefaults.standard.string(forKey: "DebugSongs"), let file = Self.load(path) {
            loaded = file.songs
            duration = file.duration ?? duration
            position = file.position ?? position
            playing = file.playing ?? playing
        }
        songs = loaded.isEmpty ? Self.testSongs() : loaded
        for song in songs { CoverWash.prewarm(song.cover) }
        let first = songs[0]
        source = NowPlayingSource(id: first.id, title: first.title, artist: first.artist, cover: first.cover,
                                  tints: first.tints, quality: first.quality, isPlaying: playing,
                                  position: position, duration: duration)
        source.onNext = { [weak self] in self?.skip(1) }
        source.onPrevious = { [weak self] in self?.skip(-1) }
        source.onSeek = { [weak self] seconds in self?.source.position = seconds }
        ticker = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(500))
                guard let s = self?.source, s.isPlaying, !s.scrubbing, UserDefaults.standard.string(forKey: "DebugFreeze") == nil
                else { continue }
                s.position = min(s.position + 0.5, s.duration)
                self?.publishLyrics()
                if s.position >= s.duration { self?.skip(1) }
            }
        }
        installPanes()
    }

    // MARK: Lyrics and queue (the stand-in keeps its own copy and edits it like the core does)

    /// One queue entry of the fake queue.
    private struct Entry { let id: UInt64; let title: String; let artist: String }
    private var entries: [Entry] = []
    private var runningEntry: UInt64 = 0
    private var removed: (entry: Entry, index: Int)?
    private var lyricsMode = "synced"
    private static let lineGap: Double = 4   // seconds between two fake lines

    private func installPanes() {
        lyricsMode = UserDefaults.standard.string(forKey: "DebugLyrics") ?? "synced"
        var id: UInt64 = 1
        for song in songs { entries.append(Entry(id: id, title: song.title, artist: song.artist)); id += 1 }
        for i in 4...9 { entries.append(Entry(id: id, title: "Testlied Nummer \(i)", artist: "Testkünstlerin \(i)")); id += 1 }
        runningEntry = entries[0].id
        publishQueue()
        publishLyrics()
        source.onSeekToLyric = { [weak self] i in
            guard let self, self.source.lyrics.lines.indices.contains(i) else { return }
            self.source.position = Double(self.source.lyrics.lines[i].startMs) / 1000
            SheetProbe.mark("lyrics seek line=\(i)")
            self.publishLyrics()
        }
        source.onRetryLyrics = { [weak self] in self?.lyricsMode = "synced"; self?.publishLyrics() }
        source.onPlayFromQueue = { [weak self] entry in
            guard let self else { return }
            self.runningEntry = entry
            if let i = self.entries.firstIndex(where: { $0.id == entry }), i < self.songs.count { self.set(index: i, step: 1) }
            self.publishQueue()
        }
        source.onRemoveFromQueue = { [weak self] entry in
            guard let self, let i = self.entries.firstIndex(where: { $0.id == entry }), entry != self.runningEntry else { return }
            self.removed = (self.entries.remove(at: i), i)
            self.publishQueue(undo: self.removed?.entry.title)
            SheetProbe.mark("queue remove entry=\(entry)")
        }
        source.onRestoreRemoved = { [weak self] in
            guard let self, let removed = self.removed else { return }
            self.entries.insert(removed.entry, at: min(removed.index, self.entries.count))
            self.removed = nil
            self.publishQueue()
        }
        source.onDismissUndo = { [weak self] in self?.removed = nil; self?.publishQueue() }
        source.onClearUpcoming = { [weak self] in
            guard let self, let run = self.entries.firstIndex(where: { $0.id == self.runningEntry }) else { return }
            self.entries.removeSubrange((run + 1)...)
            self.publishQueue()
        }
        source.onMoveInQueue = { [weak self] from, to in
            guard let self, self.entries.indices.contains(from), self.entries.indices.contains(to) else { return }
            let entry = self.entries.remove(at: from)
            self.entries.insert(entry, at: to)
            SheetProbe.mark("queue core move from=\(from) to=\(to) order=\(self.entries.map(\.id))")
            self.publishQueue()
        }
    }

    private func publishQueue(undo: String? = nil) {
        let run = entries.firstIndex { $0.id == runningEntry } ?? 0
        let rows = entries.enumerated().map { i, e in
            QueueRow(entry: e.id, trackId: "t\(e.id)", title: e.title, artist: e.artist, album: nil, duration: 200,
                     cover: nil, place: i < run ? .played : i == run ? .current : .upcoming)
        }
        source.queue = QueuePart(rows: rows, current: UInt32(run), repeat: source.repeatMode == .off ? .off : source.repeatMode == .all ? .all : .one,
                                 shuffle: source.shuffle, undoTitle: undo ?? removed?.entry.title)
    }

    private func publishLyrics() {
        let state: LyricsState
        var lines: [LyricsLine] = []
        switch lyricsMode {
        case "none": state = .missing
        case "failed": state = .failed
        case "loading": state = .loading
        case "disabled": state = .disabled
        case "plain":
            state = .plain
            lines = Self.words.map { LyricsLine(text: $0, startMs: 0) }
        default:
            state = .synced
            lines = Self.words.enumerated().map { LyricsLine(text: $1, startMs: UInt64(Double($0) * Self.lineGap * 1000)) }
        }
        var current: UInt32?
        if state == .synced {
            let index = Int(source.position / Self.lineGap)
            current = index < lines.count ? UInt32(index) : UInt32(lines.count - 1)
        }
        let part = LyricsPart(trackId: source.id, state: state, lines: lines, current: current)
        if source.lyrics != part { source.lyrics = part }
    }

    /// Neutral made-up lines (a few long ones and an empty one: a pause).
    private static let words = [
        "Erste Zeile des Testtexts", "Eine zweite Zeile, die etwas länger ist als die erste", "Dritte Zeile", "",
        "Vierte Zeile nach der Pause", "Fünfte Zeile mit einem sehr langen Text, der in der Mitte umbrechen muss, damit man sieht, wie es aussieht",
        "Sechste Zeile", "Siebte Zeile", "Achte Zeile klingt leise", "Neunte Zeile", "Zehnte Zeile", "Elfte Zeile",
        "Zwölfte Zeile", "Dreizehnte Zeile", "Vierzehnte Zeile", "Fünfzehnte Zeile", "Sechzehnte Zeile", "Siebzehnte Zeile",
        "Achtzehnte Zeile", "Neunzehnte Zeile", "Zwanzigste Zeile", "Einundzwanzigste Zeile", "Zweiundzwanzigste Zeile",
        "Dreiundzwanzigste Zeile", "Vierundzwanzigste Zeile", "Letzte Zeile des Testtexts"
    ]

    /// Previous with more than 3 s played starts the song again (like every player).
    private func skip(_ direction: Int) {
        if direction < 0, source.position > 3 {
            source.position = 0
            return
        }
        set(index: (index + direction + songs.count) % songs.count, step: direction)
    }

    private func set(index new: Int, step direction: Int) {
        index = new
        let song = songs[index]
        source.step = direction
        source.id = song.id
        source.title = song.title
        source.artist = song.artist
        source.cover = song.cover
        source.tints = song.tints
        source.quality = song.quality
        source.position = 0
        if entries.indices.contains(index) { runningEntry = entries[index].id }
        publishQueue()
        publishLyrics()
    }

    // MARK: Songs

    private struct SongFile: Decodable {
        struct Item: Decodable {
            struct Tints: Decodable { let mini: String; let top: String; let deep: String }
            let title: String
            let artist: String
            let cover: String
            let quality: String?
            let tints: Tints?
        }
        let songs: [Item]
        let position: Double?
        let duration: Double?
        let playing: Bool?
    }

    private static func load(_ path: String) -> (songs: [Song], position: Double?, duration: Double?, playing: Bool?)? {
        guard let data = FileManager.default.contents(atPath: path),
              let file = try? JSONDecoder().decode(SongFile.self, from: data) else { return nil }
        let songs = file.songs.enumerated().map { i, item -> Song in
            let image = UIImage(contentsOfFile: item.cover)
            let tints = item.tints.map { SheetTints(mini: rgb($0.mini), top: rgb($0.top), deep: rgb($0.deep)) }
                ?? SheetTints.derived(fromMini: averageTint(of: image))
            return Song(id: "file-\(i)", title: item.title, artist: item.artist, cover: image, tints: tints,
                        quality: item.quality)
        }
        return (songs, file.position, file.duration, file.playing)
    }

    private static func rgb(_ hex: String) -> SheetRGB {
        let v = UInt32(hex.trimmingCharacters(in: CharacterSet(charactersIn: "#")), radix: 16) ?? 0x202020
        return SheetRGB(red: Double((v >> 16) & 0xFF) / 255, green: Double((v >> 8) & 0xFF) / 255,
                        blue: Double(v & 0xFF) / 255)
    }

    private static func testSongs() -> [Song] {
        let base = Bundle.main.path(forResource: "DebugCover", ofType: "png").flatMap { UIImage(contentsOfFile: $0) }
        let names: [(String, String, CGFloat)] = [("Testlied mit einem recht langen Titel", "Testkünstlerin", 0.60),
                                                  ("Zweites Testlied", "Zweite Künstlerin", 0.02),
                                                  ("Drittes Testlied", "Dritte Künstlerin", 0.33)]
        return names.enumerated().map { i, n in
            let image = i == 0 ? base : card(hue: n.2)
            return Song(id: "test-\(i)", title: n.0, artist: n.1, cover: image,
                        tints: SheetTints.derived(fromMini: averageTint(of: image)), quality: i == 1 ? nil : "Verlustfrei")
        }
    }

    /// A neutral generated test card: a diagonal gradient and two rings.
    private static func card(hue: CGFloat) -> UIImage {
        let size = CGSize(width: 600, height: 600)
        return UIGraphicsImageRenderer(size: size).image { context in
            let colors = [UIColor(hue: hue, saturation: 0.45, brightness: 0.78, alpha: 1).cgColor,   // token-lint: allow generated test card, debug only
                          UIColor(hue: hue, saturation: 0.6, brightness: 0.34, alpha: 1).cgColor]   // token-lint: allow generated test card, debug only
            let gradient = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colors as CFArray, locations: [0, 1])!
            context.cgContext.drawLinearGradient(gradient, start: .zero, end: CGPoint(x: size.width, y: size.height), options: [])
            context.cgContext.setStrokeColor(UIColor.white.withAlphaComponent(0.4).cgColor)
            context.cgContext.setLineWidth(10)
            context.cgContext.strokeEllipse(in: CGRect(x: 150, y: 150, width: 300, height: 300))
            context.cgContext.strokeEllipse(in: CGRect(x: 230, y: 230, width: 140, height: 140))
        }
    }

    /// A dark tone from the picture's average: stand-in for `tint/mini` from the core.
    private static func averageTint(of image: UIImage?) -> SheetRGB {
        guard let cg = image?.cgImage else { return SheetRGB(red: 0.2, green: 0.22, blue: 0.28) }
        var pixel = [UInt8](repeating: 0, count: 4)
        let space = CGColorSpaceCreateDeviceRGB()
        pixel.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(data: buffer.baseAddress, width: 1, height: 1, bitsPerComponent: 8,
                                          bytesPerRow: 4, space: space,
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
            context.interpolationQuality = .medium
            context.draw(cg, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        let k = 0.42
        return SheetRGB(red: Double(pixel[0]) / 255 * k, green: Double(pixel[1]) / 255 * k, blue: Double(pixel[2]) / 255 * k)
    }
}
#endif
