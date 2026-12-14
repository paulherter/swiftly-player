import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of the Mac album page (the iPad's wide album: head column left, track list right; the desktop page margin).
enum MusicMacAlbumMetric {
    static let cover: CGFloat = 280          // token-lint: allow wide album cover, as on the iPad
    static let coverCorner: CGFloat = 20     // token-lint: allow radius.cover-big, no token yet
    static let headColumn: CGFloat = 280     // token-lint: allow head column = cover width
    static let columnGap: CGFloat = 48       // token-lint: allow head column to list
    static let headGap: CGFloat = 20         // token-lint: allow head gap, as on the phone
    static let textGap: CGFloat = 4          // token-lint: allow title/artist/facts gap
    static let rowHeight: CGFloat = 44       // token-lint: allow track row, as on the phone
    static let rowGap: CGFloat = 12          // token-lint: allow track row gap
    static let rowCorner: CGFloat = 8        // token-lint: allow hover tint corner
    static let rowInset: CGFloat = 12        // token-lint: allow row inner padding
    static let numberWidth: CGFloat = 28     // token-lint: allow track number column
    /// **The number column fits the longest number of the list.** A playlist with 1000 songs no longer shrinks its
    /// numbers to half size; the column grows by one tabular digit per digit (about 0.62 em of the row's number type).
    static func numberWidth(longest: Int) -> CGFloat {
        let type = SwiftlyTokens.TypeScale.bodyDefault
        let digits = CGFloat(String(max(longest, 0)).count)
        return max(numberWidth, (digits * (type.size * 0.62 + type.tracking)).rounded(.up))   // token-lint: allow tabular digit advance
    }
    static let listMin: CGFloat = 420        // token-lint: allow narrowest list beside the head
    static let favouritesGlyph: CGFloat = 64 // token-lint: allow heart on the Lieblingssongs cover, as on the phone
    static let maxWidth: CGFloat = 1100      // token-lint: allow widest page
}

/// **One album on `AlbumModel` for the Mac:** the same core data and states as the phone's `AlbumScreen`. Head left
/// (cover, title, artist, facts, Abspielen and Zufall), the tracks right: a click selects, double click or Return plays,
/// arrows move, the row under the pointer is tinted, the song menu is the package's (a right click here).
struct MusicMacAlbum: View {
    let albumId: String
    let back: () -> Void

    @State private var model: AlbumModel?

    var body: some View {
        MusicMacTrackPage(identifier: "music-album", state: state, back: back,
                          play: { model?.play(from: $0.index); played() }, cover: cover,
                          menuRows: menuRows, run: run)
            .task(id: albumId) {
                let made = AppCore.shared.session.albumModel(albumId: albumId)
                model = made
                made.load()
                await made.observe()
            }
    }

    /// The cover the wash takes its colours from.
    private var cover: URL? {
        let head: AlbumHead?
        switch WorstCase.album(model?.view)?.screen {
        case .loaded(let loaded, _)?: head = loaded
        case .empty(let loaded, _)?: head = loaded
        default: head = nil
        }
        return (head?.cover?.px600 ?? head?.cover?.px300).flatMap(URL.init(string:))
    }

    private var state: MusicMacTrackPageState<MusicMacPageHead<MusicMacAlbumCover>> {
        guard let view = WorstCase.album(model?.view) else { return .loading }
        switch view.screen {
        case .loading: return .loading
        case .loaded(let head, let rows):
            return .loaded(head: headView(head, view: view, showsButtons: true), tracks: rows.map(MusicMacTrack.init))
        case .empty(let head, let title):
            return .empty(head: headView(head, view: view, showsButtons: false), text: title)
        case .error(let message, let retryLabel):
            return .error(message: message, retryLabel: retryLabel, retry: { model?.retry() })
        }
    }

    private func headView(_ head: AlbumHead, view: AlbumView, showsButtons: Bool) -> MusicMacPageHead<MusicMacAlbumCover> {
        let address = (head.cover?.px1000 ?? head.cover?.px600 ?? head.cover?.px300).flatMap(URL.init(string:))
        let artistId = head.artistId
        return MusicMacPageHead(
            title: head.title, line: head.artistLine,
            lineAction: artistId.map { id in { MusicMacNavigator.shared.openArtist(id: id) } },
            facts: head.facts, notice: view.notice, dismissNotice: { model?.dismissNotice() },
            buttons: showsButtons ? (view.playLabel, view.shuffleLabel) : nil,
            play: { model?.playAll(); played() }, shuffle: { model?.shuffle(); played() },
            menu: headMenu(head), runMenu: { runHead($0, head: head) }
        ) {
            MusicMacAlbumCover(address: address, albumId: albumId, favourite: head.favourite)
        }
    }

    /// The head's "…" menu, the phone's album menu: Als Nächstes, Zur Warteschlange, Playlist, Zum Künstler, Favorit.
    private func headMenu(_ head: AlbumHead) -> [SwiftlyMenuRowSpec] {
        var rows: [SwiftlyMenuRowSpec] = [
            .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
            .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
            .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus"),
        ]
        if head.artistId != nil { rows.append(.action(id: "artist", label: String(localized: "Zum Künstler"), symbol: "person")) }
        rows.append(.divider)
        rows.append(.action(id: "favourite",
                            label: head.favourite ? String(localized: "Aus Favoriten entfernen") : String(localized: "Zu Favoriten"),
                            symbol: head.favourite ? "heart.fill" : "heart"))
        return rows
    }

    private func runHead(_ id: String, head: AlbumHead) {
        switch id {
        case "next": model?.playNext()
        case "queue": model?.addToQueue()
        case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.album(id: albumId))
        case "artist": if let artist = head.artistId { MusicMacNavigator.shared.openArtist(id: artist) }
        case "favourite": model?.toggleFavourite(.album)
        default: break
        }
    }

    private func menuRows(_ row: MusicMacTrack) -> [SwiftlyMenuRowSpec] {
        [.action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
         .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
         .action(id: "mix", label: String(localized: "Mix zu diesem Song"), symbol: "sparkles"),
         .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus")]
    }

    private func run(_ id: String, row: MusicMacTrack) {
        switch id {
        case "next": model?.songPlayNext(row.index)
        case "queue": model?.songAddToQueue(row.index)
        case "mix": model?.songMix(row.index)
        case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id]))
        case "artist": if let id = row.artistId { MusicMacNavigator.shared.openArtist(id: id) }
        default: break
        }
    }

    /// An album started: the recently-heard rail on Start changes.
    private func played() { AppCore.shared.session.recentChanged() }
}

/// The album cover in the page head, a named type so the page state can name its head.
struct MusicMacAlbumCover: View {
    let address: URL?
    let albumId: String
    let favourite: Bool?

    var body: some View {
        Picture(url: address, width: MusicMacAlbumMetric.cover, height: MusicMacAlbumMetric.cover, corner: 0,
                symbolText: "music.note.list", characterSize: 44)
            .musicMacAlbumMenu(albumId, favourite: favourite)
    }
}
