import SwiftUI
import SwiftlyDesign

/// **What can be done with one song, once, for every page.** Album tracks, artist top songs, search hits, library songs
/// and playlist rows build one `SongActions` from their own model (the model knows the index or the id) and hand it to
/// `SongRow`-like views: the long-press menu (`songMenu`) and the right swipe (`swipeNext`) are drawn from it here, so no
/// page keeps its own copy of the entries, their words or their icons. An entry that is `nil` is not shown.
struct SongActions {
    /// Als Nächstes: the song plays after the running one.
    var next: (() -> Void)?
    /// Zur Warteschlange: the song goes to the end of the queue.
    var queue: (() -> Void)?
    /// Mix zu diesem Song: a mix that starts with the song.
    var mix: (() -> Void)?
    /// Zu Playlist hinzufügen.
    var playlist: (() -> Void)?
    /// The song's heart: `on` is the state now.
    var heart: (on: Bool, toggle: () -> Void)?
    /// Zum Album: opens the song's album; `nil` when the server named none.
    var album: (() -> Void)?
    /// Zum Künstler: opens the song's (first) artist; `nil` when the server named none.
    var artist: (() -> Void)?

    /// The right swipe: "Als Nächstes".
    var swipeNext: SwipeAct? {
        next.map { SwipeAct(symbol: "forward.end", label: "Als Nächstes", run: $0) }
    }
}

extension SongActions {
    /// The entries of the long-press menu, in this order: heart, Als Nächstes, Zur Warteschlange, Mix, Playlist, Zum Album, Zum Künstler. An entry that is
    /// `nil` is left out.
    fileprivate var menuRows: [SwiftlyMenuRowSpec] {
        var rows: [SwiftlyMenuRowSpec] = []
        if let heart { rows.append(.action(id: "heart", label: "Favorit", symbol: heart.on ? "heart.fill" : "heart")) }
        if next != nil { rows.append(.action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end")) }
        if queue != nil { rows.append(.action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list")) }
        if mix != nil { rows.append(.action(id: "mix", label: String(localized: "Mix zu diesem Song"), symbol: "sparkles")) }
        if playlist != nil { rows.append(.action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus")) }
        if album != nil { rows.append(.action(id: "album", label: String(localized: "Zum Album"), symbol: "square.stack")) }
        if artist != nil { rows.append(.action(id: "artist", label: String(localized: "Zum Künstler"), symbol: "person")) }
        return rows
    }

    /// The same entries as VoiceOver actions (a row that reads as one element hides its heart and its swipe).
    fileprivate var spokenActions: [(name: String, run: () -> Void)] {
        var out: [(name: String, run: () -> Void)] = []
        if let heart { out.append((String(localized: "Favorit"), heart.toggle)) }
        if let next { out.append((String(localized: "Als Nächstes"), next)) }
        if let queue { out.append((String(localized: "Zur Warteschlange"), queue)) }
        if let mix { out.append((String(localized: "Mix zu diesem Song"), mix)) }
        if let playlist { out.append((String(localized: "Zu Playlist hinzufügen"), playlist)) }
        if let album { out.append((String(localized: "Zum Album"), album)) }
        if let artist { out.append((String(localized: "Zum Künstler"), artist)) }
        return out
    }

    fileprivate func run(_ id: String) {
        switch id {
        case "heart": heart?.toggle()
        case "next": next?()
        case "queue": queue?()
        case "mix": mix?()
        case "playlist": playlist?()
        case "album": album?()
        case "artist": artist?()
        default: break
        }
    }
}

extension View {
    /// The song's menu entries as VoiceOver actions on a row that is one element.
    func songSpokenActions(_ actions: SongActions) -> some View {
        accessibilityActions {
            ForEach(Array(actions.spokenActions.enumerated()), id: \.offset) { _, entry in
                Button(entry.name, action: entry.run)
            }
        }
    }

    /// The long-press menu of one song (the shared package menu, `swiftlyPressMenu`).
    func songMenu(_ actions: SongActions) -> some View {
        swiftlyPressMenu(shape: .small, rows: { actions.menuRows }, run: { actions.run($0) })
    }
}
