import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// One track line for every Mac track page (album, playlist, Lieblingssongs): the album's `TrackRow` and the playlist's
/// `SongRow` both become this, so the list, its keys and its menu exist once.
struct MusicMacTrack: Identifiable, Hashable {
    /// The row's own key: a playlist can hold the same song twice, and selection, dragging and scrolling mean one of them.
    let id: String
    let index: Int
    let number: Int
    let title: String
    let extra: String?
    let duration: String?
    let playing: Bool
    let favourite: Bool
    /// The song's album and (first) artist, when the core knows them (the playlist's `SongRow`; the album's `TrackRow` carries the artist only, you are on the album).
    var albumId: String?
    var artistId: String?
    /// The song's id where it differs from the row's key (a playlist).
    var songId: String?

    var trackId: String { songId ?? id }
}

/// "Zum Album" and "Zum Künstler" for a song menu: an entry only when the core has the id.
func musicMacGoToRows(albumId: String?, artistId: String?) -> [SwiftlyMenuRowSpec] {
    var rows: [SwiftlyMenuRowSpec] = []
    if albumId != nil { rows.append(.action(id: "album", label: String(localized: "Zum Album"), symbol: "square.stack")) }
    if artistId != nil { rows.append(.action(id: "artist", label: String(localized: "Zum Künstler"), symbol: "person")) }
    return rows
}

extension View {
    /// The context menu's actions as VoiceOver actions: a menu on a right click is out of reach without a pointer.
    func musicMacMenuActions(_ rows: [SwiftlyMenuRowSpec], run: @escaping (String) -> Void) -> some View {
        accessibilityActions {
            ForEach(rows) { spec in
                if case let .action(id, label, _, _) = spec { Button(label) { run(id) } }
            }
        }
    }
}

extension MusicMacTrack {
    init(_ row: TrackRow) {
        self.init(id: row.id, index: Int(row.index), number: Int(row.number), title: row.title, extra: row.extraArtists,
                  duration: row.duration, playing: row.playing, favourite: row.favourite, artistId: row.artistId)
    }

    /// A playlist song: its place in the list is the number, the artist line stands under the title.
    init(_ row: SongRow) {
        self.init(id: row.rowKey, index: Int(row.index), number: Int(row.index) + 1, title: row.title, extra: row.line,
                  duration: row.duration, playing: row.playing, favourite: row.favourite,
                  albumId: row.albumId, artistId: row.artistId, songId: row.id)
    }
}

/// What a track page shows: the core's four states, head already turned into a view.
enum MusicMacTrackPageState<Head: View> {
    case loading
    case loaded(head: Head, tracks: [MusicMacTrack])
    case empty(head: Head, text: String)
    case error(message: String, retryLabel: String, retry: () -> Void)
}

/// **The one Mac page frame for a head and a track list** (album, playlist, Lieblingssongs): scroll column, back button,
/// head left and list right (head above when narrow), the four states. A page owns only its model.
struct MusicMacTrackPage<Head: View>: View {
    let identifier: String
    let state: MusicMacTrackPageState<Head>
    let back: () -> Void
    let play: (MusicMacTrack) -> Void
    /// The cover the colour wash under the head takes its colours from.
    var cover: URL? = nil
    /// The entries of a track's right-click menu (a page knows what its track can do).
    var menuRows: (MusicMacTrack) -> [SwiftlyMenuRowSpec] = { _ in [] }
    var run: (String, MusicMacTrack) -> Void = { _, _ in }
    /// Something at the right end of a track line (the ring of a song outside the library).
    var trailing: ((MusicMacTrack) -> AnyView)? = nil
    /// Editable playlist only: drag a row onto another (from, to) and the Delete key (remove a row).
    var move: ((Int, Int) -> Void)? = nil
    var remove: ((MusicMacTrack) -> Void)? = nil

    @State private var selected: String?
    @State private var dropTarget: String?
    @State private var dropBelow = false
    @FocusState private var listFocused: Bool
    /// Wide enough for the head column beside the list; measured once per width change, the list is built once either way.
    @State private var sideBySide = true

    var body: some View {
        ZStack(alignment: .topLeading) {
            ScrollView {
                content
                    .frame(maxWidth: MusicMacAlbumMetric.maxWidth)
                    .frame(maxWidth: .infinity)
                    .padding(.top, MusicMacMetric.top + 36)   // token-lint: allow below the back button
                    .padding(.bottom, MusicMacMetric.margin)
                    .background(alignment: .top) { MusicMacWash(cover: cover) }
            }
            .scrollBounceBehavior(.basedOnSize)
            MusicMacBackButton(back: back, identifier: "\(identifier)-back")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.reason)
        .accessibilityIdentifier(identifier)
    }

    @ViewBuilder private var content: some View {
        switch state {
        case .loading:
            MusicMacTrackPagePlaceholder()
        case .loaded(let head, let tracks):
            layout(head: head) { list(tracks) }
        case .empty(let head, let text):
            layout(head: head) {
                // The layout around already holds the page margin; the shared message brings its own.
                MusicMacStartMessage(title: text, line: nil, button: nil, action: {})
                    .padding(.horizontal, -MusicMacMetric.margin)
                    .padding(.top, 40)   // token-lint: allow empty line beside the head
            }
        case .error(let message, let retryLabel, let retry):
            VStack(alignment: .leading, spacing: 8) {   // token-lint: allow title to button
                Text(verbatim: message).font(.swiftly(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.font)
                Button(action: retry) {
                    Text(verbatim: retryLabel)
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 16).padding(.vertical, 8)   // token-lint: allow button inset
                        .background(Theme.area, in: Capsule())
                }
                .buttonStyle(.plain)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, MusicMacMetric.margin)
        }
    }

    /// Head column left, content right; below head column plus the narrowest list the cover stands above.
    private func layout<Right: View>(head: Head, @ViewBuilder right: () -> Right) -> some View {
        let right = right()
        let narrowest = MusicMacAlbumMetric.headColumn + MusicMacAlbumMetric.columnGap + MusicMacAlbumMetric.listMin + 2 * MusicMacMetric.margin
        let arrangement = sideBySide
            ? AnyLayout(HStackLayout(alignment: .top, spacing: MusicMacAlbumMetric.columnGap))
            : AnyLayout(VStackLayout(alignment: .leading, spacing: MusicMacAlbumMetric.headGap))
        return arrangement {
            head.frame(width: MusicMacAlbumMetric.headColumn)
            if sideBySide { right.frame(minWidth: MusicMacAlbumMetric.listMin) } else { right }
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .frame(maxWidth: .infinity, alignment: .leading)
        .onGeometryChange(for: Bool.self) { $0.size.width >= narrowest } action: { sideBySide = $0 }
    }

    // MARK: Tracks

    private func list(_ rows: [MusicMacTrack]) -> some View {
        let numberWidth = MusicMacAlbumMetric.numberWidth(longest: rows.map(\.number).max() ?? 0)
        return ScrollViewReader { proxy in
        LazyVStack(spacing: 0) {
            ForEach(rows) { row in
                MusicMacTrackRow(row: row, isSelected: selected == row.id, numberWidth: numberWidth, trailing: trailing?(row),
                                 select: { selected = row.id; listFocused = true },
                                 play: { play(row) })
                    .equatable()
                    .swiftlyPressMenu(shape: .small, rows: { menuRows(row) + musicMacGoToRows(albumId: row.albumId, artistId: row.artistId) }, run: { run($0, row) })
                    .musicMacMenuActions(menuRows(row) + musicMacGoToRows(albumId: row.albumId, artistId: row.artistId), run: { run($0, row) })
                    .modifier(MusicMacRowReorder(row: row, rows: rows, enabled: move != nil, target: $dropTarget,
                                                 below: $dropBelow, move: { move?($0, $1) }))
                    .id(row.id)
            }
        }
        .focusable()
        .focused($listFocused)
        // The selected row is the focus mark; with nothing selected the system ring shows where the keys go.
        .focusEffectDisabled(selected != nil)
        // Tab into the list selects the playing row (else the first), so ↑/↓ and Return act at once.
        .onChange(of: listFocused) { _, focused in
            guard focused, selected == nil else { return }
            selected = (rows.first { $0.playing } ?? rows.first)?.id
        }
        // ↑/↓ keep the selection in view (the least scroll that shows it).
        .onChange(of: selected) { _, id in
            guard let id else { return }
            proxy.scrollTo(id)
        }
        .onKeyPress(.return) {
            guard let row = rows.first(where: { $0.id == selected }) else { return .ignored }
            play(row)
            return .handled
        }
        .onKeyPress(.downArrow) { step(rows, by: 1) }
        .onKeyPress(.upArrow) { step(rows, by: -1) }
        .onKeyPress(.delete) { removeSelected(rows) }
        .onKeyPress(.deleteForward) { removeSelected(rows) }
        }
    }

    /// Delete / forward delete takes the selected row out of an editable playlist; the selection moves to its neighbour.
    private func removeSelected(_ rows: [MusicMacTrack]) -> KeyPress.Result {
        guard let remove, let at = rows.firstIndex(where: { $0.id == selected }) else { return .ignored }
        let neighbour = at + 1 < rows.count ? rows[at + 1].id : at > 0 ? rows[at - 1].id : nil
        remove(rows[at])
        selected = neighbour
        return .handled
    }

    private func step(_ rows: [MusicMacTrack], by step: Int) -> KeyPress.Result {
        guard !rows.isEmpty else { return .ignored }
        let current = rows.firstIndex { $0.id == selected }
        let next = min(max((current ?? (step > 0 ? -1 : rows.count)) + step, 0), rows.count - 1)
        selected = rows[next].id
        return .handled
    }
}

/// Drag a row onto another to reorder (a playlist you may change): the row is the drag item, the target shows a line
/// where the row will land. Without `enabled` the row is left alone.
private struct MusicMacRowReorder: ViewModifier {
    let row: MusicMacTrack
    let rows: [MusicMacTrack]
    let enabled: Bool
    @Binding var target: String?
    @Binding var below: Bool
    let move: (Int, Int) -> Void

    @ViewBuilder func body(content: Content) -> some View {
        if enabled {
            content
                .accessibilityActions {
                    if let at = rows.firstIndex(where: { $0.id == row.id }) {
                        if at > 0 { Button(String(localized: "Nach oben")) { move(row.index, rows[at - 1].index) } }
                        if at + 1 < rows.count { Button(String(localized: "Nach unten")) { move(row.index, rows[at + 1].index) } }
                    }
                }
                .draggable(row.id)
                .dropDestination(for: String.self) { ids, _ in
                    target = nil
                    guard let id = ids.first, let from = rows.firstIndex(where: { $0.id == id }),
                          let to = rows.firstIndex(where: { $0.id == row.id }), from != to else { return false }
                    move(rows[from].index, rows[to].index)
                    return true
                } isTargeted: { over in
                    if over { target = row.id } else if target == row.id { target = nil }
                }
                .overlay(alignment: .top) {
                    if target == row.id { Theme.accent.frame(height: 2).allowsHitTesting(false) }   // token-lint: allow drop line
                }
        } else {
            content
        }
    }
}

/// **The head of a track page:** cover, title, an optional line (a link when it has an action), facts, a notice, and
/// the play and shuffle buttons where the page has songs.
struct MusicMacPageHead<Cover: View>: View {
    let title: String
    var line: String?
    var lineAction: (() -> Void)?
    let facts: String
    var notice: String?
    var dismissNotice: () -> Void = {}
    /// `nil` hides the buttons (an empty list).
    var buttons: (play: String, shuffle: String)?
    var play: () -> Void = {}
    var shuffle: () -> Void = {}
    /// The head's "more" menu (empty = none) and what its rows do.
    var menu: [SwiftlyMenuRowSpec] = []
    var runMenu: (String) -> Void = { _ in }
    @ViewBuilder let cover: () -> Cover

    var body: some View {
        VStack(alignment: .leading, spacing: MusicMacAlbumMetric.headGap) {
            cover()
                .frame(width: MusicMacAlbumMetric.cover, height: MusicMacAlbumMetric.cover)
                .clipShape(RoundedRectangle(cornerRadius: MusicMacAlbumMetric.coverCorner, style: .continuous))
                .overlay {
                    RoundedRectangle(cornerRadius: MusicMacAlbumMetric.coverCorner, style: .continuous)
                        .strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5)   // token-lint: allow cover edge, as on the phone
                }
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: MusicMacAlbumMetric.textGap) {
                Text(verbatim: title)
                    .font(.swiftly(SwiftlyTokens.TypeScale.headingSection))
                    .foregroundStyle(Theme.font)
                    .lineLimit(3)
                    .help(title)
                    .accessibilityAddTraits(.isHeader)
                if let line {
                    let text = Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                        .foregroundStyle(lineAction == nil ? Theme.fontQuiet : Theme.accent).lineLimit(2)
                        .help(line)
                    if let lineAction {
                        Button(action: lineAction) { text }.buttonStyle(.plain).pointerStyle(.link)
                    } else { text }
                }
                Text(verbatim: facts)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .foregroundStyle(Theme.fontQuiet)
                    .lineLimit(2)
                    .help(facts)
            }
            if let notice {
                Button(action: dismissNotice) {
                    Text(verbatim: notice).font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontQuiet)
                        .multilineTextAlignment(.leading)
                }
                .buttonStyle(.plain)
            }
            if let buttons {
                MusicMacHeadButtons(labels: buttons, play: play, shuffle: shuffle) { headMenu }
            } else if !menu.isEmpty {
                HStack { headMenu; Spacer(minLength: 0) }.pointerStyle(.link)
            }
        }
    }
}

/// **The Abspielen / Zufall row of a page head** (album, playlist, artist): the same two buttons, Zufall with the shuffle
/// icon, then the page's round extras (more menu, artist heart) on the same line.
struct MusicMacHeadButtons<Extra: View>: View {
    let labels: (play: String, shuffle: String)
    let play: () -> Void
    let shuffle: () -> Void
    @ViewBuilder let extra: () -> Extra

    var body: some View {
        HStack(spacing: 12) {   // token-lint: allow button gap, as on the phone
            Button(action: play) { Text(verbatim: labels.play) }
                .buttonStyle(SwiftlyButtonStyle(.play, size: .regular, look: .macMusic, capsWide: false))
                .accessibilityIdentifier(labels.play)
                .frame(maxWidth: .infinity)
            Button(action: shuffle) {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Image(icon: "shuffle", size: 17)
                    Text(verbatim: labels.shuffle).lineLimit(1).minimumScaleFactor(0.8)
                }
            }
            .buttonStyle(SwiftlyButtonStyle(.secondary, size: .large, look: .macMusic))
            .frame(maxWidth: .infinity)
            extra()
        }
        .pointerStyle(.link)
    }
}

extension MusicMacPageHead {
    /// The round "more" button: a click opens the rows.
    @ViewBuilder fileprivate var headMenu: some View {
        if !menu.isEmpty {
            Menu {
                ForEach(menu, id: \.id) { row in
                    switch row {
                    case let .action(id, label, symbol, destructive):
                        SwiftlyMenuEntry(Text(verbatim: label), symbol: symbol, destructive: destructive) { runMenu(id) }
                    case .divider: Divider()
                    default: EmptyView()
                    }
                }
            } label: {
                Image(icon: "ellipsis", size: 17)
                    .foregroundStyle(Theme.font)
                    .frame(width: 44, height: 44)   // token-lint: allow round button
                    .background(Theme.area, in: Circle())
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
            .accessibilityLabel(Text("Mehr"))
            .accessibilityIdentifier("music-head-menu")
        }
    }
}

/// One track line: number or the playing marker, title with further artists, heart, duration. Hover tints the row, a
/// click selects, a double click plays.
private struct MusicMacTrackRow: View, @MainActor Equatable {
    /// Rows compare by their data and selection, so an arrow key rebuilds two rows, not all. A row with a trailing view
    /// (the ring of a song outside the library) is never equal: its view carries state this cannot see.
    static func == (a: MusicMacTrackRow, b: MusicMacTrackRow) -> Bool {
        a.trailing == nil && b.trailing == nil && a.row == b.row && a.isSelected == b.isSelected && a.numberWidth == b.numberWidth
    }

    let row: MusicMacTrack
    let isSelected: Bool
    let numberWidth: CGFloat
    var trailing: AnyView?
    let select: () -> Void
    let play: () -> Void
    @State private var hovered = false

    var body: some View {
        HStack(spacing: MusicMacAlbumMetric.rowGap) {
            Group {
                if row.playing {
                    Image(icon: "waveform", size: 16).foregroundStyle(Theme.accent)
                } else {
                    Text(verbatim: String(row.number))
                        .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                        .monospacedDigit()
                        .lineLimit(1)
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
            }
            .frame(width: numberWidth)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: row.title)
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                    .foregroundStyle(row.playing ? Theme.accent : Theme.font)
                    .lineLimit(1)
                    .help(row.title)
                if let extra = row.extra {
                    Text(verbatim: extra).font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                        .foregroundStyle(Theme.fontQuiet).lineLimit(1)
                        .help(extra)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if row.favourite {
                Image(icon: "heart.fill", size: 13).foregroundStyle(Theme.accent)
            }
            if let duration = row.duration {
                Text(verbatim: duration)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .monospacedDigit()
                    .foregroundStyle(Theme.fontQuiet)
                    .fixedSize(horizontal: true, vertical: false)
            }
            if let trailing { trailing }
        }
        .padding(.horizontal, MusicMacAlbumMetric.rowInset)
        .frame(minHeight: MusicMacAlbumMetric.rowHeight)
        .background(isSelected ? Theme.selected : hovered ? Theme.hoverArea : .clear,
                    in: RoundedRectangle(cornerRadius: MusicMacAlbumMetric.rowCorner, style: .continuous))
        .contrastOutline(RoundedRectangle(cornerRadius: MusicMacAlbumMetric.rowCorner, style: .continuous), shown: isSelected || hovered)
        .contentShape(Rectangle())
        .onHover { hovered = $0 }   // instant, no animation: hover happens all day
        .onTapGesture(count: 2, perform: play)
        .onTapGesture(perform: select)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [row.title, row.extra, row.favourite ? String(localized: "Favorit") : nil, row.duration].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(isSelected || row.playing ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, play)
    }
}

/// Loading: the head's and the list's shape in quiet grey, so nothing jumps when the album arrives.
private struct MusicMacTrackPagePlaceholder: View {
    var body: some View {
        HStack(alignment: .top, spacing: MusicMacAlbumMetric.columnGap) {
            VStack(alignment: .leading, spacing: MusicMacAlbumMetric.headGap) {
                RoundedRectangle(cornerRadius: MusicMacAlbumMetric.coverCorner, style: .continuous).fill(Theme.area)
                    .frame(width: MusicMacAlbumMetric.cover, height: MusicMacAlbumMetric.cover)
                RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous).fill(Theme.area)
                    .frame(width: 200, height: 24)   // token-lint: allow placeholder title
            }
            .frame(width: MusicMacAlbumMetric.headColumn, alignment: .leading)
            VStack(spacing: MusicMacAlbumMetric.rowGap) {
                ForEach(0 ..< 8, id: \.self) { _ in
                    RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous).fill(Theme.area)
                        .frame(height: MusicMacAlbumMetric.rowHeight)
                }
            }
            .frame(minWidth: MusicMacAlbumMetric.listMin)
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .accessibilityHidden(true)
    }
}

/// The back chevron of a pushed Mac page (⌘[), at the page title's height.
struct MusicMacBackButton: View {
    let back: () -> Void
    let identifier: String

    var body: some View {
        Button(action: back) {
            HStack(spacing: 6) {   // token-lint: allow glyph to word
                Image(icon: "chevron.left", size: 14)
                Text("Zurück").font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
            }
            .foregroundStyle(Theme.fontQuiet)
            .padding(.vertical, 6)   // token-lint: allow hit area
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
        .padding(.leading, MusicMacMetric.margin)
        .padding(.top, MusicMacMetric.top - 8)   // token-lint: allow aligns with the page title
        .accessibilityIdentifier(identifier)
    }
}
