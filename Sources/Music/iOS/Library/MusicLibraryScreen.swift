import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Bibliothek on `LibraryModel`** (draft 8: `bibliothek.png`, `bibliothek-alben.png`, `bibliothek-kuenstler.png`).
///
/// Title and account circle like Start, four capsules (the same one again clears it), the pinned Lieblingssongs and
/// Geladen rows (the core shows them only without a capsule or under Playlists), the sort label, then the list: rows
/// with square covers and round artist photos, or a two-column grid under Alben. Paging is the core's `loadMore`,
/// asked for when the last rows come into view. `LibraryScreen` decides loading / list / empty / offline / failed.
///
/// Feel (ui-gefuehl): rows press with `PressRow`, switching a capsule changes the list at once (no stagger on a
/// frequent action), the sort menu is the system's, pull to refresh is the system's.
struct MusicLibraryScreen: View {
    let model: LibraryModel
    let bottomClearance: CGFloat
    @Environment(\.musicPush) private var push
    @Environment(\.musicSelect) private var select
    @Environment(\.sectionActive) private var sectionActive
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }
    /// The album grid runs full width (wide margin); the capsules and the sort bar follow it, the lists keep the read column.
    private func margin(_ view: LibraryView) -> CGFloat { view.selected == .albums ? Theme.margin(wide: wide) : Theme.edgeSpacing }
    private let dropped = AppCore.shared.session.dropped
    private let edit = AppCore.shared.session.playlistEditModel()
    private let audiobooks = AppCore.shared.session.audiobooksModel()

    var body: some View {
        #if DEBUG
        let view = WorstCase.library(model.view)
        #else
        let view = model.view
        #endif
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ChipRow(items: view.capsules.map { ($0.capsule, $0.label, $0.selected) }, tap: { model.toggle($0) }, margin: margin(view))
                    .padding(.bottom, SwiftlyTokens.Spacing.sm)
                if dropped.connected, dropped.part.running + dropped.part.waiting + dropped.part.failed > 0 {
                    Button { push(.fetching) } label: { FetchingPinnedRow(part: dropped.part) }
                        .buttonStyle(Theme.PressRow())
                }
                ForEach(view.pinned, id: \.kind) { pinned in
                    Button { push(pinned.kind == .favourites ? .favourites : .downloaded) } label: { PinnedRowView(pinned: pinned) }
                        .buttonStyle(Theme.PressRow())
                }
                if audiobooks.hasBooks, view.selected == nil || view.selected == .playlists {
                    Button { push(.audiobooks) } label: { AudiobooksPinnedRow() }
                        .buttonStyle(Theme.PressRow())
                }
                if view.selected == .playlists {
                    Button { newPlaylist() } label: { NewPlaylistRow() }
                        .buttonStyle(Theme.PressRow())
                }
                let choices = view.sortChoices
                if !choices.isEmpty || view.count != nil { SortBar(view: view, hasSort: !choices.isEmpty, margin: margin(view)) {
                    select(SelectionRequest(title: "Sortieren",
                                            entries: choices.enumerated().map { .init(id: $0.offset, label: $0.element.label, selected: $0.element.selected) },
                                            select: { model.setSort(choices[$0].sort) }))
                } }
                switch view.screen {
                case .loading:
                    // Albums wait as the grid they become (2 columns on the phone), never as rows that turn into tiles.
                    if view.selected == .albums {
                        WidthColumns(wide: wide, margin: margin(view), gap: LibraryMetric.gridGap, minTile: SwiftlyTokens.Size.gridTileAlbumMin,
                                     compact: 2, regular: StartMetric.libraryColumns(wide: true),
                                     capped: true) { count in
                            LibraryGridPlaceholder(columns: count, margin: margin(view))
                        }
                    } else {
                        RowsPlaceholder(round: view.selected == .artists)
                    }
                case .loaded(let rows, let end, _):
                    list(rows: rows, end: end, grid: view.selected == .albums)
                case .empty(let title):
                    PageMessage(title: title)
                case .offline(let title, let retry), .failed(let title, let retry):
                    PageMessage(title: title, button: retry, action: model.retry)
                }
            }
            // Regular width (iPad): lists stand centred at the read width; the album grid uses the full width.
            .musicReadColumn(wide: wide && view.selected != .albums)
            .musicGridColumn(wide: wide && view.selected == .albums)
            .padding(.top, PageHeader.contentGap)
            .padding(.bottom, bottomClearance)
        }
        .pinnedHeader("Bibliothek", glow: Self.glowPicture(view.screen))
        .refreshable { model.refresh() }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.reason.ignoresSafeArea())
        // Only while this place is shown: the loops pick up from the core's version when the place comes back.
        .task(id: sectionActive) { if sectionActive { await model.observe() } }
        .task(id: sectionActive) {
            guard sectionActive else { return }
            audiobooks.probe()
            await audiobooks.observe()
        }
        .task {
            model.load()
            // "Zuletzt" (added and played, mixed) replaces "Zuletzt gehört" as the first look.
            if model.view.sort == .recentlyPlayed { model.setSort(.recent) }
            #if DEBUG
            if let name = UserDefaults.standard.string(forKey: "MusicProofCapsule") {
                try? await Task.sleep(for: .seconds(8))
                let want: LibraryCapsule = ["albums": .albums, "artists": .artists, "songs": .songs][name] ?? .playlists
                if model.view.selected != want { model.toggle(want) }
            }
            #endif
        }
    }

    /// The top glow takes its colour from the first row's cover.
    private static func glowPicture(_ screen: LibraryScreen) -> URL? {
        guard case .loaded(let rows, _, _) = screen else { return nil }
        return rows.lazy.compactMap { $0.images?.glowPicture }.first
    }

    @ViewBuilder
    private func list(rows: [EntityRow], end: ListEnd, grid: Bool) -> some View {
        if grid {
            WidthColumns(wide: wide, margin: Theme.margin(wide: wide), gap: LibraryMetric.gridGap, minTile: SwiftlyTokens.Size.gridTileAlbumMin,
                         compact: 2, regular: StartMetric.libraryColumns(wide: true),
                         capped: true) { count in
                let columns = Array(repeating: GridItem(.flexible(), spacing: LibraryMetric.gridGap, alignment: .top), count: count)
                LazyVGrid(columns: columns, alignment: .leading, spacing: 20) {   // token-lint: allow draft 8 grid row gap
                    ForEach(rows, id: \.key) { row in
                        EntityButton(row: row, open: open, tile: true) { GridTile(row: row) }
                            .onAppear { paging(row, in: rows, end: end) }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, 4)   // token-lint: allow draft 8 grid top
            }
        } else {
            ForEach(rows, id: \.key) { row in
                Group {
                    if row.kind == .song {
                        EntitySongRow(row: row, play: { open(row) }, actions: SongActions(
                            next: { model.songPlayNext(id: row.id) },
                            queue: { model.songAddToQueue(id: row.id) },
                            mix: { model.songMix(id: row.id) },
                            playlist: { edit.openAdd(.songs(ids: [row.id])) },
                            heart: (row.favourite, { model.toggleFavourite(id: row.id) }),
                            album: row.albumId.map { id in { push(.album(id: id)) } },
                            artist: row.artistId.map { id in { push(.artist(id: id)) } }
                        ))
                    } else {
                        EntityButton(row: row, open: open) { EntityListRow(row: row, heart: { open(row) }) }
                            .swiftlyPressMenu(shape: .small, rows: { row.kind == .playlist ? Self.playlistRows : [] }, run: { playlistRun($0, row) })
                    }
                }
                .onAppear { paging(row, in: rows, end: end) }
            }
        }
        MusicListEnd(end: end, retry: model.retryMore, look: MusicPartsA.statusLook)
    }

    /// The core pages 100 at a time: ask for the next page when one of the last ten rows appears.
    private func paging(_ row: EntityRow, in rows: [EntityRow], end: ListEnd) {
        guard end.wantsMore, rows.suffix(10).contains(where: { $0.key == row.key }) else { return }   // only the last ten keys: no O(n) search per tile
        model.loadMore()
    }

    /// "Neue Playlist": the name first, then the core makes it (the list refreshes by itself).
    private func newPlaylist() {
        edit.ask(title: String(localized: "Neue Playlist"), button: String(localized: "Sichern")) { edit.create(name: $0) }
    }

    private static var playlistRows: [SwiftlyMenuRowSpec] {
        [.action(id: "rename", label: String(localized: "Umbenennen"), symbol: "pencil"),
         .action(id: "delete", label: String(localized: "Playlist löschen"), symbol: "trash", destructive: true)]
    }

    private func playlistRun(_ id: String, _ row: EntityRow) {
        if id == "rename" {
            edit.ask(title: String(localized: "Umbenennen"), button: String(localized: "Sichern"), initial: row.title) {
                edit.rename(row.id, name: $0)
            }
        } else if id == "delete" {
            edit.askDelete(row.id, name: row.title)
        }
    }

    private func open(_ row: EntityRow) {
        if row.kind == .song {
            model.playSong(id: row.id)
            AppCore.shared.session.recentChanged()
        } else {
            row.open(push: push)
        }
    }
}

/// Loading under Alben at regular width: the grid's shape (same columns, gaps and margin), quiet squares.
private struct LibraryGridPlaceholder: View {
    let columns: Int
    let margin: CGFloat
    /// Rows of squares shown while the albums load.
    private static let rows = 3   // token-lint: allow rows of the grid skeleton

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: LibraryMetric.gridGap, alignment: .top), count: columns),
                  alignment: .leading, spacing: 20) {   // token-lint: allow draft 8 grid row gap
            ForEach(0 ..< columns * Self.rows, id: \.self) { _ in
                SwiftlySkeleton(corner: Theme.cornerTile, fill: Theme.area)
                    .aspectRatio(1, contentMode: .fit)
            }
        }
        .padding(.horizontal, margin)
        .padding(.top, 4)   // token-lint: allow draft 8 grid top
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "…"))
    }
}

/// An album in the two-column grid (draft 8 `CoverTile_Grid`: 170 pt, 13 gap, 20 edge on 393).
private struct GridTile: View {
    let row: EntityRow
    @State private var width: CGFloat = 170   // token-lint: allow draft 8 grid tile

    var body: some View {
        EntityTile(row: row, side: width)
            .frame(maxWidth: .infinity, alignment: .leading)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }
}

/// "Neue Playlist" at the top of the Playlists list: a quiet square with a plus, as the pinned rows.
private struct NewPlaylistRow: View {
    var body: some View {
        PinnedLine(title: String(localized: "Neue Playlist"), line: nil) {
            ZStack {
                Theme.area
                Image(icon: "plus", size: 24)
                    .font(Theme.glyphTile)
                    .foregroundStyle(Theme.accent)
            }
        }
    }
}

/// Lieblingssongs and Geladen: a tinted square with one glyph, title, line (draft 8 `PinnedRow`).
private struct PinnedRowView: View {
    let pinned: PinnedView

    var body: some View {
        PinnedLine(title: pinned.title, line: pinned.line) {
            ZStack {
                if pinned.kind == .favourites {
                    LinearGradient(colors: [Theme.accent, Theme.accentQuiet], startPoint: .top, endPoint: .bottom)
                } else {
                    Theme.area
                }
                Image(icon: pinned.kind == .favourites ? "heart.fill" : "arrow.down.circle", size: 24)
                    .font(Theme.glyphTile)
                    .foregroundStyle(Theme.font)
            }
        }
    }
}

/// The Hörbücher row of Bibliothek: only there when the server has books (the core's library list says so).
private struct AudiobooksPinnedRow: View {
    var body: some View {
        PinnedLine(title: String(localized: "Hörbücher"), line: nil) {
            ZStack {
                Theme.area
                Image(icon: "text.book.closed", size: 24)
                    .font(Theme.glyphTile)
                    .foregroundStyle(Theme.font)
            }
        }
    }
}

/// A pinned row of Bibliothek: a square the caller fills, title, quiet line (Lieblingssongs, Geladen, Wird geholt); the
/// shared media row.
struct PinnedLine<Art: View>: View {
    let title: String
    let line: String?
    @ViewBuilder let art: Art

    var body: some View {
        SwiftlyRow(media: .playlist, cover: art, title: Text(verbatim: title), under: line.map { Text(verbatim: $0) },
                   look: MusicPartsA.rowLook)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: [title, line].compactMap { $0 }.joined(separator: ", ")))
    }
}

/// The sort label in the "Alle ›" style with the up-down caret; the choices are the Player's own selection sheet.
private struct SortBar: View {
    let view: LibraryView
    var hasSort = true
    var margin = Theme.edgeSpacing
    let ask: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            if hasSort { Button(action: ask) {
                HStack(spacing: 5) {   // token-lint: allow draft 8 sort label gap
                    Text(verbatim: view.sortLabel).growing(Theme.labelControlStep)
                    Image(icon: "chevron.up.chevron.down", size: 13)
                }
                .foregroundStyle(Theme.fontVeryQuiet)
                .frame(minHeight: SwiftlyTokens.Size.chipHeight)
                .contentShape(Rectangle())
            }
            .buttonStyle(SwiftlyWashPressStyle(.dim))
            .accessibilityLabel(Text(verbatim: String(localized: "Sortieren") + ": " + view.sortLabel)) }
            Spacer(minLength: 0)
            // 14 medium, tertiary, tabular digits; absent while loading and on error (core: nil). Under the chips, so
            // they keep the full width.
            if let count = view.count {
                Text(verbatim: count.formatted())
                    .growing(Theme.labelControlStep)
                    .monospacedDigit()
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .lineLimit(1)
                    .frame(minHeight: SwiftlyTokens.Size.chipHeight)
                    .accessibilityIdentifier("library-count")
            }
        }
        .padding(.horizontal, margin)
    }
}
