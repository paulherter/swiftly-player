import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of the Artist page on the Mac (named, no tokens yet).
enum MusicMacArtistMetric {
    static let hero: CGFloat = 420          // token-lint: allow hero band, as the Player Mac's detail hero (454) trimmed for a music page
    static let nameOverHero: CGFloat = 96   // token-lint: allow how far the name starts above the band's lower edge
    static let sectionGap: CGFloat = 32     // token-lint: allow section gap
    static let readColumn: CGFloat = 900    // token-lint: allow the head and the song list stay in a readable column
    static let songRow: CGFloat = 52        // token-lint: allow song row height
    static let songCover: CGFloat = 40      // token-lint: allow song row cover
    static let newestCover: CGFloat = 96    // token-lint: allow newest release card cover
    static let backSize: CGFloat = 32       // token-lint: allow back button disc
    static let button: CGFloat = 40         // token-lint: allow play button height
}

/// **One artist on `ArtistModel`, for the Mac:** the photo band fading into the page colour, name and facts on the fade,
/// Abspielen and Zufall, the newest release, Top-Songs (hover tint, double click plays, context menu) and the album
/// rails. The same core data and states (loading, content, error) as the phone's `ArtistScreen`.
struct MusicMacArtist: View {
    let artistId: String
    let back: () -> Void
    var onOpenAlbum: (String) -> Void = { _ in }
    var onOpenArtist: (String) -> Void = { _ in }

    @State private var model: ArtistModel?
    @State private var selected: String?

    var body: some View {
        let view = WorstCase.artist(model?.view)
        ZStack(alignment: .topLeading) {
            ScrollView {
                content(view)
                    .padding(.bottom, MusicMacMetric.margin)
            }
            .scrollBounceBehavior(.basedOnSize)
            backButton
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .accessibilityIdentifier("music-artist")
        .task(id: artistId) {
            let made = AppCore.shared.session.artistModel(artistId: artistId)
            model = made
            made.load()
            await made.observe()
        }
    }

    private var backButton: some View {
        MusicMacBackButton(back: back, identifier: "artist-back")
    }

    @ViewBuilder private func content(_ view: ArtistView?) -> some View {
        switch view?.screen {
        case nil, .loading:
            MusicMacArtistPlaceholder()
        case .loaded(let head, let topSongs, let albums, let singles, let missing):
            loaded(view!, head, topSongs, albums, singles, missing)
        case .error(let message, let retryLabel):
            MusicMacArtistError(message: message, button: retryLabel) { model?.retry() }
        }
    }

    private func loaded(_ view: ArtistView, _ head: ArtistHead, _ topSongs: [SongRow],
                        _ albums: [AlbumCard], _ singles: [AlbumCard], _ missing: [MissingRelease]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Color.clear.frame(height: hasPhoto(head) ? MusicMacArtistMetric.hero - MusicMacArtistMetric.nameOverHero : MusicMacMetric.top + 36)   // token-lint: allow below the back link without a photo
            headBlock(head, view)
            if topSongs.isEmpty && albums.isEmpty && singles.isEmpty {
                MusicMacStartMessage(title: String(localized: "Noch keine Musik von diesem Künstler"), line: nil, button: nil, action: {})
                    .padding(.top, MusicMacArtistMetric.sectionGap)
            }
            if let newest = Self.newest(albums + singles) {
                MusicMacNewest(card: newest)
                    .padding(.top, MusicMacArtistMetric.sectionGap)
            }
            if !topSongs.isEmpty {
                MusicMacRailHeader(title: view.topSongsTitle,
                                   all: topSongs.count >= 5 ? { MusicMacNavigator.shared.openArtistTop(id: artistId, name: head.name) } : nil)
                    .padding(.horizontal, MusicMacMetric.margin)
                    .padding(.top, MusicMacArtistMetric.sectionGap)
                    .padding(.bottom, 8)   // token-lint: allow heading to rows
                LazyVStack(spacing: 0) {
                    ForEach(topSongs, id: \.rowKey) { row in
                        MusicMacSongRow(row: row, selected: selected == row.rowKey,
                                        select: { selected = row.rowKey },
                                        play: { model?.play(from: Int(row.index)); AppCore.shared.session.recentChanged() },
                                        run: { run($0, row) })
                    }
                }
                .padding(.horizontal, MusicMacMetric.margin - 12)   // token-lint: allow rows' own 12 inset keeps the text on the margin
            }
            rail(view.albumsTitle, albums, all: albums.count > 3 ? { MusicMacNavigator.shared.openArtistAlbums(id: artistId) } : nil)
            rail(view.singlesTitle, singles)
            if AppCore.shared.session.dropped.connected, !missing.isEmpty { missingSection(view, missing) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(alignment: .top) {
            MusicMacWash(cover: washCover(head, albums + singles),
                         since: hasPhoto(head) ? MusicMacArtistMetric.hero : MusicMacArtistMetric.hero / 2)   // token-lint: allow shorter run-out without a photo
        }
        .background(alignment: .top) { if hasPhoto(head) { backdrop(head) } }
    }

    private func hasPhoto(_ head: ArtistHead) -> Bool {
        (head.hero?.px1000 ?? head.photo?.px300 ?? head.photo?.px600 ?? head.photo?.px1000) != nil
    }

    /// The wash colour: the photo, or the first album's cover when the artist has no photo.
    private func washCover(_ head: ArtistHead, _ cards: [AlbumCard]) -> URL? {
        let photo = head.photo?.px600 ?? head.photo?.px300 ?? head.hero?.px1000
        let cover = cards.lazy.compactMap { $0.images?.px600 ?? $0.images?.px300 }.first
        return (photo ?? cover).flatMap(URL.init(string:))
    }

    private func headBlock(_ head: ArtistHead, _ view: ArtistView) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(verbatim: head.name)
                .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                .foregroundStyle(Theme.font)
                .lineLimit(2)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: (Array(head.genres.prefix(2)) + [head.facts]).joined(separator: " · "))
                .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(1)
                .padding(.top, 4)   // token-lint: allow name to facts
            if let notice = view.notice {
                Button { model?.dismissNotice() } label: {
                    Text(verbatim: notice).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet)
                        .multilineTextAlignment(.leading)
                }
                .buttonStyle(.plain)
                .padding(.top, 8)   // token-lint: allow notice under the facts
            }
            MusicMacHeadButtons(labels: (view.playLabel, view.shuffleLabel),
                                play: { model?.playTop(); AppCore.shared.session.recentChanged() },
                                shuffle: { model?.shuffle(); AppCore.shared.session.recentChanged() }) {
                if let heart = head.favourite { artistHeart(heart) }
            }
            .padding(.top, 20)   // token-lint: allow facts to buttons
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .frame(maxWidth: MusicMacArtistMetric.readColumn + 2 * MusicMacMetric.margin, alignment: .leading)
    }

    /// The artist's heart beside the buttons (the phone's `PageHeart`).
    private func artistHeart(_ on: Bool) -> some View {
        Button { model?.toggleArtistHeart() } label: {
            Image(icon: on ? "heart.fill" : "heart", size: 22)   // token-lint: allow heart glyph, as on the phone
                .foregroundStyle(on ? Theme.accent : Theme.font)
                .frame(width: 44, height: 44)   // token-lint: allow round button, as the head's menu
                .background(Theme.area, in: Circle())
        }
        .buttonStyle(.plain)
        .pointerStyle(.link)
        .accessibilityLabel(Text("Favorit"))
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    @ViewBuilder private func rail(_ title: String, _ cards: [AlbumCard], all: (() -> Void)? = nil) -> some View {
        if !cards.isEmpty {
            MusicMacPaged { pager in
                MusicMacRailHeader(title: title, all: all, pager: pager)
                    .padding(.horizontal, MusicMacMetric.margin)
                    .padding(.top, MusicMacArtistMetric.sectionGap)
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(alignment: .top, spacing: MusicMacMetric.tileGap) {
                        ForEach(cards, id: \.rowKey) { MusicMacAlbumTile(card: $0) }
                    }
                    .padding(.horizontal, MusicMacMetric.margin)
                }
                .musicMacPaging(pager)
                .padding(.top, 12)   // token-lint: allow heading to rail
            }
        }
    }

    /// Holen: what the artist released that the library lacks ("Fehlt noch"), with "Alle holen" (the phone's section).
    private func missingSection(_ view: ArtistView, _ missing: [MissingRelease]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                MusicMacRailHeader(title: view.missingTitle)
                Spacer(minLength: 0)
                Button { model?.getAllMissing() } label: {
                    Text(verbatim: view.getAllLabel)
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 12)   // token-lint: allow pill inset
                        .frame(height: 30)          // token-lint: allow pill height
                        .background(Theme.area, in: Capsule())
                        .contentShape(Capsule())
                }
                .buttonStyle(Theme.PressButton())
                .pointerStyle(.link)
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .padding(.top, MusicMacArtistMetric.sectionGap)
            .padding(.bottom, 8)   // token-lint: allow heading to rows
            LazyVStack(spacing: 0) {
                ForEach(missing, id: \.key) { release in
                    MusicMacHolenRow(key: release.key, title: release.title, line: Self.releaseLine(release),
                                     imageUrl: release.imageUrl) { MusicMacHolenOpen.key(release.key) }
                }
            }
            .padding(.horizontal, MusicMacMetric.margin - 12)   // token-lint: allow rows' own 12 inset keeps the text on the margin
        }
        .frame(maxWidth: MusicMacArtistMetric.readColumn + 2 * MusicMacMetric.margin, alignment: .leading)
    }

    private static func releaseLine(_ release: MissingRelease) -> String {
        let kind: String? = switch release.kind {
        case .album?: String(localized: "Album")
        case .single?: String(localized: "Single")
        case .ep?: "EP"
        default: nil
        }
        return [kind, release.year.map(String.init)].compactMap { $0 }.joined(separator: " · ")
    }

    private func run(_ id: String, _ row: SongRow) {
        let index = Int(row.index)
        switch id {
        case "next": model?.songPlayNext(index)
        case "queue": model?.songAddToQueue(index)
        case "mix": model?.songMix(index)
        case "heart": model?.toggleSongHeart(index)
        case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id]))
        case "album": if let id = row.albumId { onOpenAlbum(id) }
        case "artist": if let id = row.artistId { onOpenArtist(id) }
        default: break
        }
    }

    /// The newest release among albums and singles: the year in the card's line (the first one wins a tie).
    private static func newest(_ cards: [AlbumCard]) -> AlbumCard? {
        func year(_ card: AlbumCard) -> Int {
            card.line.flatMap { $0.split(whereSeparator: { !$0.isNumber }).compactMap { Int($0) }.first { $0 >= 1900 && $0 <= 2100 } } ?? 0
        }
        return cards.enumerated().max { (year($0.element), -$0.offset) < (year($1.element), -$1.offset) }?.element
    }

    /// The photo band and its fade into the page colour; the band scales with the window's width.
    private func backdrop(_ head: ArtistHead) -> some View {
        let address = (head.hero?.px1200 ?? head.hero?.px1000 ?? head.photo?.px1000 ?? head.photo?.px600 ?? head.photo?.px300)
            .flatMap(URL.init(string:))
        return GeometryReader { proxy in
            Picture(url: address, width: proxy.size.width, height: MusicMacArtistMetric.hero, corner: 0,
                    symbolText: "person.fill", characterSize: 64)
                .mask {
                    LinearGradient(stops: [.init(color: .black, location: 0.45), .init(color: .clear, location: 1)],   // token-lint: allow fade
                                   startPoint: .top, endPoint: .bottom)
                }
        }
        .frame(height: MusicMacArtistMetric.hero)
        .accessibilityHidden(true)
    }
}

/// A top song: cover, title, line, length. Hover tints the row, a double click plays, the context menu has the actions.
private struct MusicMacSongRow: View {
    let row: SongRow
    let selected: Bool
    let select: () -> Void
    let play: () -> Void
    let run: (String) -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: 12) {   // token-lint: allow cover to text
            MusicMacRowCover(urls: row.images, side: MusicMacArtistMetric.songCover)
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                Text(verbatim: row.title)
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                    .foregroundStyle(row.playing ? Theme.accent : Theme.font)
                    .lineLimit(1)
                if let line = row.line {
                    Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                }
            }
            Spacer(minLength: 8)   // token-lint: allow text to length
            if row.favourite { Image(icon: "heart.fill", size: 13).foregroundStyle(Theme.accent) }   // token-lint: allow glyph beside the length
            if let duration = row.duration {
                Text(verbatim: duration).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).monospacedDigit().lineLimit(1).fixedSize(horizontal: true, vertical: false)
            }
        }
        .padding(.horizontal, 12)   // token-lint: allow row inset
        .frame(height: MusicMacArtistMetric.songRow)
        .frame(maxWidth: MusicMacArtistMetric.readColumn)
        .background(selected ? Theme.raised : (hovering ? Theme.area : Color.clear),
                    in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .musicMacRowPress()
        .pointerStyle(.link)
        .onTapGesture(count: 2, perform: play)
        .onTapGesture(perform: select)
        .swiftlyPressMenu(shape: .small, rows: { menu }, run: run)
        // One element like the album's track rows: title, line, favourite and length spoken at once, the menu as actions.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [row.title, row.line, row.favourite ? String(localized: "Favorit") : nil, row.duration]
            .compactMap { $0 }.joined(separator: ", ")))
        .accessibilityAddTraits(selected || row.playing ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, play)
        .musicMacMenuActions(menu, run: run)
        // Keyboard: Tab reaches the song (also without "Keyboard navigation"), Return plays it (as the search hits).
        .focusable()
        .onKeyPress(.return) { play(); return .handled }
    }

    private var menu: [SwiftlyMenuRowSpec] {
        [.action(id: "heart", label: String(localized: "Favorit"), symbol: row.favourite ? "heart.fill" : "heart"),
         .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
         .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
         .action(id: "mix", label: String(localized: "Mix zu diesem Song"), symbol: "sparkles"),
         .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus")]
            + musicMacGoToRows(albumId: row.albumId, artistId: row.artistId)
    }
}

private struct MusicMacRowCover: View {
    let urls: ImageUrls?
    let side: CGFloat

    var body: some View {
        let address = (urls?.px120 ?? urls?.px300).flatMap(URL.init(string:))
        Picture(url: address, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 16)   // token-lint: allow glyph size in a small cover
            .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
    }
}

/// An album or single of the rail; a click calls the navigator's album hook.
struct MusicMacAlbumTile: View {
    let card: AlbumCard
    private let side = MusicMacMetric.railTile

    var body: some View {
        SwiftlyTile(mode: .square, size: .mac, title: card.title, subtitle: card.line, width: side,
                    look: SwiftlyTileLook(title: Theme.font, titleQuiet: Theme.fontQuiet, subtitle: Theme.fontVeryQuiet,
                                          accent: Theme.accent, surface: Theme.area),
                    accessibilityLabel: [card.title, card.line].compactMap { $0 }.joined(separator: ", "),
                    action: { MusicMacNavigator.shared.openAlbum(id: card.id) }) {
            let address = (card.images?.px600 ?? card.images?.px300).flatMap(URL.init(string:))
            Picture(url: address, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 28)   // token-lint: allow glyph size in a tile
        }
        .pointerStyle(.link)
        .musicMacAlbumMenu(card.id)
    }
}

/// The newest release as one wide card under the buttons.
private struct MusicMacNewest: View {
    let card: AlbumCard

    var body: some View {
        Button { MusicMacNavigator.shared.openAlbum(id: card.id) } label: {
            HStack(spacing: 16) {   // token-lint: allow cover to text
                let address = (card.images?.px300 ?? card.images?.px120).flatMap(URL.init(string:))
                Picture(url: address, width: MusicMacArtistMetric.newestCover, height: MusicMacArtistMetric.newestCover,
                        corner: 0, symbolText: "music.note.list", characterSize: 28)   // token-lint: allow glyph size in a cover
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                    Text("Neueste Veröffentlichung")
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.accent)
                    Text(verbatim: card.title)
                        .font(.swiftly(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.font).lineLimit(2)
                    if let line = card.line {
                        Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, MusicMacMetric.margin)
            .frame(maxWidth: MusicMacArtistMetric.readColumn + 2 * MusicMacMetric.margin, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// Loading: the band's shape, the name and the buttons, quiet.
private struct MusicMacArtistPlaceholder: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SwiftlySkeleton(corner: 0, fill: Theme.area)
                .frame(height: MusicMacArtistMetric.hero - MusicMacArtistMetric.nameOverHero)
            SwiftlySkeleton(corner: SwiftlyTokens.Radius.small, fill: Theme.area)
                .frame(width: 280, height: 40)   // token-lint: allow placeholder name
                .padding(.horizontal, MusicMacMetric.margin)
            SwiftlySkeleton(corner: SwiftlyTokens.Radius.small, fill: Theme.area)
                .frame(width: 180, height: 14)   // token-lint: allow placeholder facts
                .padding(.horizontal, MusicMacMetric.margin).padding(.top, 10)   // token-lint: allow name to facts
        }
        .accessibilityHidden(true)
    }
}

private struct MusicMacArtistError: View {
    let message: String
    let button: String
    let action: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {   // token-lint: allow title to button
            Text(verbatim: message).font(.swiftly(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.font)
            Button(action: action) {
                Text(verbatim: button)
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font)
                    .padding(.horizontal, 16).padding(.vertical, 8)   // token-lint: allow button inset
                    .background(Theme.area, in: Capsule())
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, MusicMacMetric.margin)
        .padding(.top, 80)   // token-lint: allow clear of the back button
    }
}
