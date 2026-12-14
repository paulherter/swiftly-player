import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// **Suche on `SearchModel`, built like the Player's iPhone search** (`SearchView`, narrow): the tab page's header with the
/// title, the field floating at the bottom above the mini player and riding on the keyboard, "Zuletzt gesucht" with the
/// Player's rows, then the genres.
///
/// Typing: every keystroke goes to the core, which debounces 300 ms, shows `searching` at once and keeps the old hits.
/// Results: capsules, the top hit, Songs, Alben, Künstler, Playlists. A result that opens sends `submit` so the term is
/// remembered. `SearchScreen` decides idle / searching / results / no results / failed / offline.
///
/// The way in is the round button beside the mini player (`MusicRoot`): it brings this page and opens the
/// field (`musicSearchFocusTick`).
struct MusicSearchScreen: View {
    let model: SearchModel
    /// Room under the content: the bar, the mini player row and the gap (from `MusicRoot`).
    let bottomClearance: CGFloat
    @Environment(\.musicPush) private var push
    private let dropped = AppCore.shared.session.dropped
    /// The typed term and the field's focus, shared with the floating field the root draws (`MusicSearchFieldHost`).
    @Bindable var input: MusicSearchInput
    @Environment(\.sectionActive) private var sectionActive
    @Environment(\.musicSearchFocusTick) private var focusTick
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }

    var body: some View {
        let view = model.view
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                switch view.screen {
                case .idle(let recentsTitle, _, let recents, let genresTitle, let genres):
                    idle(recentsTitle, recents, genresTitle, genres)
                case .searching(_, let previous):
                    if let previous {
                        results(previous, view: view)
                            .opacity(0.5)   // token-lint: allow old hits while the new ones load
                            .transition(.opacity.animation(Theme.motionReduced ? nil : .easeOut(duration: 0.15)))   // token-lint: allow quick dim, no blink
                    } else {
                        RowsPlaceholder(count: 5)
                    }
                case .results(_, let hits):
                    #if DEBUG
                    results(WorstCase.results(HolenProof.patched(hits)), view: view)
                    #else
                    results(hits, view: view)
                    #endif
                case .noResults(_, let title):
                    PageMessage(title: title)
                case .failed(_, let message, let retry):
                    PageMessage(title: message, button: retry, action: model.retry)
                case .offline(_, let title, let retry):
                    PageMessage(title: title, button: retry, action: model.retry)
                }
            }
            // Regular width (iPad): hits stand centred at the read width; the idle page centres its recents itself so the
            // genre grid can use the full width.
            .musicReadColumn(wide: wide && !isIdle && !showsResults)
            .padding(.top, PageHeader.contentGap)
            // The last row stays clear of the floating field, the mini player and the bar.
            .padding(.bottom, bottomClearance + fieldRoom)
        }
        .scrollIndicators(.hidden)
        // Scrolling closes the keyboard: at once while nothing is typed (the Player's search), with the finger once a word stands.
        .scrollDismissesKeyboard(input.text.isEmpty ? .immediately : .interactively)
        // The capsules are pinned under the title: they sit in front of the top blur, never under it.
        .pinnedHeader("Suche", mode: .away, glow: glowPicture(view.screen)) { chips }
        // The search button beside the mini player: the page comes, then the field opens (and rides up on the keyboard).
        .onChange(of: focusTick, initial: true) { _, tick in if tick > 0 { input.focused = true } }
        .onChange(of: sectionActive) { _, shown in if !shown { input.focused = false } }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.reason.ignoresSafeArea())
        .onChange(of: input.text) { _, new in model.setText(new) }
        // Only while this place is shown: the loop picks up from the core's version when the place comes back.
        .task(id: sectionActive) { if sectionActive { await model.observe() } }
        .task {
            model.load()
            #if DEBUG
            if let term = UserDefaults.standard.string(forKey: "MusicProofSearch") {
                try? await Task.sleep(for: .seconds(8))
                input.text = term
            }
            if SearchModeProof.requested {
                await SearchModeProof.run(inFront: { sectionActive }, enter: { input.focused = true }, leave: { input.text = ""; input.focused = false })
            }
            #endif
        }
    }

    /// The top glow takes its colour from the first genre's cover while idle.
    private func glowPicture(_ screen: SearchScreen) -> URL? {
        guard case .idle(_, _, _, _, let genres) = screen else { return nil }
        return genres.lazy.compactMap { $0.images?.glowPicture }.first
    }

    // MARK: Field

    /// Room the floating field takes above the mini player row: the field and the gap under it.
    private var fieldRoom: CGFloat { SwiftlyTokens.Size.searchField + SwiftlyTokens.Spacing.floatGap }

    // MARK: Capsules

    @ViewBuilder
    private var chips: some View {
        if showsChips {
            ChipRow(items: model.view.chips.map { ($0.kind, $0.label, $0.selected) }) { model.toggle($0) }
                // The capsules scroll edge to edge: out of the header's side margins (they bring their own).
                .padding(.horizontal, -Theme.edgeSpacing)
        }
    }

    /// Capsules show with results (also while the next ones load over the old hits).
    private var showsChips: Bool { showsResults }

    /// Hits on the page (also the old ones under a new search): lists take the read column themselves, the rail runs full width.
    private var showsResults: Bool {
        switch model.view.screen {
        case .results: true
        case .searching(_, let previous): previous != nil
        default: false
        }
    }

    private var isIdle: Bool {
        if case .idle = model.view.screen { return true }
        return false
    }

    // MARK: Idle

    @ViewBuilder
    private func idle(_ recentsTitle: String, _ recents: [String], _ genresTitle: String, _ genres: [GenreTile]) -> some View {
        if !recents.isEmpty {
            recent(recentsTitle, recents).musicReadColumn(wide: wide)
        }
        // **What the tiles are**: the genres of the own library, under the shared group heading, each tile
        // with the genre's name and one of its covers. No genres from the server: no section.
        if !genres.isEmpty {
            GroupsTitle(verbatim: genresTitle)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, recents.isEmpty ? 0 : SwiftlyTokens.Spacing.lg)
                .musicGridColumn(wide: wide)
            WidthColumns(wide: wide, margin: Theme.edgeSpacing, gap: LibraryMetric.gridGap, minTile: SwiftlyTokens.Size.gridTileGenreMin,
                         compact: StartMetric.searchGenreColumns(wide: false), regular: StartMetric.searchGenreColumns(wide: true),
                         capped: true) { count in
                let columns = Array(repeating: GridItem(.flexible(), spacing: LibraryMetric.gridGap, alignment: .top), count: count)
                LazyVGrid(columns: columns, spacing: LibraryMetric.gridGap) {
                    ForEach(genres, id: \.name) { genre in
                        Button { push(.genre(name: genre.name)) } label: { GenreGridTile(genre: genre) }
                            .buttonStyle(Theme.PressButton())
                    }
                }
                .padding(.horizontal, Theme.edgeSpacing)
            }
        }
        if recents.isEmpty && genres.isEmpty { emptyHint }
    }

    /// **"Zuletzt gesucht", the Player's way** (`SearchView.recent`): the shared head with "Löschen", then one row per
    /// term with the clock glyph, separated by hairlines. A tap searches the word again.
    private func recent(_ title: String, _ recents: [String]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            RecentSearchesHeader(title: { category(title) }, clear: model.clearRecents)
                .padding(.horizontal, Theme.edgeSpacing)
            ForEach(Array(recents.enumerated()), id: \.offset) { spot, term in
                Button {
                    input.text = term
                    input.focused = false
                    model.tapRecent(term)
                } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        Image(icon: "clock.arrow.circlepath")
                            .font(Theme.body)
                            .foregroundStyle(Theme.font)
                            .frame(width: 20)   // token-lint: allow as the Player's recent row glyph column
                            .accessibilityHidden(true)
                        Text(verbatim: term)
                            .growing(15, .semibold)   // token-lint: allow as the Player's recent row
                            .foregroundStyle(Theme.font)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, Theme.edgeSpacing)
                    // `minHeight`: a larger system font grows the row instead of clipping the word.
                    .frame(minHeight: 44)   // token-lint: allow hit target, as the Player's
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                if spot < recents.count - 1 {
                    SeparatorLine().padding(.leading, Theme.separatorInset(wide: false))
                }
            }
        }
    }

    /// Nothing typed, nothing searched yet and no genres: the Player's notice, not an empty state.
    private var emptyHint: some View {
        VStack(spacing: SwiftlyTokens.Spacing.sm) {
            Image(icon: "magnifyingglass", size: 44)   // token-lint: allow as the Player's empty-search glyph
                .font(.app(size: 44))   // token-lint: allow as the Player's empty-search glyph
                .foregroundStyle(Theme.font)
                .accessibilityHidden(true)
            Text("Künstler, Alben und Songs durchsuchen")
                .growing(15)   // token-lint: allow as the Player's empty-search line
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
                .padding(.horizontal, Theme.edgeSpacing)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, SwiftlyTokens.Spacing.xl * 3)
    }

    /// The search heading at the level of every group title (the Player's `SearchView.category`).
    private func category(_ title: String) -> some View {
        Text(verbatim: title)
            .font(Theme.rail)
            .tracking(Theme.lockSection)
            .foregroundStyle(Theme.font)
            .lineLimit(1)
            .accessibilityAddTraits(.isHeader)
    }

    // MARK: Results

    @ViewBuilder
    private func results(_ hits: ResultsView, view: SearchView) -> some View {
        if let top = hits.top {
            VStack(alignment: .leading, spacing: 0) {
                heading(top.title)
                Button { open(top.row) } label: { TopResultCard(top: top) }
                    .buttonStyle(Theme.PressButton())
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.bottom, SwiftlyTokens.Spacing.lg)
            }
            .musicReadColumn(wide: wide)
        }
        section(.songs, hits.songs, view: view) { row in
            EntitySongRow(row: row, compact: true, play: { open(row) }, actions: SongActions(
                next: { model.songPlayNext(id: row.id) },
                queue: { model.songAddToQueue(id: row.id) },
                mix: { model.songMix(id: row.id) },
                playlist: { AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id])) },
                heart: (row.favourite, { model.toggleFavourite(id: row.id) }),
                album: row.albumId.map { id in { push(.album(id: id)) } },
                artist: row.artistId.map { id in { push(.artist(id: id)) } }
            ))
        }
        if !hits.albums.isEmpty {
            heading(label(.albums, view))
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(hits.albums, id: \.key) { row in
                        EntityButton(row: row, open: open, tile: true) { EntityTile(row: row, side: StartMetric.smallSide(wide: wide)) }
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .padding(.bottom, SwiftlyTokens.Spacing.lg)
        }
        section(.artists, hits.artists, view: view) { row in
            EntityButton(row: row, open: open) { EntityListRow(row: row, compact: true, heart: { open(row) }) }
        }
        section(.playlists, hits.playlists, view: view) { row in
            EntityButton(row: row, open: open) { EntityListRow(row: row, compact: true, heart: { open(row) }) }
        }
        // Holen: what the library lacks (only with DroppedNeedle connected; the core sends none otherwise).
        if dropped.connected, !hits.outside.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                HolenHeading(title: hits.outsideTitle)
                LazyVStack(spacing: 0) {
                    ForEach(hits.outside, id: \.key) { item in
                        HolenRow(key: item.key, title: item.title, line: item.line, imageUrl: item.imageUrl, compact: true) { openOutside(item) }
                    }
                }
                .padding(.bottom, SwiftlyTokens.Spacing.lg)
            }
            .musicReadColumn(wide: wide)
        }
    }

    private func openOutside(_ item: OutsideItem) {
        input.focused = false
        model.submit()
        guard item.kind != .song else { return }
        if case .inLibrary(let id?) = dropped.state(of: item.key) { push(.album(id: id)) } else { push(.outsideAlbum(key: item.key)) }
    }

    @ViewBuilder
    private func section<Row: View>(_ kind: SearchKind, _ rows: [EntityRow], view: SearchView, @ViewBuilder row: @escaping (EntityRow) -> Row) -> some View {
        if !rows.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                if !label(kind, view).isEmpty { heading(label(kind, view)) }
                LazyVStack(spacing: 0) { ForEach(rows, id: \.key) { row($0) } }
                    .padding(.bottom, SwiftlyTokens.Spacing.lg)
            }
            .musicReadColumn(wide: wide)
        }
    }

    private func label(_ kind: SearchKind, _ view: SearchView) -> String {
        view.chips.first { $0.kind == kind }?.label ?? ""
    }

    private func open(_ row: EntityRow) {
        input.focused = false
        model.submit()
        if row.kind == .song {
            model.playSong(id: row.id)
            AppCore.shared.session.recentChanged()
        } else {
            row.open(push: push)
        }
    }

    /// A results group heading: the shared group title (the Player's search headings sit at the same level).
    private func heading(_ title: String) -> some View {
        GroupsTitle(verbatim: title)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A genre: the shared genre tile as a card in a column of the grid, one of its covers filling it, the name on it.
private struct GenreGridTile: View {
    let genre: GenreTile

    var body: some View {
        // The cover fills the card: decoded a little wider than a phone column, centred and clipped by the card. A genre
        // without a cover is the plain card with its name; the cover's placeholder note sat under the name.
        SwiftlyGenreTile(name: genre.name, card: cover)
    }

    @ViewBuilder private var cover: some View {
        if let images = genre.images, images.px120 ?? images.px300 ?? images.px600 != nil {
            CoverImage(urls: images, tintKey: genre.tintKey, side: 200)   // token-lint: allow decode size over one column
        }
    }
}

/// The best hit: the artist (round photo) or song on the tint of its picture; a play disc for a song.
private struct TopResultCard: View {
    let top: TopResult
    @State private var feeder = CoverTintFeeder.shared

    var body: some View {
        let tint = feeder.tint(for: top.row.tintKey)
        HStack(spacing: 14) {   // token-lint: allow draft 8 top result gap
            EntityArt(row: top.row, side: 76)   // token-lint: allow draft 8 top result photo
                .frame(width: 76, height: 76)   // token-lint: allow draft 8 top result photo
            VStack(alignment: .leading, spacing: 3) {   // token-lint: allow draft 8 title to line
                Text(verbatim: top.row.title)
                    .font(Theme.rail)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                if let line = top.row.line {
                    Text(verbatim: line).growing(Theme.captionDefaultStep).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if top.row.kind == .song {
                Image(icon: "play.fill", size: 15)
                    .growing(Theme.bodyStep)
                    .foregroundStyle(Theme.font)
                    .padding(.leading, 2)   // token-lint: allow optical centre of the play glyph
                    .frame(width: 36, height: 36)   // token-lint: allow draft 7 play disc
                    .background(Circle().fill(Color.white.opacity(0.12)))   // token-lint: allow draft 7 onTint/fill
                    .frame(width: 44, height: 44)   // token-lint: allow hit target
                    .accessibilityHidden(true)
            }
        }
        .padding(.vertical, 14)    // token-lint: allow draft 8 top result inset
        .padding(.leading, 14)     // token-lint: allow draft 8 top result inset
        .padding(.trailing, 10)    // token-lint: allow draft 8 top result inset
        .background(tint.map { Color(rgb: $0.card) } ?? Theme.area)
        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous))
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint != nil)   // token-lint: allow
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [top.title, top.row.title, top.row.line].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityHint(top.row.kind == .song ? Text("Abspielen") : Text(verbatim: ""))
    }
}
