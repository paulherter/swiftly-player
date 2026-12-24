import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **One artist on `ArtistModel`** (draft 8 `Künstler`): the photo runs the full width under the status bar and fades
/// into the tint taken from it (`tint/deep`), name and facts sit on the fade, Abspielen (Top-Songs) and Zufall (every song)
/// follow, then Top-Songs, Alben and Singles. A 55 % black scrim over the first 30 % of the photo keeps the back arrow and
/// the heart readable on a light picture.
///
/// Feel (ui-gefuehl): the photo scrolls away with the page and the nav row takes the page colour once it left, rows press
/// with `PressRow`, the tint fades in when it exists instead of popping, the back swipe stays.
struct ArtistScreen: View {
    let artistId: String
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var model: ArtistModel?
    @State private var scroll = DeepScroll()
    @State private var feeder = CoverTintFeeder.shared
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        #if DEBUG
        let view = WorstCase.artist(model?.view)
        #else
        let view = model?.view
        #endif
        GeometryReader { proxy in
            // The photo runs the full width; its height is square on the phone and the hero band on the iPad.
            let width = proxy.size.width
            let photo = ArtistMetric.photoHeight(width: width, height: proxy.size.height, wide: wide)
            ZStack(alignment: .top) {
                Theme.reason.ignoresSafeArea()
                ScrollViewReader { reader in
                    ScrollView {
                        content(view, width: width, photo: photo)
                            .padding(.bottom, bottomClearance)
                    }
                    .pageBounce()
                    .ignoresSafeArea(edges: .top)
                    .trackDeepScroll(scroll, reach: photo - ArtistMetric.navBelowPhoto + DeepScroll.headerReach)
                    #if DEBUG
                    // Proof run: `-MusicProofScroll 1` brings the album rail into view.
                    .task(id: view.map { "\($0.topSongsTitle)\(Self.head(of: $0) != nil)" }) {
                        guard UserDefaults.standard.string(forKey: "MusicProofScroll") != nil, Self.head(of: view) != nil else { return }
                        try? await Task.sleep(for: .seconds(3))
                        reader.scrollTo(HolenProof.scene == "artist" ? "holen-missing" : (view?.albumsTitle ?? ""), anchor: HolenProof.scene == "artist" ? .top : .center)
                    }
                    #endif
                }
                nav(view, photo: photo)
            }
            .environment(\.pageAccent, Self.head(of: view).flatMap { feeder.tint(for: $0.tintKey)?.pageAccent })
            // A tint that arrives after the page fades the accent in instead of switching it.
            .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25),   // token-lint: allow accent fade
                       value: Self.head(of: view).flatMap { feeder.tint(for: $0.tintKey)?.pageAccent })
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task(id: artistId) {
            let made = AppCore.shared.session.artistModel(artistId: artistId)
            model = made
            made.load()
            await made.observe()
        }
    }

    // MARK: Pieces

    private func nav(_ view: ArtistView?, photo: CGFloat) -> some View {
        // The photo runs under the bar; the glass and the small name come up once the photo has left it.
        return DeepScrolled(scroll: scroll) { y in
            DeepPageHeader(title: Self.head(of: view)?.name, scrolled: max(y - (photo - ArtistMetric.navBelowPhoto), 0), back: back) {
                if let model, let heart = Self.head(of: view)?.favourite {
                    PageHeart(on: heart, toggle: model.toggleArtistHeart)
                }
            }
        }
    }

    /// The newest release among albums and singles: the year the core puts in the card's line (the first one wins a tie).
    private static func newest(_ cards: [AlbumCard]) -> AlbumCard? {
        func year(_ card: AlbumCard) -> Int {
            card.line.flatMap { $0.split(whereSeparator: { !$0.isNumber }).compactMap { Int($0) }.first { $0 >= 1900 && $0 <= 2100 } } ?? 0
        }
        return cards.enumerated().max { (year($0.element), -$0.offset) < (year($1.element), -$1.offset) }?.element
    }

    private static func head(of view: ArtistView?) -> ArtistHead? {
        if case .loaded(let head, _, _, _, _) = view?.screen { return head }
        return nil
    }

    @ViewBuilder
    private func content(_ view: ArtistView?, width: CGFloat, photo: CGFloat) -> some View {
        switch view?.screen {
        case nil, .loading:
            // The tile that opened the artist knows the photo's tint: the wash stands in it from the first frame.
            let look = PageTintMemory.shared.look(for: .artist(id: artistId))
            ArtistPlaceholder(photo: photo, wide: wide)
                .background(alignment: .top) {
                    AlbumWash(tint: feeder.tint(for: look?.tintKey)).frame(height: photo + ArtistMetric.tintHeight)
                }
        case .loaded(let head, let topSongs, let albums, let singles, let missing):
            #if DEBUG
            let missing = HolenProof.patched(missing)
            #endif
            let _ = PageTintMemory.shared.remember(.artist(id: artistId), images: head.photo, tintKey: head.tintKey)
            let tint = feeder.tint(for: head.tintKey)
            let isEmpty = topSongs.isEmpty && albums.isEmpty && singles.isEmpty
            VStack(spacing: 0) {
                Color.clear.frame(height: photo - ArtistMetric.titleOverPhoto)
                headBlock(head, view!, width: width, empty: isEmpty).musicReadColumn(wide: wide)
                if isEmpty { PageMessage(title: String(localized: "Noch keine Musik von diesem Künstler")).padding(.top, ArtistMetric.sectionGap) }
                if let newest = Self.newest(albums + singles) { NewestRelease(card: newest).padding(.top, ArtistMetric.sectionGap).musicReadColumn(wide: wide) }
                if !topSongs.isEmpty {
                    VStack(spacing: 0) {
                    PageHeading(title: view!.topSongsTitle, all: topSongs.count >= 5 ? { push(.artistTop(id: artistId, name: head.name)) } : nil)   // token-lint: allow the list pays off from five rows
                        .padding(.top, ArtistMetric.sectionGap)
                    LazyVStack(spacing: 0) {
                        ForEach(topSongs, id: \.rowKey) { row in
                            StableRow(row: row) { row in
                                SongRowView(row: row, play: { model?.play(from: Int(row.index)); played() }, actions: songActions(row))
                            }
                            .equatable()
                        }
                    }
                    .padding(.top, 6)   // token-lint: allow draft 8 heading to rows
                    }
                    .musicReadColumn(wide: wide)
                }
                albumRail(view!.albumsTitle, albums, all: albums.count > 3 ? { push(.artistAlbums(id: artistId)) } : nil)   // token-lint: allow as the rails of Start
                albumRail(view!.singlesTitle, singles)
                if dropped.connected, !missing.isEmpty { missingSection(view!, missing).musicReadColumn(wide: wide) }
            }
            .frame(maxWidth: .infinity)
            .background(alignment: .top) { backdrop(head, tint: tint, width: width, photo: photo) }
        case .error(let message, let retryLabel):
            PageMessage(title: message, button: retryLabel, action: { model?.retry() })
                .padding(.top, 60)   // token-lint: allow clear of the nav row
        }
    }

    /// The top song's actions (menu and right swipe); the core takes `SongRow.index`.
    private func songActions(_ row: SongRow) -> SongActions {
        let index = Int(row.index)
        return SongActions(
            next: { model?.songPlayNext(index) },
            queue: { model?.songAddToQueue(index) },
            mix: { model?.songMix(index) },
            playlist: { AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id])) },
            heart: (row.favourite, { model?.toggleSongHeart(index) }),
            album: row.albumId.map { id in { push(.album(id: id)) } },
            artist: row.artistId.map { id in { push(.artist(id: id)) } }
        )
    }

    private func headBlock(_ head: ArtistHead, _ view: ArtistView, width: CGFloat, empty: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(verbatim: head.name)
                .font(.appScaled(size: CGFloat(SwiftlyDesignTokens.Touch.textTitleLargeSize), weight: .bold, relativeTo: .largeTitle))   // Theme.titleLarge, scaled
                .tracking(Theme.lockTitle)
                .foregroundStyle(Theme.font)
                .lineLimit(2)
                .minimumScaleFactor(0.7)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: ([head.facts] + Array(head.genres.prefix(2))).joined(separator: " · "))
                .growing(Theme.captionDefaultStep)
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(1)
                .padding(.top, 2)   // token-lint: allow draft 8 title to meta
            if let notice = view.notice {
                Button { model?.dismissNotice() } label: {
                    Text(verbatim: notice).growing(Theme.captionDefaultStep).foregroundStyle(Theme.fontQuiet).multilineTextAlignment(.leading)
                }
                .buttonStyle(SwiftlyWashPressStyle(.dim))
                .padding(.top, 8)   // token-lint: allow notice under the meta
            }
            if !empty {
                PageButtons(playLabel: view.playLabel, shuffleLabel: view.shuffleLabel,
                            play: { model?.playTop(); played() }, shuffle: { model?.shuffle(); played() })
                    .padding(.top, 20)   // token-lint: allow draft 8 meta to buttons
            }
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func albumRail(_ title: String, _ cards: [AlbumCard], all: (() -> Void)? = nil) -> some View {
        if !cards.isEmpty {
            PageHeading(title: title, all: all, inset: Theme.margin(wide: wide))
                .padding(.top, ArtistMetric.sectionGap)
                .id(title)
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(cards, id: \.rowKey) { card in
                        StableRow(row: card, extra: AnyHashable(wide)) { card in
                            AlbumCardTile(card: card, side: StartMetric.largeSide(wide: wide))
                        }
                        .equatable()
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .padding(.top, 12)   // token-lint: allow draft 8 heading to rail
        }
    }

    /// Holen: what the artist released that the library lacks ("Fehlt noch"), with "Alle holen".
    private func missingSection(_ view: ArtistView, _ missing: [MissingRelease]) -> some View {
        VStack(spacing: 0) {
            Color.clear.frame(height: 0).id("holen-missing")
            HolenHeading(title: view.missingTitle, pill: view.getAllLabel) { model?.getAllMissing() }
                .padding(.top, ArtistMetric.sectionGap)
            LazyVStack(spacing: 0) {
                ForEach(missing, id: \.key) { release in
                    HolenRow(key: release.key, title: release.title, line: Self.releaseLine(release), imageUrl: release.imageUrl) {
                        if case .inLibrary(let id?) = dropped.state(of: release.key) { push(.album(id: id)) } else { push(.outsideAlbum(key: release.key)) }
                    }
                }
            }
            .padding(.top, 6)   // token-lint: allow draft 8 heading to rows
        }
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

    /// The photo, the fade into the tint and the tint running out under the head (draft 8 `kuenstler()`).
    private func backdrop(_ head: ArtistHead, tint: CoverTint?, width: CGFloat, photo: CGFloat) -> some View {
        let address = (head.hero?.px1200 ?? head.hero?.px1000 ?? head.photo?.px1000 ?? head.photo?.px600 ?? head.photo?.px300)
            .flatMap(URL.init(string:))
        let _ = CoverTintFeeder.shared.expect(address, key: head.tintKey)
        // The ground is the same cover-colour wash as the album page (`AlbumWash`: the core's mood mesh, two tones until it
        // is there); the photo fades out into it.
        return ZStack(alignment: .top) {
            AlbumWash(tint: tint, cover: address)
                .frame(height: photo + ArtistMetric.tintHeight)
            Picture(url: address, width: width, height: photo, corner: 0, symbolText: "person.fill", characterSize: 64)
                .overlay {
                    LinearGradient(stops: [
                        .init(color: .black.opacity(0.4), location: 0),   // token-lint: allow draft 8 artist scrim
                        .init(color: .black.opacity(0), location: 0.3),    // token-lint: allow draft 8 artist scrim
                    ], startPoint: .top, endPoint: .bottom)
                }
                .mask {
                    LinearGradient(stops: [
                        .init(color: .black, location: 0.5),   // token-lint: allow draft 8 fade
                        .init(color: .clear, location: 1),
                    ], startPoint: .top, endPoint: .bottom)
                }
            GrainOverlay()
                .frame(height: photo + ArtistMetric.tintHeight)
                .allowsHitTesting(false)
        }
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint == nil)   // token-lint: allow tint arrives
        .accessibilityHidden(true)
    }

    private func played() { AppCore.shared.session.recentChanged() }
}

/// The newest release as one wide card under the buttons: cover, a small label, title and line; a tap opens it.
private struct NewestRelease: View {
    let card: AlbumCard
    @Environment(\.pageAccent) private var pageAccent
    @Environment(\.musicPush) private var push

    var body: some View {
        Button { AlbumOpen.open(id: card.id, trackCount: card.trackCount, push: push) } label: {
            HStack(spacing: 14) {   // token-lint: allow cover to text, wide card
                CoverImage(urls: card.images, tintKey: card.tintKey, side: ArtistMetric.newestCover)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
                    .musicZoomSource(.album(id: card.id), row: "artist-newest", images: card.images, tintKey: card.tintKey)
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                    Text("Neueste Veröffentlichung")
                        .growing(13, .semibold)   // token-lint: allow small label of the card
                        .foregroundStyle(pageAccent ?? Theme.accent)
                        .lineLimit(1)
                    Text(verbatim: card.title).growing(17, .semibold).foregroundStyle(Theme.font).lineLimit(2)   // token-lint: allow card title
                    if let line = card.line {
                        Text(verbatim: line).growing(13).foregroundStyle(Theme.fontQuiet).lineLimit(2)   // token-lint: allow card line
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [String(localized: "Neueste Veröffentlichung"), card.title, card.line].compactMap { $0 }.joined(separator: ", ")))
    }
}

enum ArtistMetric {
    /// The photo's height: square on the phone, the Player's iPad hero band on a regular width.
    /// A short window (iPad landscape split, Stage Manager) keeps room for the name and the buttons: the photo takes at
    /// most `photoMaxShare` of the page's height. A phone in portrait never reaches it (393 square on 852).
    static func photoHeight(width: CGFloat, height: CGFloat, wide: Bool) -> CGFloat {
        let natural = wide ? Theme.heroHeightWide : width
        guard height > 0 else { return natural }
        return max(min(natural, height * photoMaxShare), titleOverPhoto + navBelowPhoto / 2)
    }
    static let photoMaxShare: CGFloat = 0.6     // token-lint: allow share of a short window the artist photo may take
    /// How far above the photo's lower edge the scrolling header takes the page colour.
    static let navBelowPhoto: CGFloat = 200     // token-lint: allow the bar's height plus the fade
    static let newestCover: CGFloat = 96        // token-lint: allow wide card of the newest release
    /// How far the name starts above the photo's lower edge (draft 8: photo 393, title at 311).
    static let titleOverPhoto: CGFloat = 82     // token-lint: allow draft 8 head over the photo
    static let tintHeight: CGFloat = 459        // token-lint: allow draft 8 tint under the photo
    static let sectionGap: CGFloat = 26         // token-lint: allow draft 8 section gap (28 / 22 minus the heading's own air)
}

/// Loading: the photo's shape, the name and two buttons, quiet.
private struct ArtistPlaceholder: View {
    let photo: CGFloat
    let wide: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SwiftlySkeleton(corner: 0, fill: Theme.area).frame(height: photo - ArtistMetric.titleOverPhoto)
            VStack(alignment: .leading, spacing: 0) {
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(width: 220, height: 30).padding(.horizontal, Theme.edgeSpacing)   // token-lint: allow placeholder name
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area).frame(width: 140, height: 12).padding(.horizontal, Theme.edgeSpacing).padding(.top, 8)   // token-lint: allow placeholder meta
                SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area)
                    .frame(height: CGFloat(SwiftlyDesignTokens.Touch.musicButtonHeight))
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.top, 20)   // token-lint: allow placeholder buttons
            }
            .musicReadColumn(wide: wide)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "…"))
    }
}
