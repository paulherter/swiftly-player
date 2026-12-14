import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of the Mac Bibliothek: list rows and the root rows.
enum MusicMacLibraryMetric {
    static let rowCover: CGFloat = 44      // token-lint: allow desktop list row cover
    static let rowHeight: CGFloat = 60     // token-lint: allow desktop list row height
    static let rootCover: CGFloat = 56     // token-lint: allow root row cover, as the phone's library row
    /// The glyph in the root row's square: the phone's library row (24 pt icon at the `glyph.tile` text size).
    static let rootGlyph: CGFloat = 24     // token-lint: allow root row glyph, as the phone's library row
    static let hoverInset: CGFloat = 8     // token-lint: allow hover tint inset
    static let columnWidth: CGFloat = 180  // token-lint: allow grid tile, same as the Start rail tile
}

/// **Bibliothek on `LibraryModel`, for the Mac.** The root shows the four lists, the pinned rows and what was played
/// last; a list is pushed in the same column with a back button (the core's capsule: the same one again clears it).
/// Alben and Playlists are tile grids, Künstler and Songs are lists with a hover tint; a double click plays a song and
/// the context menu is the package's. Album and artist tiles call `onOpenAlbum` / `onOpenArtist` (their pages are built
/// elsewhere); paging is the core's `loadMore`.
struct MusicMacLibrary: View {
    let model: LibraryModel
    /// False while another place is shown: the hidden page stays built but stops observing the core.
    var isActive = true
    var onOpenAlbum: (String) -> Void = { _ in }
    var onOpenArtist: (String) -> Void = { _ in }
    var onOpenPlaylist: (String) -> Void = { _ in }
    var onOpenPinned: (PinnedKind) -> Void = { _ in }
    var onOpenFetching: () -> Void = {}
    var onOpenAudiobooks: () -> Void = {}
    private let audiobooks = AppCore.shared.session.audiobooksModel()

    /// The top glow takes its colour from the first row's cover, as on the phone.
    private static func glowPicture(_ screen: LibraryScreen) -> URL? {
        guard case .loaded(let rows, _, _) = screen else { return nil }
        return rows.lazy.compactMap { $0.images?.glowPicture }.first
    }

    var body: some View {
        let view = WorstCase.library(model.view)
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                header(view)
                if let selected = view.selected {
                    sortBar(view)
                    list(view, selected)
                } else {
                    root(view)
                }
            }
            .padding(.bottom, MusicMacMetric.margin)
        }
        .scrollBounceBehavior(.basedOnSize)
        .lookGlow(image: Self.glowPicture(view.screen))   // lint-frame: allow Mac has no tab frame yet; same glow source as the phone
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .accessibilityIdentifier("music-library")
        .task(id: isActive) { if isActive { await model.observe() } }
        .task(id: isActive) { if isActive { audiobooks.probe(); await audiobooks.observe() } }
        .task { model.load() }
    }

    // MARK: Header

    @ViewBuilder private func header(_ view: LibraryView) -> some View {
        VStack(alignment: .leading, spacing: 8) {   // token-lint: allow back button to title
            if let selected = view.selected {
                Button { model.toggle(selected) } label: {
                    HStack(spacing: 4) {   // token-lint: allow chevron to label
                        Image(icon: "chevron.left", size: 13)   // token-lint: allow back chevron
                        Text("Bibliothek").font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                    }
                    .foregroundStyle(Theme.fontQuiet)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("library-back")
            }
            HStack(alignment: .firstTextBaseline) {
                Text(verbatim: title(view))
                    .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                    .foregroundStyle(Theme.font)
                    .lineLimit(2)
                    .accessibilityAddTraits(.isHeader)
                if let count = view.count, view.selected != nil {
                    Text(verbatim: "\(count)")
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .monospacedDigit()
                        .lineLimit(1)
                        .fixedSize()
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .padding(.top, MusicMacMetric.top)
        .padding(.bottom, 20)   // token-lint: allow title to content
    }

    private func title(_ view: LibraryView) -> String {
        guard let selected = view.selected else { return String(localized: "Bibliothek") }
        return view.capsules.first { $0.capsule == selected }?.label ?? String(localized: "Bibliothek")
    }

    // MARK: Root

    @ViewBuilder private func root(_ view: LibraryView) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(view.capsules, id: \.capsule) { chip in
                MusicMacRootRow(title: chip.label, line: nil, glyph: Self.glyph(chip.capsule)) { model.toggle(chip.capsule) }
            }
            if MusicMacFetchingLine.active {
                MusicMacRootRow(title: String(localized: "Wird geholt"), line: MusicMacFetchingLine.text(AppCore.shared.session.dropped.part),
                                glyph: "arrow.down.circle", action: onOpenFetching)
            }
            ForEach(view.pinned, id: \.kind) { pinned in
                MusicMacRootRow(title: pinned.title, line: pinned.line,
                                glyph: pinned.kind == .favourites ? "heart.fill" : "arrow.down.circle") { onOpenPinned(pinned.kind) }
            }
            if audiobooks.hasBooks {
                MusicMacRootRow(title: String(localized: "Hörbücher"), line: nil, glyph: "text.book.closed", action: onOpenAudiobooks)
            }
        }
        .padding(.horizontal, MusicMacMetric.margin - MusicMacLibraryMetric.hoverInset)
        .padding(.bottom, MusicMacMetric.railGap)
        recent(view)
    }

    private static func glyph(_ capsule: LibraryCapsule) -> String {
        switch capsule {
        case .playlists: "music.note.list"
        case .albums: "square.stack"
        case .artists: "music.mic"
        case .songs: "music.note"
        }
    }

    /// What the core shows first without a capsule (the last played and added), as tiles; songs are not tiles.
    @ViewBuilder private func recent(_ view: LibraryView) -> some View {
        if case .loaded(let rows, _, _) = view.screen {
            let tiles = rows.filter { $0.kind != .song }
            if !tiles.isEmpty {
                MusicMacPaged { pager in
                    VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to tiles, as on Start
                        MusicMacRailHeader(title: String(localized: "Zuletzt"), pager: pager)
                            .padding(.horizontal, MusicMacMetric.margin)
                        ScrollView(.horizontal, showsIndicators: false) {
                            LazyHStack(alignment: .top, spacing: MusicMacMetric.tileGap) {
                                ForEach(tiles, id: \.key) { row in tile(row, width: MusicMacMetric.railTile) }
                            }
                            .padding(.horizontal, MusicMacMetric.margin)
                        }
                        .musicMacPaging(pager)
                    }
                }
            }
        } else if case .loading = view.screen {
            EmptyView()
        }
    }

    // MARK: Lists

    @ViewBuilder private func sortBar(_ view: LibraryView) -> some View {
        let choices = view.sortChoices
        if !choices.isEmpty {
            HStack {
                Menu {
                    ForEach(choices, id: \.sort) { choice in
                        Button { model.setSort(choice.sort) } label: {
                            if choice.selected { Label(choice.label, systemImage: "checkmark") } else { Text(verbatim: choice.label) }
                        }
                    }
                } label: {
                    HStack(spacing: 5) {   // token-lint: allow sort label gap
                        Text(verbatim: view.sortLabel).font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        Image(icon: "chevron.up.chevron.down", size: 11)   // token-lint: allow sort caret
                    }
                    .foregroundStyle(Theme.fontQuiet)
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .fixedSize()
                .accessibilityIdentifier("library-sort")
                Spacer(minLength: 0)
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .padding(.bottom, 16)   // token-lint: allow sort bar to list
        }
    }

    @ViewBuilder private func list(_ view: LibraryView, _ selected: LibraryCapsule) -> some View {
        switch view.screen {
        case .loading:
            MusicMacLibraryPlaceholder(grid: selected == .albums || selected == .playlists)
        case .loaded(let rows, let end, _):
            if selected == .albums || selected == .playlists {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: MusicMacLibraryMetric.columnWidth), spacing: MusicMacMetric.tileGap, alignment: .top)],
                          alignment: .leading, spacing: MusicMacMetric.tileGap) {
                    ForEach(rows, id: \.key) { row in
                        tile(row, width: MusicMacLibraryMetric.columnWidth)
                            .onAppear { paging(row, rows, end) }
                    }
                }
                .padding(.horizontal, MusicMacMetric.margin)
            } else {
                LazyVStack(spacing: 0) {
                    ForEach(rows, id: \.key) { row in
                        MusicMacEntityRow(row: row, play: { model.playSong(id: row.id) },
                                          open: { open(row) }, model: model,
                                          onOpenAlbum: onOpenAlbum, onOpenArtist: onOpenArtist)
                            .onAppear { paging(row, rows, end) }
                    }
                }
                .padding(.horizontal, MusicMacMetric.margin - MusicMacLibraryMetric.hoverInset)
            }
            MusicListEnd(end: end, retry: model.retryMore)
        case .empty(let title):
            MusicMacStartMessage(title: title, line: nil, button: nil, action: {})
        case .offline(let title, let retry), .failed(let title, let retry):
            MusicMacStartMessage(title: title, line: nil, button: retry, action: model.retry)
        }
    }

    private func paging(_ row: EntityRow, _ rows: [EntityRow], _ end: ListEnd) {
        // The last ten rows trigger the next page; compared by key, no index search per appearing row.
        guard end.wantsMore, rows.suffix(10).contains(where: { $0.key == row.key }) else { return }
        model.loadMore()
    }

    private func tile(_ row: EntityRow, width: CGFloat) -> some View {
        SwiftlyTile(mode: .square, size: .mac, title: row.title, subtitle: row.line, width: width,
                    look: SwiftlyTileLook(title: Theme.font, titleQuiet: Theme.fontQuiet, subtitle: Theme.fontVeryQuiet,
                                          accent: Theme.accent, surface: Theme.area),
                    accessibilityLabel: [row.title, row.line].compactMap { $0 }.joined(separator: ", "),
                    action: { open(row) }) {
            MusicMacCover(urls: row.images, side: width)
        }
        .pointerStyle(.link)
        .musicMacAlbumMenu(row.kind == .album ? row.id : nil, favourite: row.favourite)
        .musicMacPlaylistMenu(row.kind == .playlist ? row.id : nil, name: row.title)
    }

    private func open(_ row: EntityRow) {
        switch row.kind {
        case .album: onOpenAlbum(row.id)
        case .artist: onOpenArtist(row.id)
        case .playlist: onOpenPlaylist(row.id)
        case .song: model.playSong(id: row.id)
        }
    }
}

/// A root row: glyph square, title, optional quiet line, chevron; hover tint like the Player Mac's rows.
struct MusicMacRootRow: View {
    let title: String
    let line: String?
    let glyph: String
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 14) {   // token-lint: allow cover to title
                Theme.area
                    .overlay { Image(icon: glyph, size: MusicMacLibraryMetric.rootGlyph).font(.system(size: MusicMacLibraryMetric.rootGlyph)).foregroundStyle(Theme.font) }
                    .frame(width: MusicMacLibraryMetric.rootCover, height: MusicMacLibraryMetric.rootCover)
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                    Text(verbatim: title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                    if let line { Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).lineLimit(1) }
                }
                Spacer(minLength: 0)
                Image(icon: "chevron.right", size: 13).foregroundStyle(Theme.fontVeryQuiet)   // token-lint: allow row chevron
            }
            .padding(.horizontal, MusicMacLibraryMetric.hoverInset)
            .frame(height: MusicMacLibraryMetric.rootCover + 16)   // token-lint: allow row padding
            .background(hovering ? Theme.area : .clear, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .pointerStyle(.link)
        .onHover { hovering = $0 }
        .accessibilityLabel(Text(verbatim: [title, line].compactMap { $0 }.joined(separator: ", ")))
    }
}

/// A list row of Künstler (round photo, click opens) or Songs (double click plays, context menu).
private struct MusicMacEntityRow: View {
    let row: EntityRow
    let play: () -> Void
    let open: () -> Void
    let model: LibraryModel
    var onOpenAlbum: (String) -> Void = { _ in }
    var onOpenArtist: (String) -> Void = { _ in }
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 12) {   // token-lint: allow cover to title
            MusicMacCover(urls: row.images, side: MusicMacLibraryMetric.rowCover)
                .clipShape(RoundedRectangle(cornerRadius: row.kind == .artist ? MusicMacLibraryMetric.rowCover / 2 : SwiftlyTokens.Radius.small, style: .continuous))
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                Text(verbatim: row.title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                    .help(row.title)
                if let line = row.line {
                    Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                        .help(line)
                }
            }
            Spacer(minLength: 0)
            if row.favourite { Image(icon: "heart.fill", size: 14).foregroundStyle(Theme.accent) }   // token-lint: allow favourite mark
        }
        .padding(.horizontal, MusicMacLibraryMetric.hoverInset)
        .frame(height: MusicMacLibraryMetric.rowHeight)
        .background(hovering ? Theme.area : .clear, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        // Songs: a double click plays; artists: one click opens (a list of artists is a list of doors).
        .musicMacRowPress()
        .onTapGesture(count: row.kind == .song ? 2 : 1) { if row.kind == .song { play() } else { open() } }
        .swiftlyPressMenu(shape: .small, rows: { row.kind == .song ? songRows + musicMacGoToRows(albumId: row.albumId, artistId: row.artistId) : [] }, run: run)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [row.title, row.line, row.favourite ? String(localized: "Favorit") : nil].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { if row.kind == .song { play() } else { open() } }
        .musicMacMenuActions(row.kind == .song ? songRows + musicMacGoToRows(albumId: row.albumId, artistId: row.artistId) : [], run: run)
        .focusable()
        .onKeyPress(.return) { if row.kind == .song { play() } else { open() }; return .handled }
    }

    private var songRows: [SwiftlyMenuRowSpec] {
        [.action(id: "play", label: String(localized: "Abspielen"), symbol: "play"),
         .action(id: "heart", label: String(localized: "Favorit"), symbol: row.favourite ? "heart.fill" : "heart"),
         .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
         .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
         .action(id: "mix", label: String(localized: "Mix zu diesem Song"), symbol: "sparkles"),
         .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus")]
    }

    private func run(_ id: String) {
        switch id {
        case "play": play()
        case "heart": model.toggleFavourite(id: row.id)
        case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id]))
        case "next": model.songPlayNext(id: row.id)
        case "queue": model.songAddToQueue(id: row.id)
        case "mix": model.songMix(id: row.id)
        case "album": if let id = row.albumId { onOpenAlbum(id) }
        case "artist": if let id = row.artistId { onOpenArtist(id) }
        default: break
        }
    }
}

/// Loading: quiet squares or rows in the list's shape.
private struct MusicMacLibraryPlaceholder: View {
    let grid: Bool

    var body: some View {
        Group {
            if grid {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: MusicMacLibraryMetric.columnWidth), spacing: MusicMacMetric.tileGap)],
                          alignment: .leading, spacing: MusicMacMetric.tileGap) {
                    ForEach(0 ..< 12, id: \.self) { _ in   // token-lint: allow skeleton count
                        Rectangle().fill(Theme.area).aspectRatio(1, contentMode: .fit)
                    }
                }
            } else {
                VStack(spacing: 0) {
                    ForEach(0 ..< 8, id: \.self) { _ in   // token-lint: allow skeleton count
                        HStack(spacing: 12) {   // token-lint: allow cover to title
                            Rectangle().fill(Theme.area).frame(width: MusicMacLibraryMetric.rowCover, height: MusicMacLibraryMetric.rowCover)
                            RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small).fill(Theme.area).frame(width: 180, height: 14)   // token-lint: allow placeholder title
                            Spacer(minLength: 0)
                        }
                        .frame(height: MusicMacLibraryMetric.rowHeight)
                    }
                }
            }
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .accessibilityHidden(true)
    }
}

/// A row that opens by a tap gesture rather than a button: the same press fill `Theme.PressRow` gives a button row
/// (instant down, released with the press curve). Hover stays instant and is drawn by the row itself.
private struct MusicMacRowPress: ViewModifier {
    @State private var pressed = false

    func body(content: Content) -> some View {
        content
            .background(Theme.hoverArea.opacity(pressed ? 1 : 0),
                        in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
            .contrastOutline(RoundedRectangle(cornerRadius: Theme.corner, style: .continuous), shown: pressed)
            .animation(Theme.pressCurve(pressed), value: pressed)
            .simultaneousGesture(DragGesture(minimumDistance: 0)
                .onChanged { _ in if !pressed { pressed = true } }
                .onEnded { _ in pressed = false })
    }
}

extension View {
    func musicMacRowPress() -> some View { modifier(MusicMacRowPress()) }
}
