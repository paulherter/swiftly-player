import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// What a `TrackListScreen` shows: a playlist, Lieblingssongs (`nil`), or an instant mix.
enum TrackListSource: Hashable {
    case playlist(String?)
    case mix(MixSuggestionTarget)
    case artistTop(id: String, name: String)
}

extension TrackListSource {
    /// The page's route, under which `PageTintMemory` keeps its colour; none for an artist's Top-Songs.
    var route: MusicRoute? {
        switch self {
        case .playlist(let id?): .playlist(id: id)
        case .playlist(nil): .favourites
        case .mix(let target): .mix(target)
        case .artistTop: nil
        }
    }
}

/// **A playlist, Lieblingssongs or a mix on `TrackListModel`**: the album page's layout (centred head, the cover's tint as
/// a wash, Abspielen and Zufall, then the songs), built from the same parts (`PageHead`, `AlbumWash`, `SongRowView`).
/// The core decides loading / loaded / empty / error and words every text.
///
/// Feel (ui-gefuehl): rows press with `PressRow`, the wash fades in when the tint exists, the back arrow keeps the system
/// swipe, a long press on a row opens the heart toggle, a play tap only starts playback (no extra motion).
struct TrackListScreen: View {
    let source: TrackListSource
    let bottomClearance: CGFloat
    let back: () -> Void

    @State private var model: TrackListModel?
    @State private var scroll = DeepScroll()
    @State private var feeder = CoverTintFeeder.shared
    @State private var menu = PageMenuState()
    /// Edit mode of a playlist: the list fills the page with drag handles and minus buttons.
    @State private var editing = false
    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    private let edit = AppCore.shared.session.playlistEditModel()

    var body: some View {
        #if DEBUG
        let view = WorstCase.tracklist(model?.view)
        #else
        let view = model?.view
        #endif
        let head = view.flatMap(Self.head(of:))
        // Until the list has loaded, the tile that opened it (or this page's last visit) knows the cover's tint: the
        // wash stands in the cover's colour from the first frame (`PageTintMemory`).
        let route = source.route
        let look = head == nil ? route.flatMap { PageTintMemory.shared.look(for: $0) } : nil
        let _ = head.map { PageTintMemory.shared.remember(route, images: $0.cover, tintKey: $0.tintKey) }
        let tint = feeder.tint(for: head?.tintKey ?? look?.tintKey)
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            Group {
                if editing, let view, case .loaded(_, let rows) = view.screen {
                    editList(rows, view)
                        .transition(.opacity)
                } else {
                    ScrollView {
                        VStack(spacing: 0) { content(view, cover: look?.cover) }
                            // Regular width (iPad): head and songs stand centred at the read width.
                            .musicReadColumn(wide: Theme.isWide(sizeClass))
                            .padding(.bottom, bottomClearance)
                            .deepWash(scroll, fill: tint.map { Color(rgb: $0.headerTop) } ?? .clear) { PlaylistWash(tint: tint) }
                    }
                    .pageBounce()
                    .trackDeepScroll(scroll)
                    .transition(.opacity)
                }
            }
            .deepPageHeader(title: head?.title, scroll: scroll, back: back) {
                navButtons(head: head, view: view)
            }
            .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.2), value: editing)   // token-lint: allow edit mode swap
        }
        .environment(\.pageAccent, tint?.pageAccent)
        // A tint that arrives after the page fades the accent in instead of switching it.
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint?.pageAccent)   // token-lint: allow accent fade
        .pageMenu(menu, spec: view.flatMap { menuSpec($0) }) { id in run(id, view: view) }
        #if DEBUG
        .onChange(of: ProofSteps.shared.step) { _, step in
            if step == "menu" { menu.open() } else { menu.close() }
            editing = step == "edit"
        }
        #endif
        .onChange(of: view?.edit) { _, state in
            // The playlist is gone from the server: the page has nothing left to show.
            if state == .deleted { back() }
        }
        .onChange(of: view?.controls == nil) { _, readOnly in if readOnly { editing = false } }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task(id: source) {
            let session = AppCore.shared.session
            let made: TrackListModel
            switch source {
            case .playlist(let id): made = session.playlistModel(playlistId: id)
            case .mix(let target): made = session.mixModel(target: target)
            case .artistTop(let id, let name): made = session.artistTopModel(artistId: id, name: name)
            }
            model = made
            made.load()
            await made.observe()
        }
    }

    private static func head(of view: TrackListView) -> TrackListHead? {
        switch view.screen {
        case .loaded(let head, _), .empty(let head, _): head
        default: nil
        }
    }

    @ViewBuilder
    private func content(_ view: TrackListView?, cover: ImageUrls?) -> some View {
        switch view?.screen {
        case nil, .loading:
            AlbumPlaceholder(cover: cover)
        case .loaded(let head, let rows):
            headView(head, view!, showsButtons: true)
            songStack {
                let removable = view!.controls != nil
                ForEach(rows, id: \.rowKey) { row in
                    StableRow(row: row, extra: AnyHashable(RowExtra(removable: removable, proof: proofOpen(row)))) { row in
                        SongRowView(row: row, play: { model?.play(from: Int(row.index)); played() },
                                    actions: actions(row),
                                    remove: removeAct(row, view!),
                                    proofOpen: proofOpen(row))
                    }
                    .equatable()
                }
            }
            .padding(.top, 14)   // token-lint: allow head to list, 20 minus the row's own air
        case .empty(let head, let title):
            headView(head, view!, showsButtons: false)
            PageMessage(title: title)
        case .error(let message, let retryLabel):
            PageMessage(title: message, button: retryLabel, action: { model?.retry() })
        }
    }

    /// The song rows: a `LazyVStack`, so a 500-song playlist draws only the rows near the screen (the swipe row has no
    /// scroll view of its own, so lazily built rows are drawn like the first one).
    @ViewBuilder
    private func songStack<C: View>(@ViewBuilder _ rows: () -> C) -> some View {
        #if DEBUG
        let _ = FirstFrame.mark()
        #endif
        LazyVStack(spacing: 0) { rows() }
    }

    private func headView(_ head: TrackListHead, _ view: TrackListView, showsButtons: Bool) -> some View {
        PageHead(
            title: head.title, subtitle: head.caption, facts: head.facts, notice: view.notice,
            playLabel: showsButtons ? view.playLabel : nil, shuffleLabel: view.shuffleLabel,
            dismissNotice: { model?.dismissNotice() },
            play: { model?.playAll(); played() }, shuffle: { model?.shuffle(); played() }
        ) { TrackListCover(head: head) }
    }

    // MARK: Nav, menu, edit mode

    /// DEBUG proof only: the first row stands pulled open (`swipe-right` / `swipe-left`).
    /// What a row shows besides its record: whether it swipes left to remove, and the DEBUG proof pull.
    private struct RowExtra: Hashable {
        let removable: Bool
        let proof: SwipeSide?
    }

    private func proofOpen(_ row: SongRow) -> SwipeSide? {
        #if DEBUG
        guard row.index == 0 else { return nil }
        switch ProofSteps.shared.step {
        case "swipe-right": return .leading
        case "swipe-left": return .trailing
        default: return nil
        }
        #else
        return nil
        #endif
    }

    @ViewBuilder
    private func navButtons(head: TrackListHead?, view: TrackListView?) -> some View {
        Group {
            if editing {
                Button { editing = false } label: {
                    Text("Fertig")
                        .growing(Theme.labelControlStep)
                        .foregroundStyle(Theme.accent)
                        .padding(.horizontal, 12)   // token-lint: allow text button inside the 44 pt nav row
                        .frame(minHeight: 44)       // token-lint: allow hit target
                        .contentShape(Rectangle())
                }
                .buttonStyle(SwiftlyWashPressStyle(.dim))
            } else {
                if let model, let heart = head?.favourite {
                    PageHeart(on: heart, toggle: model.togglePlaylistHeart)
                }
                if head != nil, menuSpec(view) != nil { PageMoreButton(menu: menu) }
            }
        }
    }

    /// Zu Playlist hinzufügen for every playlist; Umbenennen, Bearbeiten and the delete only where the core gives controls.
    private func menuSpec(_ view: TrackListView?) -> SwiftlyMenuLevelSpec? {
        guard let view, case .playlist(let id?) = source else { return nil }
        _ = id
        var rows: [SwiftlyMenuRowSpec] = [.action(id: "add", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus")]
        if let controls = view.controls {
            rows.append(.divider)
            rows.append(.action(id: "rename", label: String(localized: "Umbenennen"), symbol: "pencil"))
            if case .loaded = view.screen {
                rows.append(.action(id: "edit", label: String(localized: "Bearbeiten"), symbol: "line.3.horizontal"))
            }
            rows.append(.divider)
            rows.append(.action(id: "delete", label: controls.deleteLabel, symbol: "trash", destructive: true))
        }
        return SwiftlyMenuLevelSpec(id: "root", rows: rows)
    }

    private func run(_ id: String, view: TrackListView?) {
        guard let model, case .playlist(let playlistId?) = source else { return }
        let controls = view?.controls
        switch id {
        case "add": edit.openAdd(.playlist(id: playlistId))
        case "rename":
            guard let controls else { return }
            edit.ask(title: controls.renameTitle, button: controls.renameButton, initial: controls.name) { model.renamePlaylist($0) }
        case "edit": editing = true
        case "delete":
            guard let controls else { return }
            edit.confirm(title: controls.deleteTitle, message: controls.deleteMessage, actionLabel: controls.deleteLabel) { model.deletePlaylist() }
        default: break
        }
    }

    /// The song's actions (menu and right swipe), the same shape every page builds.
    private func actions(_ row: SongRow) -> SongActions {
        let index = Int(row.index)
        return SongActions(
            next: { model?.playNext(at: index) },
            queue: { model?.addToQueue(at: index) },
            mix: { model?.songMix(at: index) },
            playlist: { edit.openAdd(.songs(ids: [row.id])) },
            heart: (row.favourite, { model?.toggleSongHeart(index) }),
            album: row.albumId.map { id in { push(.album(id: id)) } },
            artist: row.artistId.map { id in { push(.artist(id: id)) } }
        )
    }

    /// Swipe left on a row of an editable playlist: the song leaves it, a note offers the way back.
    private func removeAct(_ row: SongRow, _ view: TrackListView) -> SwipeAct? {
        guard let controls = view.controls, case .playlist = source else { return nil }
        return SwipeAct(symbol: "minus.circle", label: LocalizedStringKey(controls.removeLabel), color: Theme.error, destructive: true) {
            model?.removeSong(at: Int(row.index))
            edit.show(String(localized: "„\(row.title)“ entfernt"), actionLabel: String(localized: "Rückgängig")) {
                undoRemove(row)
            }
        }
    }

    /// The way back: the core puts the song to the place it was removed from. The remove is `Saving` until the server
    /// answered and the core refuses a second edit meanwhile, so the undo waits for the page to be idle (3 s at most).
    private func undoRemove(_ row: SongRow) {
        guard let model else { return }
        Task { @MainActor in
            for _ in 0 ..< 30 where model.view.edit == .saving { try? await Task.sleep(for: .milliseconds(100)) }
            model.restoreSong(at: Int(row.index), trackId: row.id)
        }
    }

    /// Edit mode: the system's drag handles and minus buttons on a plain list (the core keeps the order optimistic).
    private func editList(_ rows: [SongRow], _ view: TrackListView) -> some View {
        List {
            ForEach(rows, id: \.rowKey) { row in
                SongRowContent(row: row, showsDuration: false)
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
            }
            .onMove { from, before in
                guard let start = from.first else { return }
                model?.moveSong(from: start, to: before > start ? before - 1 : before)
            }
            .onDelete { offsets in
                // One removal per gesture; the next one waits for the core's `Saving`.
                if let at = offsets.first { model?.removeSong(at: at) }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .environment(\.editMode, .constant(.active))
        .contentMargins(.bottom, bottomClearance, for: .scrollContent)
        .musicReadColumn(wide: Theme.isWide(sizeClass))
    }

    /// A playlist was played: the recently-heard rail on Start changes (the core puts playlists, not mixes, into it).
    private func played() { AppCore.shared.session.recentChanged() }
}

/// The redesigned wash of a list page (element 09: the cover's two tones, the light `headerTop` on top running through
/// the darker `deep` into the page), with more of the cover's colour than `AlbumWash` and the same grain.
private struct PlaylistWash: View {
    let tint: CoverTint?

    var body: some View {
        let top = tint.map { Color(rgb: $0.headerTop) } ?? .clear
        let deep = tint.map { Color(rgb: $0.deep) } ?? .clear
        ZStack {
            LinearGradient(stops: [
                .init(color: top, location: 0),
                .init(color: top.opacity(0.8), location: 0.2),      // token-lint: allow redesign wash stop
                .init(color: deep.opacity(0.9), location: 0.5),     // token-lint: allow redesign wash stop
                .init(color: deep.opacity(0.45), location: 0.78),   // token-lint: allow redesign wash stop
                .init(color: deep.opacity(0), location: 1),
            ], startPoint: .top, endPoint: .bottom)
            GrainOverlay()
        }
        .frame(height: AlbumMetric.washHeight)
        .frame(maxWidth: .infinity)
        .ignoresSafeArea(edges: .top)
        .opacity(tint == nil ? 0 : 1)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: tint == nil)   // token-lint: allow tint arrives
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// The 256 pt cover of a list page: the list's own cover, else a 2 x 2 mosaic of its songs' covers (the core's
/// order, row by row), else for Lieblingssongs the accent square with a heart, else the quiet placeholder.
private struct TrackListCover: View {
    let head: TrackListHead

    var body: some View {
        let side = AlbumMetric.cover
        ZStack {
            if let url = (head.cover?.px1000 ?? head.cover?.px600 ?? head.cover?.px300).flatMap(URL.init(string:)) {
                let _ = CoverTintFeeder.shared.expect(url, key: head.tintKey)
                Picture(url: url, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 44)
            } else if head.mosaic.count >= 4 {
                let cell = side / 2
                VStack(spacing: 0) {
                    ForEach(0 ..< 2, id: \.self) { row in
                        HStack(spacing: 0) {
                            ForEach(0 ..< 2, id: \.self) { column in
                                CoverImage(urls: head.mosaic[row * 2 + column], tintKey: row + column == 0 ? head.tintKey : nil, side: cell)
                                    .frame(width: cell, height: cell)
                            }
                        }
                    }
                }
            } else if let single = head.mosaic.first {
                CoverImage(urls: single, tintKey: head.tintKey, side: side)
            } else if head.kind == .favourites {
                LinearGradient(colors: [Theme.accent, Theme.accentQuiet], startPoint: .top, endPoint: .bottom)
                Image(icon: "heart.fill", size: 64)   // token-lint: allow glyph of the Lieblingssongs cover
                    .font(Theme.glyphHero)
                    .foregroundStyle(Theme.font)
            } else {
                Picture(url: nil, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 44)
            }
        }
        .frame(width: side, height: side)
        .clipShape(RoundedRectangle(cornerRadius: AlbumMetric.coverCorner, style: .continuous))
        .pageCoverFinish()
        .accessibilityHidden(true)
    }
}

#if DEBUG
/// DEBUG: time from building the song list to the next screen refresh, printed once (`-MusicFake500` makes the list long).
@MainActor
enum FirstFrame {
    private static var done = false
    private static var start = 0.0
    private static var link: CADisplayLink?
    private static let target = Tick()

    static func mark() {
        guard !done else { return }
        done = true
        start = CACurrentMediaTime()
        let link = CADisplayLink(target: target, selector: #selector(Tick.fire))
        link.add(to: .main, forMode: .common)
        Self.link = link
    }

    @MainActor
    final class Tick: NSObject {
        @objc func fire() {
            let ms = (CACurrentMediaTime() - FirstFrame.start) * 1000
            FirstFrame.link?.invalidate()
            print("[music-ui] firstframe tracklist ms=\(Int(ms))"); fflush(stdout)
            SwipeLog.add("firstframe tracklist ms=\(Int(ms))")
        }
    }
}
#endif
