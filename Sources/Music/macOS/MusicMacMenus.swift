import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **The right-click menus that more than one Mac page uses**, once: the album menu (tiles and the album head), the
/// playlist menu (tiles). Every word is the phone's; every action is a core call.
@MainActor
enum MusicMacMenus {
    // MARK: Album

    /// The album menu: Abspielen, Zufällig, Als Nächstes, Zur Warteschlange, Favorit, Playlist, Zum Künstler. `favourite` is known on the album page
    /// only; a tile does not know it before the album is loaded, so it shows the plain heart.
    static func albumRows(favourite: Bool? = nil) -> [SwiftlyMenuRowSpec] {
        [.action(id: "play", label: String(localized: "Abspielen"), symbol: "play"),
         .action(id: "shuffle", label: String(localized: "Zufällig"), symbol: "shuffle"),
         .action(id: "next", label: String(localized: "Als Nächstes"), symbol: "forward.end"),
         .action(id: "queue", label: String(localized: "Zur Warteschlange"), symbol: "music.note.list"),
         .action(id: "favourite",
                 label: favourite == true ? String(localized: "Aus Favoriten entfernen") : String(localized: "Zu Favoriten"),
                 symbol: favourite == true ? "heart.fill" : "heart"),
         .action(id: "playlist", label: String(localized: "Zu Playlist hinzufügen"), symbol: "plus"),
         .action(id: "artist", label: String(localized: "Zum Künstler"), symbol: "person")]
    }

    /// Runs one album entry: the core's album model is made for the album, loaded, and then asked once.
    static func runAlbum(_ id: String, albumId: String) {
        if id == "playlist" {
            AppCore.shared.session.playlistEditModel().openAdd(.album(id: albumId))
            return
        }
        Task { @MainActor in
            let session = AppCore.shared.session
            let model = session.albumModel(albumId: albumId)
            model.load()
            let loop = Task { await model.observe() }
            defer { loop.cancel() }
            guard let head = await settled(model) else { return }
            switch id {
            case "play": model.playAll(); session.recentChanged()
            case "shuffle": model.shuffle(); session.recentChanged()
            case "next": model.playNext()
            case "queue": model.addToQueue()
            case "favourite": model.toggleFavourite(.album)
            case "artist": if let artist = head.artistId { MusicMacNavigator.shared.openArtist(id: artist) }
            default: break
            }
        }
    }

    /// Waits (on the model's own change, no polling) until the album is there; `nil` when it cannot be loaded.
    private static func settled(_ model: AlbumModel) async -> AlbumHead? {
        while !Task.isCancelled {
            switch model.view.screen {
            case .loaded(let head, _), .empty(let head, _): return head
            case .error: return nil
            case .loading: break
            }
            await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
                withObservationTracking { _ = model.view } onChange: { done.resume() }
            }
        }
        return nil
    }

    // MARK: Playlist

    static var playlistRows: [SwiftlyMenuRowSpec] {
        [.action(id: "rename", label: String(localized: "Umbenennen"), symbol: "pencil"),
         .action(id: "delete", label: String(localized: "Playlist löschen"), symbol: "trash", destructive: true)]
    }

    /// Umbenennen asks for the name; Löschen asks the core, which words the "are you sure" (the edit host draws both).
    static func runPlaylist(_ id: String, playlistId: String, name: String) {
        let edit = AppCore.shared.session.playlistEditModel()
        if id == "rename" {
            edit.ask(title: String(localized: "Umbenennen"), button: String(localized: "Sichern"), initial: name) {
                edit.rename(playlistId, name: $0)
            }
        } else if id == "delete" {
            edit.askDelete(playlistId, name: name)
        }
    }
}

extension View {
    /// The album menu (right click) on a tile or head of the album `albumId`; `nil` adds nothing.
    @ViewBuilder func musicMacAlbumMenu(_ albumId: String?, favourite: Bool? = nil) -> some View {
        if let albumId {
            swiftlyPressMenu(shape: .tile, rows: { MusicMacMenus.albumRows(favourite: favourite) },
                             run: { MusicMacMenus.runAlbum($0, albumId: albumId) })
        } else { self }
    }

    /// Umbenennen / Playlist löschen (right click) on a playlist tile; `nil` adds nothing.
    @ViewBuilder func musicMacPlaylistMenu(_ playlistId: String?, name: String) -> some View {
        if let playlistId {
            swiftlyPressMenu(shape: .tile, rows: { MusicMacMenus.playlistRows },
                             run: { MusicMacMenus.runPlaylist($0, playlistId: playlistId, name: name) })
        } else { self }
    }
}

// MARK: - Playlist edit host

private extension View {
    func musicMacEditSheet(_ model: PlaylistEditModel) -> some View { modifier(MusicMacPlaylistEdit(model: model)) }
}

extension View {
    /// Draws what the core's playlist edit says above the whole window: the "Zu Playlist hinzufügen" list (Neue Playlist
    /// first), the name question, the "are you sure" and the short note. Attach once, in the window.
    func musicMacPlaylistEdit(_ model: PlaylistEditModel) -> some View { musicMacEditSheet(model) }
}

/// One sheet for every step (the content changes in place, the way the phone's sheets follow the core's screen).
private struct MusicMacPlaylistEdit: ViewModifier {
    let model: PlaylistEditModel

    private enum Step { case picker, alreadyIn, confirm, prompt }

    @State private var name = ""
    @FocusState private var nameFocused: Bool

    private var step: Step? {
        if model.prompt != nil { return .prompt }
        if model.confirmation != nil { return .confirm }
        switch model.view.screen {
        case .picker: return .picker
        case .alreadyIn: return .alreadyIn
        case .confirmDelete: return .confirm
        default: return nil
        }
    }

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: Binding(get: { step != nil }, set: { open in if !open { cancel() } })) { sheet }
            .overlay(alignment: .top) { toast }
            .task { await model.observe() }
            .onChange(of: model.prompt?.id) { _, _ in name = model.prompt?.initial ?? "" }
            .onChange(of: model.view.screen) { _, screen in
                switch screen {
                case .done(let message), .offline(let message), .failed(let message):
                    model.show(message)
                    model.close()
                default: break
                }
            }
    }

    // MARK: Sheet

    @ViewBuilder private var sheet: some View {
        VStack(alignment: .leading, spacing: 0) {
            switch step {
            case .prompt: promptBody
            case .confirm: confirmBody
            case .alreadyIn: alreadyBody
            case .picker: pickerBody
            case nil: EmptyView()
            }
            line
            row(String(localized: "Abbrechen"), quiet: true) { cancel() }
        }
        .padding(.vertical, 12)   // token-lint: allow sheet inset
        .frame(width: 340)   // token-lint: allow sheet width
        .background(Theme.reason)
        .accessibilityIdentifier("music-playlist-edit")
    }

    private var pickerBody: some View {
        var title = ""
        var rows: [(id: String, label: String)] = []
        if case .picker(let heading, let newLabel, let list) = model.view.screen {
            title = heading
            rows = [("", newLabel)] + list.map { ($0.id, [$0.name, $0.line].compactMap { $0 }.joined(separator: " · ")) }
        }
        return VStack(alignment: .leading, spacing: 0) {
            heading(title)
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(rows, id: \.id) { entry in
                        row(entry.label, symbol: entry.id.isEmpty ? "plus" : nil) {
                            if entry.id.isEmpty {
                                model.ask(title: entry.label, button: String(localized: "Sichern")) { model.create(name: $0) } cancel: { model.close() }
                            } else {
                                model.addTo(entry.id)
                            }
                        }
                    }
                }
            }
            .frame(maxHeight: 320)   // token-lint: allow list height before it scrolls
        }
    }

    private var alreadyBody: some View {
        var title = ""
        var label = ""
        var playlist = ""
        if case .alreadyIn(let id, _, let message, let addLabel) = model.view.screen { title = message; label = addLabel; playlist = id }
        return VStack(alignment: .leading, spacing: 0) {
            heading(title)
            line
            row(label) { model.addAnyway(playlist) }
        }
    }

    private var confirmBody: some View {
        var title = ""
        var label = ""
        var run: () -> Void = {}
        if let confirmation = model.confirmation {
            title = confirmation.message; label = confirmation.actionLabel
            run = { model.confirmation = nil; confirmation.run() }
        } else if case .confirmDelete(_, _, let message, let actionLabel) = model.view.screen {
            title = message; label = actionLabel
            run = { model.confirmDelete() }
        }
        return VStack(alignment: .leading, spacing: 0) {
            heading(title)
            line
            row(label, destructive: true, run)
        }
    }

    private var promptBody: some View {
        VStack(alignment: .leading, spacing: 0) {
            heading(model.prompt?.title ?? "")
            TextField("", text: $name)
                .textFieldStyle(.plain)
                .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                .foregroundStyle(Theme.font)
                .padding(10)   // token-lint: allow field inset
                .background(Theme.area, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                .padding(.horizontal, MusicMacMenuMetric.inset).padding(.bottom, 12)   // token-lint: allow field to button
                .focused($nameFocused)
                .onSubmit { submitPrompt() }
                .accessibilityIdentifier("name-prompt-field")
                .task { name = model.prompt?.initial ?? ""; nameFocused = true }
            line
            row(model.prompt?.button ?? "") { submitPrompt() }
        }
    }

    // MARK: Parts

    private var line: some View { Theme.area.frame(height: 1) }   // token-lint: allow hairline

    private func heading(_ text: String) -> some View {
        Text(verbatim: text)
            .font(.swiftly(SwiftlyTokens.TypeScale.labelGroup))
            .foregroundStyle(Theme.font)
            .multilineTextAlignment(.leading)
            .padding(.horizontal, MusicMacMenuMetric.inset).padding(.bottom, 12)   // token-lint: allow title to rows
            .accessibilityAddTraits(.isHeader)
    }

    private func row(_ label: String, symbol: String? = nil, quiet: Bool = false, destructive: Bool = false,
                     _ action: @escaping () -> Void) -> some View {
        MusicMacMenuRow(label: label, symbol: symbol, quiet: quiet, destructive: destructive, action: action)
    }

    // MARK: Steps

    private func submitPrompt() {
        guard let prompt = model.prompt else { return }
        model.prompt = nil
        let text = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty { prompt.cancel() } else { prompt.submit(text) }
    }

    /// The sheet closed without a choice (Esc, Abbrechen): the core hears it.
    private func cancel() {
        if let prompt = model.prompt {
            model.prompt = nil
            prompt.cancel()
        } else if let confirmation = model.confirmation {
            model.confirmation = nil
            confirmation.cancel()
        } else if step != nil {
            model.close()
        }
    }

    @ViewBuilder private var toast: some View {
        if let note = model.toast {
            SwiftlyToast(text: note.message, placement: .top,
                         action: note.actionLabel.map { label in
                             SwiftlyToastAction(label: Text(verbatim: label)) { model.runToastAction() }
                         },
                         close: { model.dismissToast() })
                .environment(\.swiftlyToastLook, SwiftlyToastLook(typeface: .app, warning: { Theme.accent },
                                                                   icon: { name, size in Image(icon: name, size: size) }))
                .id(note.id)
        }
    }
}

private enum MusicMacMenuMetric {
    static let inset: CGFloat = 16   // token-lint: allow sheet side inset
    static let rowHeight: CGFloat = 36   // token-lint: allow sheet row
}

/// One row of the edit sheet: label, hover tint, a click runs it.
private struct MusicMacMenuRow: View {
    let label: String
    let symbol: String?
    let quiet: Bool
    let destructive: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {   // token-lint: allow glyph to label
                if let symbol { Image(icon: symbol, size: 15).foregroundStyle(Theme.accent) }
                Text(verbatim: label)
                    .font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                    .foregroundStyle(destructive ? Theme.error : quiet ? Theme.fontQuiet : Theme.font)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, MusicMacMenuMetric.inset)
            .frame(maxWidth: .infinity, minHeight: MusicMacMenuMetric.rowHeight, alignment: .leading)
            .background(hovering ? Theme.hoverArea : .clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}
