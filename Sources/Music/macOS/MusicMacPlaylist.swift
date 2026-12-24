import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **A playlist or Lieblingssongs on `TrackListModel` for the Mac:** the album's page frame and head (one shared part,
/// `MusicMacTrackPage` / `MusicMacPageHead`) with the playlist's data. `playlistId == nil` is Lieblingssongs.
struct MusicMacPlaylist: View {
    /// What the page lists: a playlist (`nil` = Lieblingssongs), an instant mix, or an artist's top songs.
    enum Source: Hashable {
        case playlist(String?)
        case mix(MixSuggestionTarget)
        case artistTop(id: String, name: String)
    }

    let source: Source
    let back: () -> Void
    var onOpenAlbum: (String) -> Void = { _ in }
    var onOpenArtist: (String) -> Void = { _ in }

    init(playlistId: String?, back: @escaping () -> Void, onOpenAlbum: @escaping (String) -> Void = { _ in },
         onOpenArtist: @escaping (String) -> Void = { _ in }) {
        self.init(source: .playlist(playlistId), back: back, onOpenAlbum: onOpenAlbum, onOpenArtist: onOpenArtist)
    }
    init(source: Source, back: @escaping () -> Void, onOpenAlbum: @escaping (String) -> Void = { _ in },
         onOpenArtist: @escaping (String) -> Void = { _ in }) {
        self.source = source; self.back = back; self.onOpenAlbum = onOpenAlbum; self.onOpenArtist = onOpenArtist
    }

    @State private var model: TrackListModel?

    var body: some View {
        MusicMacTrackPage(identifier: identifier, state: state, back: back,
                          play: { model?.play(from: $0.index); played() }, cover: cover,
                          menuRows: menuRows, run: run,
                          move: editable ? { model?.moveSong(from: $0, to: $1) } : nil,
                          remove: editable ? { removeRow(index: $0.index, id: $0.trackId, title: $0.title) } : nil)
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
            // The playlist is gone from the server: the page has nothing left to show.
            .onChange(of: model?.view.edit) { _, edit in if edit == .deleted { back() } }
    }

    /// The core gives edit controls only for a playlist you may change (never Lieblingssongs, mixes, others' lists).
    private var editable: Bool {
        guard case .playlist(let id?) = source, id.isEmpty == false else { return false }
        return model?.view.controls != nil
    }

    private let edit = AppCore.shared.session.playlistEditModel()

    /// The song leaves the playlist; a note offers the way back (as on the phone).
    private func removeRow(index: Int, id: String, title: String) {
        model?.removeSong(at: index)
        edit.show(String(localized: "„\(title)“ entfernt"), actionLabel: String(localized: "Rückgängig")) {
            guard let model else { return }
            Task { @MainActor in
                for _ in 0 ..< 30 where model.view.edit == .saving { try? await Task.sleep(for: .milliseconds(100)) }
                model.restoreSong(at: index, trackId: id)
            }
        }
    }

    /// Bearbeiten (the name), Zu Playlist hinzufügen and the delete, in the head's menu.
    private var headMenu: [SwiftlyMenuRowSpec] {
        guard case .playlist(let id?) = source, let controls = model?.view.controls else { return [] }
        _ = id
        return [.action(id: "rename", label: String(localized: "Bearbeiten"), symbol: "pencil"),
                .action(id: "add", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus"),
                .divider,
                .action(id: "delete", label: controls.deleteLabel, symbol: "trash", destructive: true)]
    }

    private func runHead(_ rowId: String) {
        guard let model, case .playlist(let playlistId?) = source, let controls = model.view.controls else { return }
        switch rowId {
        case "rename": edit.ask(title: controls.renameTitle, button: controls.renameButton, initial: controls.name) { model.renamePlaylist($0) }
        case "add": edit.openAdd(.playlist(id: playlistId))
        case "delete": edit.confirm(title: controls.deleteTitle, message: controls.deleteMessage, actionLabel: controls.deleteLabel) { model.deletePlaylist() }
        default: break
        }
    }

    private var identifier: String {
        switch source {
        case .playlist(nil): "music-favourites"
        case .playlist: "music-playlist"
        case .mix: "music-mix"
        case .artistTop: "music-artist-top"
        }
    }

    /// The cover the wash takes its colours from (the list's own cover; none for a mosaic or Lieblingssongs).
    private var cover: URL? {
        let head: TrackListHead?
        switch WorstCase.tracklist(model?.view)?.screen {
        case .loaded(let loaded, _)?: head = loaded
        case .empty(let loaded, _)?: head = loaded
        default: head = nil
        }
        return (head?.cover?.px600 ?? head?.cover?.px300).flatMap(URL.init(string:))
    }

    private var state: MusicMacTrackPageState<MusicMacPageHead<MusicMacPlaylistCover>> {
        guard let view = WorstCase.tracklist(model?.view) else { return .loading }
        switch view.screen {
        case .loading: return .loading
        case .loaded(let head, let rows):
            return .loaded(head: headView(head, view: view, showsButtons: true), tracks: rows.map(MusicMacTrack.init))
        case .empty(let head, let title):
            return .empty(head: headView(head, view: view, showsButtons: false), text: title)
        case .error(let message, let retryLabel):
            return .error(message: message, retryLabel: retryLabel, retry: { model?.retry() })
        }
    }

    private func headView(_ head: TrackListHead, view: TrackListView, showsButtons: Bool) -> MusicMacPageHead<MusicMacPlaylistCover> {
        MusicMacPageHead(
            title: head.title, line: head.caption, facts: head.facts, notice: view.notice,
            dismissNotice: { model?.dismissNotice() },
            buttons: showsButtons ? (view.playLabel, view.shuffleLabel) : nil,
            play: { model?.playAll(); played() }, shuffle: { model?.shuffle(); played() },
            menu: headMenu, runMenu: runHead
        ) { MusicMacPlaylistCover(head: head) }
    }

    private func menuRows(_ row: MusicMacTrack) -> [SwiftlyMenuRowSpec] {
        [.action(id: "heart", label: String(localized: "Favorit"), symbol: row.favourite ? "heart.fill" : "heart"),
         .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
         .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
         .action(id: "mix", label: String(localized: "Mix zu diesem Song"), symbol: "sparkles"),
         .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus")]
            + (editable ? [.action(id: "remove", label: model?.view.controls?.removeLabel ?? String(localized: "Aus Playlist entfernen"),
                                   symbol: "minus.circle", destructive: true)] : [])
    }

    private func run(_ id: String, row: MusicMacTrack) {
        switch id {
        case "heart": model?.toggleSongHeart(row.index)
        case "next": model?.playNext(at: row.index)
        case "queue": model?.addToQueue(at: row.index)
        case "mix": model?.songMix(at: row.index)
        case "remove": removeRow(index: row.index, id: row.trackId, title: row.title)
        case "playlist": AppCore.shared.session.playlistEditModel().openAdd(.songs(ids: [row.trackId]))
        case "album": if let id = row.albumId { onOpenAlbum(id) }
        case "artist": if let id = row.artistId { onOpenArtist(id) }
        default: break
        }
    }

    /// A playlist started: the recently-heard rail on Start changes.
    private func played() { AppCore.shared.session.recentChanged() }
}

/// The list's own cover, else a 2 x 2 mosaic of its songs' covers, else for Lieblingssongs the accent square with a
/// heart, else the quiet placeholder (the phone's `TrackListCover`).
private struct MusicMacPlaylistCover: View {
    let head: TrackListHead

    var body: some View {
        let side = MusicMacAlbumMetric.cover
        ZStack {
            if let url = (head.cover?.px1000 ?? head.cover?.px600 ?? head.cover?.px300).flatMap(URL.init(string:)) {
                Picture(url: url, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 44)
            } else if head.mosaic.count >= 4 {
                let cell = side / 2
                VStack(spacing: 0) {
                    ForEach(0 ..< 2, id: \.self) { row in
                        HStack(spacing: 0) {
                            ForEach(0 ..< 2, id: \.self) { column in
                                MusicMacCover(urls: head.mosaic[row * 2 + column], side: cell)
                            }
                        }
                    }
                }
            } else if let single = head.mosaic.first {
                MusicMacCover(urls: single, side: side)
            } else if head.kind == .favourites {
                LinearGradient(colors: [Theme.accent, Theme.accentQuiet], startPoint: .top, endPoint: .bottom)
                Image(icon: "heart.fill", size: MusicMacAlbumMetric.favouritesGlyph)
                    .font(.system(size: MusicMacAlbumMetric.favouritesGlyph))
                    .foregroundStyle(Theme.font)
            } else {
                Picture(url: nil, width: side, height: side, corner: 0, symbolText: "music.note.list", characterSize: 44)
            }
        }
        .frame(width: side, height: side)
    }
}

/// **Geladen on `DownloadedModel` for the Mac:** the albums and playlists that are on the device, one row each, a click
/// opens the page (the shared list rows are the Bibliothek's).
struct MusicMacDownloaded: View {
    let back: () -> Void
    @State private var model: DownloadedModel?

    var body: some View {
        let view = model?.view
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let view {
                        Text(verbatim: view.title).swiftlyText(SwiftlyTokens.TypeScale.titleLarge).foregroundStyle(Theme.font).lineLimit(3)
                            .padding(.horizontal, MusicMacMetric.margin).padding(.bottom, 4)   // token-lint: allow title to line
                            .accessibilityAddTraits(.isHeader)
                        if case .loaded = view.screen {
                            Text(verbatim: [view.songs, ByteCountFormatter.string(fromByteCount: Int64(clamping: view.usedBytes), countStyle: .file)].joined(separator: " · "))
                                .font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet)
                                .padding(.horizontal, MusicMacMetric.margin)
                            if view.sortChoices.count > 1 { sortMenu(view) }
                        }
                        Color.clear.frame(height: 12)   // token-lint: allow title block to rows
                        rows(view)
                    }
                }
                .padding(.top, MusicMacMetric.top + 36)   // token-lint: allow below the back button
                .padding(.bottom, MusicMacMetric.margin)
            }
            .scrollBounceBehavior(.basedOnSize)
            MusicMacBackButton(back: back, identifier: "music-downloaded-back")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.reason)
        .accessibilityIdentifier("music-downloaded")
        .task {
            let made = AppCore.shared.session.downloadedModel()
            model = made
            made.load()
            await made.observe()
        }
    }

    private func sortMenu(_ view: DownloadedView) -> some View {
        Menu {
            ForEach(Array(view.sortChoices.enumerated()), id: \.offset) { _, choice in
                Button { model?.setSort(choice.sort) } label: {
                    if choice.selected { Label(choice.label, systemImage: "checkmark") } else { Text(verbatim: choice.label) }
                }
            }
        } label: {
            HStack(spacing: 5) {   // token-lint: allow sort label gap, as Bibliothek
                Text(verbatim: view.sortChoices.first(where: \.selected)?.label ?? "").font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                Image(icon: "chevron.up.chevron.down", size: 11)   // token-lint: allow sort caret
            }
            .foregroundStyle(Theme.fontQuiet)
        }
        .menuStyle(.button).buttonStyle(.plain).fixedSize()
        .padding(.horizontal, MusicMacMetric.margin).padding(.top, 8)   // token-lint: allow line to sort
        .accessibilityIdentifier("downloaded-sort")
    }

    @ViewBuilder private func rows(_ view: DownloadedView) -> some View {
        switch view.screen {
        case .loading: EmptyView()
        case .loaded(let rows):
            LazyVStack(spacing: 0) {
                ForEach(rows, id: \.key) { row in
                    MusicMacEntityLine(row: row) {
                        switch row.kind {
                        case .album: MusicMacNavigator.shared.openAlbum(id: row.id)
                        case .playlist: MusicMacNavigator.shared.openPlaylist(id: row.id)
                        case .artist: MusicMacNavigator.shared.openArtist(id: row.id)
                        case .song: break
                        }
                    }
                }
            }
            .padding(.horizontal, MusicMacMetric.margin - MusicMacLibraryMetric.hoverInset)
        case .empty(let title, let text):
            MusicMacStartMessage(title: title, line: text, button: nil, action: {})
        }
    }
}

/// One click-to-open line: cover, title, quiet line, hover tint.
struct MusicMacEntityLine: View {
    let row: EntityRow
    let open: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: open) {
            HStack(spacing: 12) {   // token-lint: allow cover to title
                MusicMacCover(urls: row.images, side: MusicMacLibraryMetric.rowCover)
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                    Text(verbatim: row.title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                    if let line = row.line {
                        Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, MusicMacLibraryMetric.hoverInset)
            .frame(height: MusicMacLibraryMetric.rowHeight)
            .background(hovering ? Theme.area : .clear, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .pointerStyle(.link)
        .onHover { hovering = $0 }
        .accessibilityLabel(Text(verbatim: [row.title, row.line].compactMap { $0 }.joined(separator: ", ")))
    }
}
