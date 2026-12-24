#if DEBUG
import Foundation
import SwiftlyMusicCore

/// DEBUG only: worst-case data for the break-ui pass. `-MusicWorstCase long|many|empty`:
/// `long` makes every title and line very long (emoji, a word without a break, numbers) and drops every second cover,
/// `many` repeats the rows up to 9999 and says "9999" in the counts, `empty` leaves lists without rows.
/// Pair it with the simulator's content size (`xcrun simctl ui <udid> content_size accessibility-extra-extra-extra-large`).
enum WorstCase {
    static let mode: String? = UserDefaults.standard.string(forKey: "MusicWorstCase")
    static var on: Bool { mode != nil }

    private static let tail = " · Ein ausserordentlich langer Titel mit vielen Wörtern, Emoji 🎶🧑‍🎤🌍 und Zahlen 99999"
    private static let unbroken = "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenwerkstatt"

    static func text(_ s: String, _ n: Int = 0) -> String {
        guard on, mode != "empty", !s.isEmpty else { return s }
        return (n % 3 == 2 ? unbroken : s) + tail
    }
    static func textIf(_ s: String?, _ n: Int = 0) -> String? { s.map { text($0, n) } }

    private static func many<T>(_ rows: [T], _ rename: (T, Int) -> T) -> [T] {
        guard let mode, !rows.isEmpty else { return rows }
        switch mode {
        case "empty": return []
        case "many": return (0 ..< 9999).map { rename(rows[$0 % rows.count], $0) }
        default: return rows.enumerated().map { rename($1, $0) }
        }
    }

    static func tiles(_ tiles: [Tile]) -> [Tile] {
        many(tiles) { t, i in
            var t = t
            t.rowKey += "#\(i)"; t.title = text(t.title, i); t.line = textIf(t.line, i)
            if i % 2 == 1 { t.images = nil; t.mosaic = [] }
            return t
        }
    }
    static func rails(_ rails: [Rail]) -> [Rail] {
        guard on else { return rails }
        return rails.map { var r = $0; r.title = text(r.title); r.tiles = tiles(r.tiles); return r }
    }
    static func entities(_ rows: [EntityRow]) -> [EntityRow] {
        many(rows) { r, i in
            var r = r
            r.key += "#\(i)"; r.title = text(r.title, i); r.line = textIf(r.line, i)
            if i % 2 == 1 { r.images = nil }
            return r
        }
    }
    static func songs(_ rows: [SongRow]) -> [SongRow] {
        many(rows) { r, i in
            var r = r
            r.id += "#\(i)"; r.rowKey += "#\(i)"; r.title = text(r.title, i); r.line = textIf(r.line, i)
            if i % 2 == 1 { r.images = nil }
            return r
        }
    }
    static func tracks(_ rows: [TrackRow]) -> [TrackRow] {
        many(rows) { r, i in
            var r = r
            r.id += "#\(i)"; r.title = text(r.title, i); r.extraArtists = textIf(r.extraArtists, i)
            return r
        }
    }
    static func cards(_ rows: [AlbumCard]) -> [AlbumCard] {
        many(rows) { r, i in
            var r = r
            r.id += "#\(i)"; r.rowKey += "#\(i)"; r.title = text(r.title, i); r.line = textIf(r.line, i)
            if i % 2 == 1 { r.images = nil }
            return r
        }
    }
    private static func facts(_ s: String) -> String { mode == "many" ? "9999 Titel · 999 Stunden · " + text(s) : text(s) }

    static func album(_ view: AlbumView?) -> AlbumView? {
        guard on, var v = view else { return view }
        switch v.screen {
        case .loaded(var head, let rows):
            head.title = text(head.title); head.artistLine = textIf(head.artistLine); head.facts = facts(head.facts)
            if mode == "empty" { v.screen = .empty(head: head, title: "Hier ist noch nichts") }
            else { v.screen = .loaded(head: head, rows: tracks(rows)) }
        default: break
        }
        return v
    }
    static func tracklist(_ view: TrackListView?) -> TrackListView? {
        // `-MusicFake500 1`: a list of 500 songs (the loaded rows repeated), for the first-frame measurement.
        if UserDefaults.standard.bool(forKey: "MusicFake500"), var v = view, case .loaded(let head, let rows) = v.screen, !rows.isEmpty {
            let big = (0 ..< 500).map { i -> SongRow in
                var r = rows[i % rows.count]
                r.id += "#\(i)"; r.rowKey += "#\(i)"; r.index = UInt32(i)
                return r
            }
            v.screen = .loaded(head: head, rows: big)
            return v
        }
        guard on, var v = view else { return view }
        if case .loaded(let head, let rows) = v.screen {
            let rows = songs(rows)
            v.screen = rows.isEmpty ? .empty(head: head, title: "Hier ist noch nichts") : .loaded(head: head, rows: rows)
        }
        return v
    }
    static func artist(_ view: ArtistView?) -> ArtistView? {
        guard on, var v = view else { return view }
        if case .loaded(var head, let top, let albums, let singles, let missing) = v.screen {
            head.name = text(head.name); head.facts = facts(head.facts)
            if mode == "long" { head.genres = head.genres.map { text($0) } + ["Ein sehr langes Genre 🎷"] }
            v.screen = .loaded(head: head, topSongs: songs(top), albums: cards(albums), singles: cards(singles), missing: missing)
        }
        return v
    }
    static func library(_ view: LibraryView) -> LibraryView {
        guard on else { return view }
        var v = view
        if case .loaded(let rows, let end, let refreshing) = v.screen {
            let rows = entities(rows)
            v.screen = rows.isEmpty ? .empty(title: "Hier ist noch nichts")
                : .loaded(rows: rows, end: end, refreshing: refreshing)
        }
        return v
    }
    static func results(_ hits: ResultsView) -> ResultsView {
        guard on else { return hits }
        var h = hits
        h.songs = entities(h.songs); h.albums = entities(h.albums); h.artists = entities(h.artists); h.playlists = entities(h.playlists)
        return h
    }
}
#else
import SwiftlyMusicCore

/// Release: no worst-case data, every hook hands the view back unchanged (the Mac pages call it without `#if`).
enum WorstCase {
    static func rails(_ rails: [Rail]) -> [Rail] { rails }
    static func album(_ view: AlbumView?) -> AlbumView? { view }
    static func tracklist(_ view: TrackListView?) -> TrackListView? { view }
    static func artist(_ view: ArtistView?) -> ArtistView? { view }
    static func library(_ view: LibraryView) -> LibraryView { view }
    static func results(_ hits: ResultsView) -> ResultsView { hits }
}
#endif
