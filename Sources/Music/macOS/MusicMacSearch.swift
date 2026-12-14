import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of the Suche page on the Mac.
private enum SearchMetric {
    static let fieldWidth: CGFloat = 480    // token-lint: allow desktop search field width, no token yet
    static let genreMin: CGFloat = 180      // token-lint: allow adaptive genre tile minimum
    static let topCard: CGFloat = 96        // token-lint: allow top result photo
    static let songRow: CGFloat = 56        // token-lint: allow song row height
    static let songCover: CGFloat = 40      // token-lint: allow song row cover
    static let tile: CGFloat = 160          // token-lint: allow album / artist tile
    static let readWidth: CGFloat = 760     // token-lint: allow songs list read width
}

/// **Suche on `SearchModel`, for the Mac:** the same core model as the phone (idle with genres and recents, searching,
/// results with the scope chips, no results, failed, offline). The field sits at the top: ⌘F focuses it (`focusTick`
/// counts the presses), Esc clears it. A double click on a song plays it; album and artist tiles call the hooks.
struct MusicMacSearch: View {
    let model: SearchModel
    let focusTick: Int
    /// False while another place is shown: the hidden page stays built but stops observing the core.
    var isActive = true
    var onOpenAlbum: (String) -> Void = { _ in }
    var onOpenArtist: (String) -> Void = { _ in }
    var onOpenPlaylist: (String) -> Void = { _ in }

    @State private var text = ""
    @State private var selected: String?
    @FocusState private var focused: Bool

    var body: some View {
        let view = model.view
        VStack(alignment: .leading, spacing: 0) {
            Text("Suche")
                .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                .foregroundStyle(Theme.font)
                .padding(.horizontal, MusicMacMetric.margin)
                .padding(.top, MusicMacMetric.top)
                .accessibilityAddTraits(.isHeader)
            SwiftlySearchField(.filled, text: $text, placeholder: Text("Künstler, Alben, Songs"), clearLabel: Text("Eingabe löschen"),
                               icon: Image(icon: "magnifyingglass", size: 17), clearIcon: Image(icon: "xmark.circle.fill", size: 17),   // token-lint: allow field glyphs
                               focused: $focused) { model.submit() }
                .textFieldStyle(.plain)   // one field: no system bezel inside the capsule
                .frame(maxWidth: SearchMetric.fieldWidth)
                .padding(.horizontal, MusicMacMetric.margin)
                .padding(.top, 16)   // token-lint: allow title to field
                .accessibilityIdentifier("music-search-field")
            if showsChips(view.screen) {
                HStack(spacing: 8) {   // token-lint: allow chip gap
                    ForEach(view.chips, id: \.label) { chip in
                        SwiftlyChip(chip.label, selected: chip.selected, device: .mac) { model.toggle(chip.kind) }
                    }
                }
                .padding(.horizontal, MusicMacMetric.margin)
                .padding(.top, 12)   // token-lint: allow field to chips
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) { page(view) }
                    .padding(.top, 20)   // token-lint: allow chips to content
                    .padding(.bottom, MusicMacMetric.margin)
            }
            .scrollBounceBehavior(.basedOnSize)
            .lookGlow(image: glowPicture(view.screen))   // lint-frame: allow Mac has no tab frame yet; same glow source as the phone
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .onKeyPress(.escape) {
            guard !text.isEmpty || focused else { return .ignored }
            text = ""
            focused = false
            return .handled
        }
        .onChange(of: text) { _, new in model.setText(new) }
        .onChange(of: focusTick) { _, _ in focused = true }
        .task(id: isActive) { if isActive { await model.observe() } }
        .task { model.load() }
        .onAppear { focused = true }
        .accessibilityIdentifier("music-search")
    }

    /// The top glow takes its colour from the first genre's cover while idle, as on the phone.
    private func glowPicture(_ screen: SearchScreen) -> URL? {
        guard case .idle(_, _, _, _, let genres) = screen else { return nil }
        return genres.lazy.compactMap { $0.images?.glowPicture }.first
    }

    private func showsChips(_ screen: SearchScreen) -> Bool {
        switch screen {
        case .results: true
        case .searching(_, let previous): previous != nil
        default: false
        }
    }

    @ViewBuilder private func page(_ view: SearchView) -> some View {
        switch view.screen {
        case .idle(let recentsTitle, let clearLabel, let recents, let genresTitle, let genres):
            idle(recentsTitle, clearLabel, recents, genresTitle, genres)
        case .searching(_, let previous):
            if let previous { results(previous, view: view).opacity(0.5) } else { rowsPlaceholder }   // token-lint: allow old hits while the new ones load
        case .results(_, let hits):
            results(WorstCase.results(hits), view: view)
        case .noResults(_, let title):
            message(title, button: nil)
        case .failed(_, let message, let retry):
            self.message(message, button: retry)
        case .offline(_, let title, let retry):
            message(title, button: retry)
        }
    }

    // MARK: Idle

    @ViewBuilder private func idle(_ recentsTitle: String, _ clearLabel: String, _ recents: [String],
                                   _ genresTitle: String, _ genres: [GenreTile]) -> some View {
        if !recents.isEmpty {
            heading(recentsTitle, action: (clearLabel, model.clearRecents))
            VStack(alignment: .leading, spacing: 0) {
                ForEach(recents, id: \.self) { term in
                    Button {
                        text = term
                        model.tapRecent(term)
                    } label: {
                        HStack(spacing: 12) {   // token-lint: allow icon to term
                            Image(icon: "magnifyingglass", size: 15).foregroundStyle(Theme.fontVeryQuiet)   // token-lint: allow row glyph
                            Text(verbatim: term).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 12)   // token-lint: allow row inset
                        .frame(height: 36)          // token-lint: allow recent row height
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(Theme.PressRow())
                }
            }
            .frame(maxWidth: SearchMetric.readWidth, alignment: .leading)
            .padding(.horizontal, MusicMacMetric.margin - 12)   // token-lint: allow row inset compensation
            .padding(.top, 8)       // token-lint: allow heading to rows
            .padding(.bottom, 28)   // token-lint: allow recents to genres
        }
        if !genres.isEmpty {
            heading(genresTitle)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: SearchMetric.genreMin, maximum: 280), spacing: MusicMacMetric.tileGap)],   // token-lint: allow adaptive genre grid
                      alignment: .leading, spacing: MusicMacMetric.tileGap) {
                ForEach(genres, id: \.name) { genre in
                    Button { MusicMacNavigator.shared.openGenre(name: genre.name) } label: {
                        SwiftlyGenreTile(name: genre.name) { MusicMacGenrePicture(urls: genre.images, tintKey: genre.tintKey) }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: genre.name))
                }
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .padding(.top, 12)   // token-lint: allow heading to grid
        }
    }

    // MARK: Results

    @ViewBuilder private func results(_ hits: ResultsView, view: SearchView) -> some View {
        if let top = hits.top {
            heading(top.title)
            Button { open(top.row) } label: { topCard(top) }
                .buttonStyle(.plain)
                .frame(maxWidth: SearchMetric.readWidth)
                .padding(.horizontal, MusicMacMetric.margin)
                .padding(.top, 12)      // token-lint: allow heading to card
                .padding(.bottom, 28)   // token-lint: allow card to songs
        }
        if !hits.songs.isEmpty {
            heading(label(.songs, view))
            LazyVStack(spacing: 0) { ForEach(hits.songs, id: \.key) { songRow($0) } }
                .frame(maxWidth: SearchMetric.readWidth)
                .padding(.horizontal, MusicMacMetric.margin - 12)   // token-lint: allow row inset compensation
                .padding(.top, 8)       // token-lint: allow heading to rows
                .padding(.bottom, 28)   // token-lint: allow section gap
        }
        if !hits.albums.isEmpty { rail(label(.albums, view), hits.albums, round: false) }
        if !hits.artists.isEmpty { rail(label(.artists, view), hits.artists, round: true) }
        if !hits.playlists.isEmpty { rail(label(.playlists, view), hits.playlists, round: false) }
        // Holen: what the library lacks (only with DroppedNeedle connected; the core sends none otherwise).
        if AppCore.shared.session.dropped.connected, !hits.outside.isEmpty {
            heading(hits.outsideTitle)
            VStack(spacing: 0) {
                ForEach(hits.outside, id: \.key) { item in
                    MusicMacHolenRow(key: item.key, title: item.title, line: item.line, imageUrl: item.imageUrl) { openOutside(item) }
                }
            }
            .frame(maxWidth: SearchMetric.readWidth)
            .padding(.horizontal, MusicMacMetric.margin - 12)   // token-lint: allow row inset compensation
            .padding(.top, 8)       // token-lint: allow heading to rows
            .padding(.bottom, 28)   // token-lint: allow section gap
        }
    }

    private func label(_ kind: SearchKind, _ view: SearchView) -> String {
        view.chips.first { $0.kind == kind }?.label ?? ""
    }

    private func rail(_ title: String, _ rows: [EntityRow], round: Bool) -> some View {
        MusicMacPaged { pager in
            VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to tiles
                MusicMacRailHeader(title: title, pager: pager)
                    .padding(.horizontal, MusicMacMetric.margin)
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: MusicMacMetric.tileGap) {
                        ForEach(rows, id: \.key) { row in
                            SwiftlyTile(mode: round ? .person : .square, size: .mac, title: row.title, subtitle: row.line,
                                        width: SearchMetric.tile,
                                        look: SwiftlyTileLook(title: Theme.font, titleQuiet: Theme.fontQuiet, subtitle: Theme.fontVeryQuiet,
                                                              accent: Theme.accent, surface: Theme.area),
                                        accessibilityLabel: [row.title, row.line].compactMap { $0 }.joined(separator: ", "),
                                        action: { open(row) }) {
                                MusicMacSearchCover(urls: row.images, side: SearchMetric.tile)
                                    .clipShape(RoundedRectangle(cornerRadius: round ? SearchMetric.tile / 2 : 0, style: .continuous))
                            }
                            .pointerStyle(.link)
                            .musicMacAlbumMenu(row.kind == .album ? row.id : nil, favourite: row.favourite)
                            .musicMacPlaylistMenu(row.kind == .playlist ? row.id : nil, name: row.title)
                        }
                    }
                    .padding(.horizontal, MusicMacMetric.margin)
                }
                .musicMacPaging(pager)
            }
            .padding(.bottom, MusicMacMetric.railGap)
        }
    }

    private func topCard(_ top: TopResult) -> some View {
        let tint = CoverTintFeeder.shared.tint(for: top.row.tintKey)
        return HStack(spacing: 16) {   // token-lint: allow photo to text
            MusicMacSearchCover(urls: top.row.images, tintKey: top.row.tintKey, side: SearchMetric.topCard)
                .clipShape(RoundedRectangle(cornerRadius: top.row.kind == .artist ? SearchMetric.topCard / 2 : SwiftlyTokens.Radius.small, style: .continuous))
            VStack(alignment: .leading, spacing: 4) {   // token-lint: allow title to line
                Text(verbatim: top.row.title).swiftlyText(SwiftlyTokens.TypeScale.titleLarge).foregroundStyle(Theme.font).lineLimit(1)
                if let line = top.row.line {
                    Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
            if top.row.kind == .song {
                Image(icon: "play.fill", size: 18).foregroundStyle(Theme.font)   // token-lint: allow play glyph
                    .frame(width: 44, height: 44)   // token-lint: allow hit target
                    .background(Circle().fill(Color.white.opacity(0.12)))   // token-lint: allow onTint fill
            }
        }
        .padding(16)   // token-lint: allow card inset
        .background(tint.map { Color(rgb: $0.card) } ?? Theme.area,
                    in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint != nil)   // token-lint: allow
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [top.title, top.row.title, top.row.line].compactMap { $0 }.joined(separator: ", ")))
    }

    private func songRow(_ row: EntityRow) -> some View {
        MusicMacSongRow(row: row, selected: selected == row.key, play: { open(row) }, select: { selected = row.key },
                        menu: [
                            .action(id: "heart", label: String(localized: "Favorit"), symbol: row.favourite ? "heart.fill" : "heart"),
                            .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
                            .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
                            .action(id: "mix", label: String(localized: "Mix zu diesem Song"), symbol: "sparkles"),
                            .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus"),
                        ] + musicMacGoToRows(albumId: row.albumId, artistId: row.artistId),
                        run: { id in
                            switch id {
                            case "heart": model.toggleFavourite(id: row.id)
                            case "next": model.songPlayNext(id: row.id)
                            case "queue": model.songAddToQueue(id: row.id)
                            case "mix": model.songMix(id: row.id)
                            case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id]))
                            case "album": if let id = row.albumId { onOpenAlbum(id) }
                            case "artist": if let id = row.artistId { onOpenArtist(id) }
                            default: break
                            }
                        })
    }

    private func openOutside(_ item: OutsideItem) {
        model.submit()
        guard item.kind != .song else { return }
        MusicMacHolenOpen.key(item.key)
    }

    /// A hit opens: a song plays through the core and the bar, an album or artist goes to the hooks. The term is remembered.
    private func open(_ row: EntityRow) {
        model.submit()
        switch row.kind {
        case .song:
            model.playSong(id: row.id)
            AppCore.shared.session.recentChanged()
        case .album: onOpenAlbum(row.id)
        case .artist: onOpenArtist(row.id)
        case .playlist: onOpenPlaylist(row.id)
        case .playlist: break   // the playlist page comes with the library step
        }
    }

    // MARK: Parts

    private func heading(_ title: String, action: (String, () -> Void)? = nil) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {   // token-lint: allow title to action
            SwiftlyRailHeader(title: Text(verbatim: title), link: nil, linkLabel: Text(verbatim: title),
                              titleColor: Theme.font, linkColor: Theme.fontQuiet)   // the Start page's heading part
                .accessibilityAddTraits(.isHeader)
            if let action {
                Spacer(minLength: 0)
                Button(action: action.1) {
                    Text(verbatim: action.0).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet)
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: action == nil ? nil : SearchMetric.readWidth, alignment: .leading)
        .padding(.horizontal, MusicMacMetric.margin)
    }

    private var rowsPlaceholder: some View {
        VStack(spacing: 8) {   // token-lint: allow placeholder row gap
            ForEach(0 ..< 5, id: \.self) { _ in
                RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous)
                    .fill(Theme.area).frame(height: SearchMetric.songCover)
            }
        }
        .frame(maxWidth: SearchMetric.readWidth)
        .padding(.horizontal, MusicMacMetric.margin)
        .accessibilityHidden(true)
    }

    private func message(_ title: String, button: String?) -> some View {
        VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to button
            Text(verbatim: title).font(.swiftly(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.font)
            if let button {
                Button(action: model.retry) {
                    Text(verbatim: button)
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 16)   // token-lint: allow button inset
                        .padding(.vertical, 8)      // token-lint: allow button inset
                        .background(Theme.area, in: Capsule())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, MusicMacMetric.margin)
    }
}

/// One song hit: cover, title, artist line. Hover tints the row, a click selects it, a double click plays it.
private struct MusicMacSongRow: View {
    let row: EntityRow
    let selected: Bool
    let play: () -> Void
    let select: () -> Void
    let menu: [SwiftlyMenuRowSpec]
    let run: (String) -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 12) {   // token-lint: allow cover to text
            MusicMacSearchCover(urls: row.images, side: SearchMetric.songCover)
                .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                Text(verbatim: row.title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                if let line = row.line {
                    Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelIndex)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
            if row.favourite { Image(icon: "heart.fill", size: 14).foregroundStyle(Theme.accent) }   // token-lint: allow row glyph
        }
        .padding(.horizontal, 12)   // token-lint: allow row inset
        .frame(height: SearchMetric.songRow)
        .background(Theme.hoverArea.opacity(hovering || selected ? 1 : 0),
                    in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .musicMacRowPress()
        .onTapGesture(count: 2, perform: play)
        .onTapGesture(perform: select)
        .swiftlyPressMenu(shape: .small, rows: { menu }, run: run)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [row.title, row.line, row.favourite ? String(localized: "Favorit") : nil].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(.isButton)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityAction { play() }
        .musicMacMenuActions(menu, run: run)
        // Keyboard: Tab reaches the hit, Return plays it (as the library rows).
        .focusable()
        .onKeyPress(.return) { play(); return .handled }
    }
}

/// The cover at the tier that fits its size (as the Start page's).
private struct MusicMacSearchCover: View {
    let urls: ImageUrls?
    var tintKey: String? = nil
    let side: CGFloat

    var body: some View {
        let address = (side > 120 ? urls?.px600 ?? urls?.px300 : urls?.px300 ?? urls?.px120).flatMap(URL.init(string:))
        let _ = CoverTintFeeder.shared.expect(address, key: tintKey)
        Picture(url: address, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 24)
    }
}

/// The genre's picture for the blurred tile ground: only colour, never a glyph, so the name stays alone on the tile.
private struct MusicMacGenrePicture: View {
    let urls: ImageUrls?
    let tintKey: String?

    var body: some View {
        let address = (urls?.px300 ?? urls?.px120).flatMap(URL.init(string:))
        let _ = CoverTintFeeder.shared.expect(address, key: tintKey)
        Picture(url: address, width: 200, height: 200, corner: 0) { Color.clear }   // token-lint: allow decode size of the blurred picture
    }
}
