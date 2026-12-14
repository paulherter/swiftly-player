import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

extension View {
    /// The edge and the lift of a page cover (draft 7: white 8 % edge, shadow y 12 blur 32).
    func pageCoverFinish(corner: CGFloat = Theme.cornerTile) -> some View {
        overlay {
            RoundedRectangle(cornerRadius: corner, style: .continuous)
                .strokeBorder(Color.white.opacity(0.08), lineWidth: CGFloat(SwiftlyDesignTokens.Touch.musicCoverEdgeWidth))   // token-lint: allow cover edge #FFFFFF14
        }
        .softShadow(corner: corner)
        .accessibilityHidden(true)
    }
}

/// **The centred head of a list page** (album, playlist, Lieblingssongs, mix): the cover the caller draws, title, an
/// optional accent line (the artist), facts, a notice from the core, then Abspielen and Zufall.
struct PageHead<Cover: View>: View {
    let title: String
    var subtitle: String?
    let facts: String
    var notice: String?
    /// `nil` hides both buttons (an empty list).
    var playLabel: String?
    let shuffleLabel: String
    let dismissNotice: () -> Void
    let play: () -> Void
    let shuffle: () -> Void
    @ViewBuilder let cover: Cover
    @Environment(\.pageAccent) private var pageAccent

    var body: some View {
        VStack(spacing: AlbumMetric.headGap) {
            cover
            texts
            if let notice {
                Button(action: dismissNotice) {
                    Text(verbatim: notice)
                        .growing(Theme.captionDefaultStep)
                        .foregroundStyle(Theme.fontQuiet)
                        .multilineTextAlignment(.center)
                }
                .buttonStyle(SwiftlyWashPressStyle(.dim))
            }
            if let playLabel {
                PageButtons(playLabel: playLabel, shuffleLabel: shuffleLabel, play: play, shuffle: shuffle)
            }
        }
        .padding(.top, AlbumMetric.headTop)
        .padding(.horizontal, Theme.edgeSpacing)
        .frame(maxWidth: .infinity)
    }

    private var texts: some View {
        VStack(spacing: AlbumMetric.textGap) {
            Text(verbatim: title)
                .font(Theme.rail)
                .tracking(Theme.lockSection)
                .foregroundStyle(Theme.font)
                .multilineTextAlignment(.center)
                .lineLimit(3)
                .accessibilityAddTraits(.isHeader)
            if let subtitle {
                Text(verbatim: subtitle)
                    .growing(Theme.bodyLargeStep)
                    .foregroundStyle(pageAccent ?? Theme.accent)
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
            }
            Text(verbatim: facts)
                .growing(Theme.captionDefaultStep)
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
                .lineLimit(2)
        }
        .frame(maxWidth: .infinity)
    }
}

/// Abspielen and Zufall in equal halves (draft 7/8; the same two buttons on every list page).
struct PageButtons: View {
    let playLabel: String
    let shuffleLabel: String
    let play: () -> Void
    let shuffle: () -> Void
    @Environment(\.pageAccent) private var pageAccent

    /// Play and Shuffle are one pair: the same corner, so neither looks like the other's neighbour.
    private static let corner = SwiftlyTokens.Radius.button

    var body: some View {
        let look = SwiftlyButtonLook.music(accent: pageAccent ?? Theme.accent)
        // Equal halves of the row the buttons stand in. `containerRelativeFrame` measured the scroll view, the whole page:
        // right on the iPhone, but on the iPad the head is a column and the halves ran over the track list.
        HStack(spacing: 12) {   // token-lint: allow draft 7 button gap
            Button(action: play) { Text(verbatim: playLabel) }
                // Its own half already: no wide cap on top (the cap inside the half shrank it to a dot on the iPad).
                .buttonStyle(SwiftlyButtonStyle(.play, look: look, radius: Self.corner))
                // The package button draws its own label: the word stays its accessibility handle (UI tests find "Abspielen" by it).
                .accessibilityIdentifier(playLabel)
                .frame(maxWidth: .infinity)
            Button(action: shuffle) {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Image(icon: "shuffle", size: 17)
                    Text(verbatim: shuffleLabel).lineLimit(1).minimumScaleFactor(0.8)
                }
            }
                // Large: the secondary's height then matches the play button beside it (both equally thick).
                .buttonStyle(SwiftlyButtonStyle(.secondary, size: .large, look: look, radius: Self.corner))
                .frame(maxWidth: .infinity)
        }
    }
}

/// The round heart of a nav row (album, playlist, artist); filled in the accent when it is a favourite.
struct PageHeart: View {
    let on: Bool
    let toggle: () -> Void
    @Environment(\.pageAccent) private var pageAccent

    var body: some View {
        Button(action: toggle) {
            Image(icon: on ? "heart.fill" : "heart", size: 22)
                .font(Theme.glyphBar)
                .foregroundStyle(on ? (pageAccent ?? Theme.accent) : Theme.font)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(Text("Favorit"))
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// The round "…" button of a nav row; the page draws its menu under it.
struct PageMore: View {
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            Image(icon: "ellipsis", size: 22)
                .font(Theme.glyphBar)
                .foregroundStyle(Theme.font)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(Text("Mehr"))
    }
}

/// One list row that is only rebuilt when what it shows changes: `Equatable` on the row record (id, playing, favourite,
/// title, ... all live in it) and on `extra` (what the page adds outside the record). The page's closures are NOT compared,
/// so a parent update that changes nothing visible costs one `==` per row instead of a new `SongActions` and a rebuilt
/// swipe row. Album tracks and song rows of every list page use this one host.
@MainActor
struct StableRow<Row: Equatable, Content: View>: View, @MainActor Equatable {
    let row: Row
    var extra: AnyHashable?
    @ViewBuilder let content: (Row) -> Content

    static func == (a: Self, b: Self) -> Bool { a.row == b.row && a.extra == b.extra }

    var body: some View { content(row) }
}

/// A song as a row (draft 8 `songRow`: 44 pt cover, title, quiet line, heart for a favourite, duration; 60 pt high).
/// The playing song carries the waveform on its cover. Long press opens the song's menu and the row swipes right to
/// "Als Nächstes" (both from `SongActions`, built once for every page); with `remove` it swipes left to take the song
/// out of its playlist.
struct SongRowView: View {
    let row: SongRow
    let play: () -> Void
    let actions: SongActions
    var remove: SwipeAct?
    var proofOpen: SwipeSide?

    var body: some View {
        SongSwipeRow(
            leading: actions.swipeNext,
            trailing: remove,
            proofOpen: proofOpen,
            onTap: play
        ) { SongRowContent(row: row, heart: actions.heart?.toggle ?? {}) }
        .songMenu(actions)
        .musicPointer()
        .accessibilityElement(children: .ignore)
        .accessibilityIdentifier("song-row-\(row.index)")
        .accessibilityLabel(Text(verbatim: [row.title, row.line, row.duration].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(row.playing ? [.isButton, .isSelected] : .isButton)
        .songSpokenActions(actions)
        .accessibilityAction { play() }
    }
}

/// What a song row shows: the shared media row (cover with the playing waveform, title, line, heart or duration),
/// without any button around it.
struct SongRowContent: View {
    let row: SongRow
    var showsDuration = true
    /// The heart of a favourite; the row's own menu has the same entry.
    var heart: () -> Void = {}
    @Environment(\.pageAccent) private var pageAccent

    /// The row's look with the page's accent, so the playing title matches the album page.
    private var look: SwiftlyRowLook {
        var look = MusicPartsA.rowLook
        if let pageAccent { look.accent = pageAccent }
        return look
    }

    var body: some View {
        SwiftlyRow(media: .song, cover: cover, title: Text(verbatim: row.title),
                   under: row.line.map { Text(verbatim: $0) }, accessory: accessory, playing: row.playing, look: look)
    }

    private var accessory: SwiftlyRowAccessory {
        if row.favourite {
            let label = Text("Favorit")
            if showsDuration, let duration = row.duration {
                return .heartAndDuration(isOn: true, label: label, toggle: heart, duration: Text(verbatim: duration))
            }
            return .heart(isOn: true, label: label, toggle: heart)
        }
        if showsDuration, let duration = row.duration { return .duration(Text(verbatim: duration)) }
        return .none
    }

    private var cover: some View {
        CoverImage(urls: row.images, tintKey: row.tintKey, side: SwiftlyTokens.Size.rowCover)
            .overlay {
                if row.playing {
                    ZStack {
                        Color.black.opacity(0.45)   // token-lint: allow playing veil on a cover
                        Image(icon: "waveform", size: 18)
                            .font(Theme.glyphControlSmall)
                            .foregroundStyle(Theme.accent)
                    }
                }
            }
    }
}

/// An album (or single) of an artist or a genre as a tile: cover, title, quiet line.
struct AlbumCardTile: View {
    let card: AlbumCard
    let side: CGFloat
    @Environment(\.musicPush) private var push

    var body: some View {
        MusicTile(images: card.images, tintKey: card.tintKey, title: card.title, line: card.line, side: side, zoom: .album(id: card.id)) {
            AlbumOpen.open(id: card.id, trackCount: card.trackCount, push: push)
        }
        .albumMenu(card.id, shape: .tile)
    }
}

/// A section heading with an optional "Alle ›" action (the same heading and the same button as Start).
struct PageHeading: View {
    let title: String
    /// When set, "Alle ›" stands at the right.
    var all: (() -> Void)?
    /// Side inset; the wide layout's rails pass `Theme.margin(wide:)`.
    var inset: CGFloat = Theme.edgeSpacing

    var body: some View {
        // Full width and leading: without "Alle" the header is only as wide as its title and a VStack centred it.
        MusicRailHeader(title: title, all: all)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, inset)
    }
}

/// The icon and the label inside Abspielen / Zufall (and the genre mix button).
struct AlbumButtonLabel: View {
    let icon: String
    let text: String

    var body: some View {
        HStack(spacing: 9) {   // token-lint: allow draft 7 button icon gap
            Image(icon: icon, size: 17)
                .growing(Theme.bodyLargeStep)
            Text(verbatim: text)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
    }
}

extension View {
    /// iPad pointer: the system highlight on a tile or row. Touch never hovers, so the iPhone is untouched.
    func musicPointer() -> some View { hoverEffect(.highlight) }

    /// Regular width, grid pages: the whole column (header rows and grid) stops at `gridMaxWidth` and stands centred, so
    /// the edges agree with the capped grid in windows wider than that.
    func musicGridColumn(wide: Bool) -> some View {
        frame(maxWidth: wide ? SwiftlyTokens.Size.gridMax : .infinity)
            .frame(maxWidth: .infinity)
    }

    /// Regular width (iPad): the content stands centred at `Theme.readWidth`; compact width is untouched.
    func musicReadColumn(wide: Bool) -> some View {
        frame(maxWidth: wide ? Theme.readWidth : .infinity)
            .frame(maxWidth: .infinity)
    }
}
