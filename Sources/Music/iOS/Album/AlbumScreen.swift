import SwiftlyDesign
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Measures of draft 7's album page (`entwurf-7/album.png`, read from `gen.py` `album()`).
enum AlbumMetric {
    static let cover: CGFloat = 256          // token-lint: allow draft 7 album cover
    /// Cover side and corner of the album head (draft: 248, `radius.cover-big` 20).
    static let coverSide: CGFloat = 248      // token-lint: allow radius/size of the album cover, no token yet
    static let washHeight: CGFloat = 600     // token-lint: allow draft 7 wash
    static let coverCorner: CGFloat = 20     // token-lint: allow radius.cover-big, no token yet
    static let navHeight: CGFloat = 44       // token-lint: allow draft 7 nav row
    static let headGap: CGFloat = 20         // token-lint: allow draft 7 head gap
    static let headTop: CGFloat = 8          // token-lint: allow draft 7 head top
    static let textGap: CGFloat = 4          // token-lint: allow draft 7 title/artist/facts gap
    static let rowHeight: CGFloat = 44       // token-lint: allow draft 7 track row
    static let rowGap: CGFloat = 12          // token-lint: allow draft 7 track row gap
    /// Regular width (iPad): the head (cover, texts, buttons) is a column left of the track list.
    static let coverSideWide: CGFloat = 280     // token-lint: allow wide album cover, no token yet
    static let headColumnWide: CGFloat = 320    // token-lint: allow wide head column, cover plus the page's side air
    /// Narrowest track list that still reads well beside the head column; below head column plus this, the cover stands above the list.
    static let sideBySideListMin: CGFloat = 520   // token-lint: allow narrowest side-by-side track list, no token yet
    /// Container width from which the head column and the list stand side by side.
    static let sideBySideMinWidth: CGFloat = headColumnWide + sideBySideListMin
    /// Widest the side-by-side page grows: the head column plus a list at the read width.
    static let sideBySideMaxWidth: CGFloat = headColumnWide + Theme.readWidth
    /// Rows of the loading skeleton's track list.
    static let placeholderRows = 8   // token-lint: allow rows of the loading skeleton
    static let numberWidth: CGFloat = 28     // token-lint: allow track number column, fits three digits at the largest body step
}

/// **One album on `AlbumModel`** (draft 7: centred head, the cover's tint as a wash with grain, Abspielen and
/// Zufall in one shape, the track list with the playing song marked).
///
/// `AlbumScreen` is a thin drawer: `AlbumView.screen` decides loading / loaded / empty / error, the core words
/// every text. The model comes from the session once the page appears; its `observe()` runs for as long as the
/// page stands and follows the player's song, so the row of the song that plays carries the marker.
///
/// Feel (ui-gefuehl): rows press with the Player's `PressRow`, the wash fades in when the tint exists instead of
/// popping, the back arrow keeps the system swipe, nothing animates that the finger did not ask for.
struct AlbumScreen: View {
    let albumId: String
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var model: AlbumModel?
    @State private var scroll = DeepScroll()
    @State private var feeder = CoverTintFeeder.shared
    /// The "…" menu, the pages' shared one (`pageMenu`).
    @State private var menu = PageMenuState()
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    /// Width of the container (not the device): decides side by side or cover above the list.
    @State private var containerWidth: CGFloat = 0
    private var wide: Bool { Theme.isWide(sizeClass) }
    private var sideBySide: Bool { wide && containerWidth >= AlbumMetric.sideBySideMinWidth }

    var body: some View {
        #if DEBUG
        let view = WorstCase.album(model?.view)
        #else
        let view = model?.view
        #endif
        let head = view.flatMap(Self.head(of:))
        // Until the album has loaded, the tile that opened it knows the cover's tint and pictures: the wash stands in
        // the cover's colour from the first frame (`PageTintMemory`).
        let route = MusicRoute.album(id: albumId)
        let look = head == nil ? PageTintMemory.shared.look(for: route) : nil
        let _ = head.map { PageTintMemory.shared.remember(route, images: $0.cover, tintKey: $0.tintKey) }
        let tint = head?.tint ?? feeder.tint(for: head?.tintKey ?? look?.tintKey)
        let cover = head.map(\.cover) ?? look?.cover
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                VStack(spacing: 0) {
                    content(view, cover: cover)
                }
                // Regular width (iPad): the head and the list stand centred at the readable width, cover left of the list.
                .frame(maxWidth: sideBySide ? AlbumMetric.sideBySideMaxWidth : wide ? Theme.readWidth : .infinity)
                .frame(maxWidth: .infinity)
                .padding(.bottom, bottomClearance)
                .deepWash(scroll, fill: tint.map { Color(rgb: $0.headerTop) } ?? .clear) {
                    AlbumWash(tint: tint, cover: (cover?.px600 ?? cover?.px300).flatMap(URL.init(string:)))
                }
            }
            .pageBounce()
            .trackDeepScroll(scroll)
            .deepPageHeader(title: head?.title, scroll: scroll, back: back) {
                navButtons(head: head, model: model, favourite: head?.favourite ?? false)
            }
        }
        .environment(\.pageAccent, tint?.pageAccent)
        // A tint that arrives after the page fades the accent in instead of switching it.
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint?.pageAccent)   // token-lint: allow accent fade
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { containerWidth = $0 }
        .pageMenu(menu, spec: head.map(Self.menuSpec(head:))) { id in
            if let head, let model { run(id, head: head, model: model) }
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        #if DEBUG
        .onChange(of: Self.isLoaded(view)) { _, loaded in
            // Proof run: play once the tracks are there (`-MusicProofPlay all|shuffle`).
            guard loaded, let model, let how = MusicProof.play else { return }
            if how == "shuffle" { model.shuffle() } else { model.playAll() }
            played()
        }
        #endif
        .task(id: albumId) {
            let made = AppCore.shared.session.albumModel(albumId: albumId)
            model = made
            made.load()
            await made.observe()
        }
    }

    private static func head(of view: AlbumView) -> AlbumHead? {
        switch view.screen {
        case .loaded(let head, _), .empty(let head, _): head
        default: nil
        }
    }

    // MARK: Pieces

    @ViewBuilder
    private func navButtons(head: AlbumHead?, model: AlbumModel?, favourite: Bool) -> some View {
        if head != nil, let model {
            PageHeart(on: favourite) { model.toggleFavourite(.album) }
            PageMoreButton(menu: menu)
        }
    }

    // MARK: The "…" menu (the Player's menu box; the core runs every action)

    private static func menuSpec(head: AlbumHead) -> SwiftlyMenuLevelSpec {
        var rows: [SwiftlyMenuRowSpec] = [
            .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
            .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
            .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus"),
        ]
        if head.artistId != nil {
            rows.append(.action(id: "artist", label: String(localized: "Zum Künstler"), symbol: "person"))
        }
        rows.append(.divider)
        rows.append(.action(id: "favourite",
                            label: head.favourite ? String(localized: "Aus Favoriten entfernen") : String(localized: "Zu Favoriten"),
                            symbol: head.favourite ? "heart.fill" : "heart"))
        return SwiftlyMenuLevelSpec(id: "root", rows: rows)
    }

    private func run(_ id: String, head: AlbumHead, model: AlbumModel) {
        switch id {
        case "next": model.playNext()
        case "queue": model.addToQueue()
        case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.album(id: albumId))
        case "artist": if let artist = head.artistId { push(.artist(id: artist)) }
        case "favourite": model.toggleFavourite(.album)
        default: break
        }
    }

    @ViewBuilder
    private func content(_ view: AlbumView?, cover: ImageUrls?) -> some View {
        switch view?.screen {
        case nil, .loading:
            AlbumPlaceholder(wide: wide, sideBySide: sideBySide, cover: cover)
        case .loaded(let head, let rows):
            let headView = AlbumHeadView(head: head, view: view!, model: model!, wide: wide, onPlay: played)
            let list = AlbumTrackList(rows: rows, play: { index in
                model?.play(from: index)
                played()
            }, actions: { row in
                let index = Int(row.index)
                return SongActions(
                    next: { model?.songPlayNext(index) },
                    queue: { model?.songAddToQueue(index) },
                    mix: { model?.songMix(index) },
                    playlist: { AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.id])) },
                    heart: nil,   // the album page has no per-song heart intent (the track's heart is read-only here)
                    artist: row.artistId.map { id in { push(.artist(id: id)) } }   // no "Zum Album": this is the album
                )
            })
            // Wide container (iPad): the cover column left, the track list right. One layout container whose kind changes
            // (not two branches), so the views keep their identity and the scroll position when the width crosses the limit.
            stack {
                headView.frame(width: sideBySide ? AlbumMetric.headColumnWide : nil)
                list
            }
        case .empty(let head, let title):
            let headView = AlbumHeadView(head: head, view: view!, model: model!, showsButtons: false, wide: wide, onPlay: played)
            let line = PageMessage(title: title)
            stack {
                headView.frame(width: sideBySide ? AlbumMetric.headColumnWide : nil)
                line.frame(maxWidth: sideBySide ? .infinity : nil)
            }
        case .error(let message, let retryLabel):
            PageMessage(title: message, button: retryLabel, action: { model?.retry() })
        }
    }

    /// Side by side or stacked: the same container, only its layout changes.
    private func stack<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        let layout = sideBySide ? AnyLayout(HStackLayout(alignment: .top, spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
        return layout { content() }
    }

    /// An album started: the recently-heard rail on Start changes.
    private func played() { AppCore.shared.session.recentChanged() }
}

/// The wash under the status bar. With the cover's address it is the shared multi-colour mood mesh of the core
/// (`MoodReason`, the same part as the Player's detail pages): the cover's hues across the page, running out into
/// `Theme.reason` over a long smooth curve, so no band and no straight line. Without an address (or while the
/// tint is missing) it stays the two-tone gradient of the tint, dithered with the grain.
struct AlbumWash: View {
    let tint: CoverTint?
    var cover: URL?

    /// The head of the page above the run-out: the mesh's colour is full over this height.
    static let since: CGFloat = 320   // token-lint: allow album head height, wash mesh

    /// The wash is drawn over a clear layer that takes the page's size: the backdrop's own height (the cover image, the
    /// mood mesh) may exceed the screen, and as a sibling in the page's ZStack it would grow the stack and push the nav row
    /// and the list off the top.
    var body: some View {
        Color.clear
            .ignoresSafeArea(edges: .top)
            .overlay(alignment: .top) { wash }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    @ViewBuilder private var wash: some View {
        let top = tint.map { Color(rgb: $0.headerTop) } ?? .clear
        let deep = tint.map { Color(rgb: $0.deep) } ?? .clear
        // The shared page backdrop draws the title ground (the colour, running out into the page); the colour is the core's
        // cover mood, or the cover's two tones until the mesh is there.
        SwiftlyPageBackdrop(.movie, since: Self.since) {
            if let cover {
                // The cover's two tones lie under the mood mesh: the core knows them on the first frame, the mesh
                // needs the big picture first and cross-fades in over them, never in from the bare page.
                ZStack(alignment: .top) {
                    if tint != nil { twoTones(top: top, deep: deep) }
                    MoodReason(url: cover, since: Self.since)
                }
            } else {
                twoTones(top: top, deep: deep)
            }
        }
        .frame(maxWidth: .infinity)
        .ignoresSafeArea(edges: .top)
        .opacity(tint == nil && cover == nil ? 0 : 1)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint == nil)   // token-lint: allow tint arrives
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func twoTones(top: Color, deep: Color) -> some View {
        ZStack {
            // More cover colour: the two tones of the cover, eased stops (no band where the slope changes).
            LinearGradient(stops: [
                .init(color: top, location: 0),
                .init(color: top.mix(with: deep, by: 0.5), location: 0.32),   // token-lint: allow draft wash stop
                .init(color: deep.opacity(0.86), location: 0.58),             // token-lint: allow draft wash stop
                .init(color: deep.opacity(0.36), location: 0.8),              // token-lint: allow draft wash stop
                .init(color: deep.opacity(0), location: 1),
            ], startPoint: .top, endPoint: .bottom)
            GrainOverlay()
        }
        .frame(height: 720)   // token-lint: allow draft wash height
    }
}

/// Loading: the head's shape (cover, two lines, two buttons) and, side by side, the rows of the list; quiet. It follows the
/// loaded page's layout (cover size, head column beside the list).
struct AlbumPlaceholder: View {
    var wide = false
    var sideBySide = false
    /// The cover the tile that opened the page showed: it stands in the head while the page zooms out of that tile.
    var cover: ImageUrls?

    var body: some View {
        Group {
            if sideBySide {
                HStack(alignment: .top, spacing: 0) {
                    head.frame(width: AlbumMetric.headColumnWide)
                    VStack(spacing: AlbumMetric.rowGap) {
                        ForEach(0 ..< AlbumMetric.placeholderRows, id: \.self) { _ in
                            SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area)
                                .frame(height: AlbumMetric.rowHeight)
                        }
                    }
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.top, AlbumMetric.headTop)
                }
            } else {
                head
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Lädt"))
    }

    private var head: some View {
        let side = wide ? AlbumMetric.coverSideWide : AlbumMetric.coverSide
        return VStack(spacing: AlbumMetric.headGap) {
            if let cover {
                Picture(url: nil, width: side, height: side, corner: AlbumMetric.coverCorner, stand: cover.standIns,
                        symbolText: nil)
            } else {
                SwiftlySkeleton(corner: AlbumMetric.coverCorner, fill: Theme.area)
                    .frame(width: side, height: side)
            }
            SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area)
                .frame(width: 200, height: 24)   // token-lint: allow placeholder title
            SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area)
                .frame(height: CGFloat(SwiftlyDesignTokens.Touch.musicButtonHeight))
                .padding(.horizontal, Theme.edgeSpacing)
        }
        .padding(.top, AlbumMetric.headTop)
    }
}

extension AlbumScreen {
    fileprivate static func isLoaded(_ view: AlbumView?) -> Bool {
        if case .loaded = view?.screen { return true }
        return false
    }
}
