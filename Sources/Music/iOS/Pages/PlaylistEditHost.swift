import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Everything of playlist editing that stands above the pages**: the "Zu Playlist hinzufügen" choice (the Player's
/// `SelectionSheet`: Neue Playlist first, then the playlists you may change), the name question, the "are you sure",
/// and the short note after a change. It draws what `PlaylistEditModel` says; the core decides every step and word.
/// Attached once in the root, always in the tree (the sheets animate on their binding, never inside an `if`).
struct PlaylistEditHost: View {
    let model: PlaylistEditModel

    private struct Entry: Identifiable {
        let id: String
        let label: String
    }

    /// Set while a choice of a sheet was taken, so its closing does not count as "cancelled".
    @State private var handled = false
    @State private var name = ""
    /// The words of the name question, kept while its sheet slides out (the model's prompt is gone by then).
    @State private var promptTitle = ""
    @State private var promptButton = ""
    @FocusState private var nameFocused: Bool

    var body: some View {
        ZStack {
            pickerSheet
            alreadyInSheet
            confirmSheet
            promptSheet
        }
        .allowsHitTesting(true)
        .overlay(alignment: .top) { ToastView(model: model) }
        .task { await model.observe() }
        .onChange(of: model.prompt?.id) { _, _ in
            name = model.prompt?.initial ?? ""
            if let prompt = model.prompt { promptTitle = prompt.title; promptButton = prompt.button }
            nameFocused = false
            if model.prompt != nil { Task { try? await Task.sleep(for: .milliseconds(350)); nameFocused = model.prompt != nil } }
        }
        .onChange(of: model.view.screen) { _, screen in
            switch screen {
            case .done(let message), .offline(let message), .failed(let message):
                model.show(message)
                model.close()
            default: break
            }
        }
    }

    // MARK: Sheets

    private var pickerSheet: some View {
        var entries: [Entry] = []
        var title = ""
        if case .picker(let heading, let newLabel, let rows) = model.view.screen {
            title = heading
            entries = [Entry(id: "", label: newLabel)] + rows.map {
                Entry(id: $0.id, label: [$0.name, $0.line].compactMap { $0 }.joined(separator: " · "))
            }
        }
        let shown = !entries.isEmpty && model.prompt == nil
        return SwiftlySheet(opened: shownBinding(shown) { model.close() },
                              title: LocalizedStringKey(title), entries: entries,
                              label: { $0.label }, isSelected: { _ in false }) { entry in
            handled = true
            if entry.id.isEmpty {
                model.ask(title: entry.label, button: String(localized: "Sichern")) { text in
                    model.create(name: text)
                } cancel: { model.close() }
            } else {
                model.addTo(entry.id)
            }
        }
    }

    private var alreadyInSheet: some View {
        var entries: [Entry] = []
        var title = ""
        var playlist = ""
        if case .alreadyIn(let id, _, let message, let addLabel) = model.view.screen {
            title = message
            playlist = id
            entries = [Entry(id: id, label: addLabel)]
        }
        return SwiftlySheet(opened: shownBinding(!entries.isEmpty) { model.close() },
                              title: LocalizedStringKey(title), entries: entries,
                              label: { $0.label }, isSelected: { _ in false }) { _ in
            handled = true
            model.addAnyway(playlist)
        }
    }

    private var confirmSheet: some View {
        var entries: [Entry] = []
        var title = ""
        var cancel: () -> Void = {}
        var run: () -> Void = {}
        if let confirmation = model.confirmation {
            title = confirmation.message
            entries = [Entry(id: "ok", label: confirmation.actionLabel)]
            cancel = { model.confirmation = nil; confirmation.cancel() }
            run = { model.confirmation = nil; confirmation.run() }
        } else if case .confirmDelete(_, _, let message, let actionLabel) = model.view.screen {
            title = message
            entries = [Entry(id: "ok", label: actionLabel)]
            cancel = { model.close() }
            run = { model.confirmDelete() }
        }
        return SwiftlySheet(opened: shownBinding(!entries.isEmpty, closed: cancel),
                              title: LocalizedStringKey(title), entries: entries,
                              label: { $0.label }, isSelected: { _ in false }) { _ in
            handled = true
            run()
        }
    }

    /// `true` while the core wants the sheet; a close without a choice (backdrop, drag) goes to `closed`.
    private func shownBinding(_ shown: Bool, closed: @escaping () -> Void) -> Binding<Bool> {
        Binding(get: { shown }, set: { open in
            if open { return }
            if handled { handled = false } else { closed() }
        })
    }

    // MARK: Name question

    /// **The name question as the Player's own sheet**, not a system alert (iOS 26+ draws those as Liquid Glass).
    private var promptSheet: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: promptShown) {
                SwiftlySheetTitle(text: Text(verbatim: promptTitle))
                SwiftlyField(text: $name, placeholder: Text(verbatim: ""), focused: Binding(get: { nameFocused }, set: { nameFocused = $0 }),
                             capitalization: .sentences, submitLabel: .done, onSubmit: { submitPrompt() })
                    .musicParts()
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.bottom, 14)
                    .accessibilityIdentifier("name-prompt-field")
                SwiftlySheetLine()
                Button { submitPrompt() } label: {
                    HStack {
                        Text(verbatim: promptButton).growing(17).foregroundStyle(Theme.accent)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, Theme.edgeSpacing)
                    .frame(minHeight: Theme.rowHeight)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                SwiftlySheetLine()
                SheetCancel { cancelPrompt() }
            }
    }

    private var promptShown: Binding<Bool> {
        Binding(get: { model.prompt != nil }, set: { open in if !open, model.prompt != nil { cancelPrompt() } })
    }

    private func submitPrompt() {
        guard let prompt = model.prompt else { return }
        model.prompt = nil
        let text = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty { prompt.cancel() } else { prompt.submit(text) }
    }

    private func cancelPrompt() {
        guard let prompt = model.prompt else { return }
        model.prompt = nil
        prompt.cancel()
    }
}

/// The short note under the top edge (after a change, after a swipe-remove): the shared toast with, when the model
/// gives one, a quiet button ("Rückgängig"). It goes away by itself; the button runs the action and closes it.
private struct ToastView: View {
    let model: PlaylistEditModel

    var body: some View {
        Group {
            if let toast = model.toast {
                SwiftlyToast(text: toast.message, placement: .top,
                             action: toast.actionLabel.map { label in
                                 SwiftlyToastAction(label: Text(verbatim: label)) { model.runToastAction() }
                             },
                             close: { model.dismissToast() })
                    .environment(\.swiftlyToastLook, SwiftlyToastLook(typeface: MusicPartsA.typeface,
                                                                       warning: { Theme.accent },
                                                                       icon: { name, size in Image(icon: name, size: size) }))
                    .id(toast.id)
            }
        }
        .animation(Motion.noticeEase, value: model.toast)
    }
}
