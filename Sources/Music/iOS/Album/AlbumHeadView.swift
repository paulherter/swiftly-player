import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// The centred head of an album: cover, title, artist line, facts ("2024 · 12 Songs · 36 Min.", from the core),
/// then Abspielen and Zufall. The parts are `PageHead` (shared with the playlist and mix pages).
struct AlbumHeadView: View {
    let head: AlbumHead
    let view: AlbumView
    let model: AlbumModel
    var showsButtons = true
    /// Regular width (iPad): the cover is larger (the head stands in its own column).
    var wide = false
    let onPlay: () -> Void

    var body: some View {
        PageHead(
            title: head.title, subtitle: head.artistLine, facts: head.facts, notice: view.notice,
            playLabel: showsButtons ? view.playLabel : nil, shuffleLabel: view.shuffleLabel,
            dismissNotice: model.dismissNotice,
            play: { model.playAll(); onPlay() }, shuffle: { model.shuffle(); onPlay() }
        ) { cover }
    }

    private var cover: some View {
        let address = (head.cover?.px1000 ?? head.cover?.px600 ?? head.cover?.px300).flatMap(URL.init(string:))
        let _ = CoverTintFeeder.shared.expect(address, key: head.tintKey)
        let side = wide ? AlbumMetric.coverSideWide : AlbumMetric.coverSide
        return Picture(url: address, width: side, height: side, corner: AlbumMetric.coverCorner,
                       stand: head.cover?.standIns ?? [], symbolText: "music.note.list", characterSize: 44)
            .pageCoverFinish(corner: AlbumMetric.coverCorner)
    }
}

extension SwiftlyButtonLook {
    /// The shared buttons in Music's colours: the label on the white fill, the quiet surface on the wash (`onTint/fill`,
    /// white at 12 %).
    static var music: SwiftlyButtonLook { music(accent: Theme.accent) }

    /// The same look with the page's accent (the cover's colour on album, playlist and artist pages).
    static func music(accent: Color) -> SwiftlyButtonLook {
        SwiftlyButtonLook(labelOnFill: Theme.onAccent, accent: accent,
                          surface: Color.white.opacity(0.12),          // token-lint: allow onTint/fill #FFFFFF1F
                          pressedSurface: Color.white.opacity(0.2))   // token-lint: allow onTint/fill pressed
    }
}

/// The tracks: number (or the playing marker), title with further artists, a heart for a favourite, duration.
/// Each row swipes right to "Als Nächstes" and has the song menu on a long press (both from `actions`).
struct AlbumTrackList: View {
    let rows: [TrackRow]
    let play: (Int) -> Void
    /// The actions of one track (menu and right swipe).
    let actions: (TrackRow) -> SongActions

    var body: some View {
        LazyVStack(spacing: 0) {
            ForEach(rows, id: \.id) { row in
                StableRow(row: row) { row in
                    let songActions = actions(row)
                    SongSwipeRow(leading: songActions.swipeNext, trailing: nil, onTap: { play(Int(row.index)) }) {
                        AlbumTrack(row: row)
                    }
                    .songMenu(songActions)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: [row.title, row.extraArtists, row.favourite ? String(localized: "Favorit") : nil, row.duration].compactMap { $0 }.joined(separator: ", ")))
                    .accessibilityAddTraits(row.playing ? [.isButton, .isSelected] : .isButton)
                    .accessibilityAction { play(Int(row.index)) }
                    .songSpokenActions(songActions)
                }
                .equatable()
                Rectangle()
                    .fill(Theme.line)
                    .frame(height: 1)   // token-lint: allow hairline of the row
                    .padding(.leading, Theme.edgeSpacing + AlbumMetric.numberWidth + AlbumMetric.rowGap)
            }
        }
        .padding(.top, 20)   // token-lint: allow draft 7 head to list
    }
}

private struct AlbumTrack: View {
    let row: TrackRow

    var body: some View {
        AlbumTrackLine(number: Int(row.number), playing: row.playing, title: row.title, extraArtists: row.extraArtists,
                       favourite: row.favourite, duration: row.duration) { EmptyView() }
    }
}

/// One track line (number or playing marker, title, further artists, heart, duration, and what the page puts on the
/// right). The album page and the page of an album that is not in the library (Holen: a ring) draw the same line.
struct AlbumTrackLine<Trailing: View>: View {
    let number: Int
    var playing = false
    let title: String
    var extraArtists: String?
    var favourite = false
    var duration: String?
    var trailingInset: CGFloat = Theme.edgeSpacing
    @ViewBuilder let trailing: Trailing
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.pageAccent) private var pageAccent
    /// Accessibility sizes: title and further artists may use two lines instead of being cut.
    private var textLines: Int { typeSize.isAccessibilitySize ? 2 : 1 }

    var body: some View {
        HStack(spacing: AlbumMetric.rowGap) {
            Group {
                if playing {
                    Image(icon: "waveform", size: 16)
                        .font(Theme.glyphRow)
                        .foregroundStyle(pageAccent ?? Theme.accent)
                } else {
                    Text(verbatim: String(number))
                        .growing(Theme.bodyStep)
                        .monospacedDigit()
                        .lineLimit(1)
                        .minimumScaleFactor(0.5)
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
            }
            .frame(width: AlbumMetric.numberWidth)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: title)
                    .growing(Theme.bodyLargeStep)
                    .foregroundStyle(Theme.font)
                    .lineLimit(textLines)
                if let extraArtists {
                    Text(verbatim: extraArtists)
                        .growing(Theme.captionDefaultStep)
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .lineLimit(textLines)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if favourite {
                Image(icon: "heart.fill", size: 13)
                    .font(Theme.glyphInline)
                    .foregroundStyle(pageAccent ?? Theme.accent)
            }
            if let duration {
                Text(verbatim: duration)
                    .growing(Theme.captionDefaultStep)
                    .monospacedDigit()
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .foregroundStyle(Theme.fontVeryQuiet)
            }
            trailing
        }
        .padding(.leading, Theme.edgeSpacing)
        .padding(.trailing, trailingInset)
        .frame(minHeight: AlbumMetric.rowHeight)
        .contentShape(Rectangle())
    }
}
