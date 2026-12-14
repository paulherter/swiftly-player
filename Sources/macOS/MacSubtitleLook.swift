import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **Playback -> "Subtitle look" (Mac).** Same groups, rows, words and values as the
/// iPhone page (`Sources/iOS/SubtitleLookView.swift`); the form follows the pointer: two
/// columns, picture left and standing, rows right and scrolling, segments 28 tall, the
/// pointer lights a segment, the arrow keys step through one when it has the keyboard.
///
/// The look is written to `AppModel.subtitleLook` on every click. A player already open
/// follows it at once (`SubtitleOverlay` watches the saved look).
struct SubtitleLookView: View {
    let model: AppModel
    let back: () -> Void

    /// The look before "Reset", for "Undo" (4 seconds).
    @State private var undo: SubtitleLook?
    @State private var undoTimer: Task<Void, Never>?

    private var look: SubtitleLook { model.subtitleLook }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SubpageHeader(title: "Untertitel", back: back)
                .padding(.horizontal, Theme.edgeSpacing)
                .padding(.top, Theme.contentTop)
                .padding(.bottom, SwiftlyTokens.Spacing.md)
            HStack(alignment: .top, spacing: Theme.edgeSpacing + 4) {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                    SubtitlePreview(look: look, cornerRadius: Theme.cornerArea)
                    note(Text("Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind."))
                    Spacer(minLength: 0)
                }
                .frame(minWidth: 420, maxWidth: 640)
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        appearance
                        fancy
                        resetGroup
                    }
                    .padding(.bottom, SwiftlyTokens.Spacing.xl * 2 + SwiftlyTokens.Spacing.md)
                }
                .scrollIndicators(.never)
                .pagesScroll()
            }
            .padding(.leading, Theme.edgeSpacing)
            .padding(.trailing, Theme.edgeSpacing)
        }
        .frame(maxWidth: Theme.settingWidth, alignment: .leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .bottom) { strip }
        .onDisappear { undoTimer?.cancel() }
    }

    private func note(_ text: Text) -> some View {
        text.font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
    }

    private func set(_ change: (inout SubtitleLook) -> Void) {
        var next = model.subtitleLook
        change(&next)
        guard next != model.subtitleLook else { return }
        withAnimation(Motion.change) { model.subtitleLook = next }
    }

    // MARK: Groups

    private var appearance: some View {
        SettingGroup(title: "Aussehen") {
            segmentRow(symbol: "textformat.size", title: String(localized: "Größe"),
                       options: SubtitleLook.Size.allCases, value: look.size, name: \.name,
                       choose: { value in set { $0.size = value } }) { size in
                Text("A").font(.app(size: size.glyphSize, weight: .semibold))
            }
            SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            segmentRow(symbol: "paintpalette", title: String(localized: "Farbe"),
                       options: SubtitleLook.Colour.allCases, value: look.colour, name: \.name,
                       choose: { value in set { $0.colour = value } }) { colour in
                Text("A").font(.swiftly(SwiftlyTokens.TypeScale.headingCategory)).foregroundStyle(colour.color)
            }
            SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            segmentRow(symbol: "character.textbox", title: String(localized: "Rand"),
                       options: SubtitleLook.Outline.allCases, value: look.outline, each: 70, name: \.name,
                       choose: { value in set { $0.outline = value } }) { outline in
                Text(outline.name)
            }
            SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            SwiftlyRow(.toggle, symbol: "shadow", title: Text("Schatten"),
                      isOn: Binding(get: { look.shadow }, set: { value in set { $0.shadow = value } }))
            SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            SwiftlyRow(.toggle, symbol: "rectangle.inset.filled", title: Text("Dunkler Hintergrund"),
                      isOn: Binding(get: { look.background }, set: { value in set { $0.background = value } }))
            SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            if look.background {
                segmentRow(symbol: "circle.lefthalf.filled", title: String(localized: "Deckkraft"),
                           options: SubtitleLook.BoxOpacity.allCases, value: look.boxOpacity, each: 70, name: \.name,
                           choose: { value in set { $0.boxOpacity = value } }) { step in
                    Text(step.name)
                }
                SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            }
            segmentRow(symbol: "align.vertical.bottom", title: String(localized: "Position"),
                       options: SubtitleLook.Position.allCases, value: look.position, each: 70, name: \.name,
                       choose: { value in set { $0.position = value } }) { position in
                Text(position.name)
            }
        }
    }

    private var fancy: some View {
        SettingGroup(title: "Aufwendige Untertitel") {
            let adjustable = model.fileStyleAdjustable
            SwiftlyRow(.toggle, symbol: "doc.richtext", title: Text("Gestaltung aus der Datei übernehmen"),
                      under: adjustable
                        ? Text(look.fileStyleLine)
                        : Text("Bei Plex-Servern kommt die Gestaltung immer aus der Datei."),
                      isOn: Binding(get: { look.keepFileStyle || !adjustable },
                                  set: { value in set { $0.keepFileStyle = value } }))
                .disabled(!adjustable)
                .animation(Theme.tokenQuick, value: look.keepFileStyle)
        }
    }

    private var resetGroup: some View {
        let locked = look.isStandard
        return SettingGroup {
            Button(action: reset) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    Image(icon: "arrow.counterclockwise")
                        .font(Theme.body)
                        .frame(width: 20)
                        .accessibilityHidden(true)
                    Text("Zurücksetzen").font(Theme.listTitle)
                    Spacer(minLength: 0)
                }
                // Locked is quiet, not translucent (spec section 6).
                .foregroundStyle(locked ? Theme.fontVeryQuiet : Theme.font)
                .padding(.horizontal, SwiftlyTokens.Spacing.md)
                .padding(.vertical, SwiftlyTokens.Spacing.md)
                .frame(minHeight: 46)
                .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            .disabled(locked)
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    /// A row with segments: title left, segments right; stacked when they do not fit.
    private func segmentRow<Value: Hashable, Label: View>(
        symbol: String, title: String, options: [Value], value: Value, each: CGFloat = 46,
        name: @escaping (Value) -> String, choose: @escaping (Value) -> Void,
        @ViewBuilder label: @escaping (Value) -> Label
    ) -> some View {
        let strip = AppParts.glyphSegments(group: title, options: options, value: value, name: name,
                                choose: choose, each: each, label: label)
        let head = HStack(spacing: SwiftlyTokens.Spacing.md) {
            Image(icon: symbol)
                .font(Theme.body)
                .foregroundStyle(Theme.fontQuiet)
                .frame(width: 20)
                .accessibilityHidden(true)
            Text(verbatim: title).font(Theme.listTitle).foregroundStyle(Theme.font)
        }
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: SwiftlyTokens.Spacing.md) { head; Spacer(minLength: 12); strip }
                .padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.sm).frame(minHeight: 46)
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) { head; strip }
                .padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.sm)
        }
    }

    // MARK: Reset

    private func reset() {
        let before = model.subtitleLook
        guard !before.isStandard else { return }
        withAnimation(Motion.change) {
            model.subtitleLook = .standard
            undo = before
        }
        undoTimer?.cancel()
        undoTimer = Task {
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            withAnimation(Motion.change) { undo = nil }
        }
    }

    private func takeBack() {
        guard let before = undo else { return }
        undoTimer?.cancel()
        withAnimation(Motion.change) {
            model.subtitleLook = before
            undo = nil
        }
    }

    /// "Reset" does not ask first, because it can be reversed (BRAND 7).
    @ViewBuilder
    private var strip: some View {
        if undo != nil {
            HStack {
                Text("Zurückgesetzt").font(Theme.listTitle).foregroundStyle(Theme.font)
                Spacer(minLength: 12)
                Button(action: takeBack) {
                    Text("Rückgängig").font(Theme.body).foregroundStyle(Theme.fontQuiet)
                        .frame(minHeight: 32).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
            .frame(width: 360, height: 48)
            .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
            .padding(.bottom, SwiftlyTokens.Spacing.lg)
            .transition(.move(edge: .bottom).combined(with: .opacity))
            .accessibilityElement(children: .combine)
        }
    }
}
