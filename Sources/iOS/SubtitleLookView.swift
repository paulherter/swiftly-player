import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **Playback -> "Subtitle look" (iPhone and iPad).** The look of text subtitles on one
/// page, with a picture that shows it.
///
/// **Narrow (iPhone, iPad upright): the picture stands still at the top**, the rows scroll
/// below it, also beside the profile list on iPad and Mac. **Wide (iPad landscape): two columns**, picture left, rows right; a picture
/// across the whole width would be so tall at 900 pt that the rows fall out of view.
///
/// The values are written to `AppModel.subtitleLook` on every tap; it travels with the
/// profile settings. The player takes it when the library is created, see
/// `VLCPlayerView.library`.
struct SubtitleLookView: View {
    let model: AppModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    /// "Reset" was pressed and asks first (the core's row `utZuruecksetzen` asks on every platform).
    @State private var resetAsk = false
    /// The look before "Reset", for the strip's "Undo" (4 seconds).
    @State private var undo: SubtitleLook?
    @State private var undoTimer: Task<Void, Never>?
    /// Which choice sheet is open, and which one it shows (kept after closing so it slides out, like "Quality" on the
    /// playback page: the same `SwiftlySheet`, the same `SelectionEntry`).
    @State private var openMenu: MenuKind?
    @State private var shownMenu: MenuKind? = .style
    private enum MenuKind { case style, fileStyle }
    @Environment(\.settingsWindow) private var settingsWindow
    private var ground: Color { settingsWindow ? SwiftlyWindowMetric.ground.color : Theme.reason }

    private var look: SubtitleLook { model.subtitleLook }

    var body: some View {
        ZStack(alignment: .bottom) {
            PageGround()
            VStack(spacing: 0) {
                SubpageHeader(title: String(localized: "Untertitel"), back: { back() }, bottom: wide ? 18 : 8) { EmptyView() }
                // Beside the profile list the page is only as wide as its column: two columns ran over both of its edges.
                GeometryReader { space in
                    if wide, space.size.width >= Self.twoColumns {
                        HStack(alignment: .top, spacing: Self.columnGap) {
                            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                                preview
                                notes
                                Spacer(minLength: 0)
                            }
                            .frame(minWidth: SwiftlyTokens.Size.formWidth, maxWidth: SwiftlyPending.subtitleLookMaxWidth)
                            .padding(.leading, Theme.margin(wide: true))
                            rows(notesBelow: false)
                        }
                    } else {
                        VStack(spacing: 0) {
                            preview
                                .frame(maxWidth: wide ? SwiftlyTokens.Size.formWidth : .infinity)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, Theme.margin(wide: wide))
                            rows(notesBelow: true)
                                .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }
            }
            strip
            choiceSheet
        }
        .tint(Theme.accent)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        .onDisappear { undoTimer?.cancel() }
    }

    private static let columnGap = SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.xs
    /// The narrowest page both columns fit in, each at the form's width.
    private static let twoColumns = Theme.margin(wide: true) + SwiftlyTokens.Size.formWidth * 2 + columnGap

    // MARK: Preview

    private var preview: some View {
        SubtitlePreview(look: look, cornerRadius: Theme.cornerArea)
    }

    /// Under the picture, wide only; narrow it is the foot of the group.
    @ViewBuilder
    private var notes: some View {
        Footer("Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind.")
    }

    // MARK: Rows

    private func rows(notesBelow: Bool) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                appearance
                if notesBelow {
                    Footer("Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind.")
                        .footerSides()
                        .padding(.top, SwiftlyTokens.Spacing.sm)
                }
                fancy
                resetGroup
            }
            .padding(.bottom, (SwiftlyTokens.Spacing.xl * 3 + SwiftlyTokens.Spacing.sm))
        }
        .scrollIndicators(.hidden)
        // The ground runs out under the picture: no line, no glass (spec section 2).
        .overlay(alignment: .top) {
            LinearGradient(colors: [ground, ground.opacity(0)], startPoint: .top, endPoint: .bottom)
                .frame(height: SwiftlyPending.lookFadeHeight)
                .allowsHitTesting(false)
        }
    }

    private func set(_ change: (inout SubtitleLook) -> Void) {
        var next = model.subtitleLook
        change(&next)
        guard next != model.subtitleLook else { return }
        withAnimation(Motion.change) { model.subtitleLook = next }
    }

    private var appearance: some View {
        SettingGroup(title: "Aussehen") {
            menuRow(.style, symbol: "textformat", title: String(localized: "Stil"), value: look.style.name)
            if look.style == .own {
                segmentRow(symbol: "textformat.size", title: String(localized: "Größe"),
                           options: SubtitleLook.Size.allCases, value: look.size, name: \.name,
                           choose: { value in set { $0.size = value } }) { size in
                    Text("A").font(.app(size: size.glyphSize, weight: .semibold))
                }
                segmentRow(symbol: "paintpalette", title: String(localized: "Farbe"),
                           options: SubtitleLook.Colour.allCases, value: look.colour, name: \.name,
                           choose: { value in set { $0.colour = value } }) { colour in
                    Text("A").font(.swiftlyFixed(SwiftlyTokens.TypeScale.headingCategory)).foregroundStyle(colour.color)
                }
                segmentRow(symbol: "character.textbox", title: String(localized: "Rand"),
                           options: SubtitleLook.Outline.allCases, value: look.outline, each: 70, name: \.name,
                           choose: { value in set { $0.outline = value } }) { outline in
                    Text(outline.name)
                }
                SwiftlyRow(.toggle, symbol: "shadow", title: Text("Schatten"),
                          isOn: Binding(get: { look.shadow }, set: { value in set { $0.shadow = value } }))
                SwiftlyRow(.toggle, symbol: "rectangle.inset.filled", title: Text("Dunkler Hintergrund"),
                          isOn: Binding(get: { look.background }, set: { value in set { $0.background = value } }))
            } else {
                // The system's own caption look (iOS: Settings > Accessibility > Subtitles & Captioning), read by the overlay.
                SwiftlyRow(.navigation, symbol: "gearshape", title: Text("Systemeinstellungen"), external: true,
                          action: openSystemSettings)
            }
            segmentRow(symbol: "align.vertical.bottom", title: String(localized: "Position"),
                       options: SubtitleLook.Position.allCases, value: look.position, each: 70, name: \.name,
                       choose: { value in set { $0.position = value } }) { position in
                Text(position.name)
            }
        }
    }

    private func openSystemSettings() {
        // There is no public link to the caption page; the app's own page in Settings is the nearest door.
        if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
    }

    private var fancy: some View {
        SettingGroup(title: "Aufwendige Untertitel") {
            let adjustable = model.fileStyleAdjustable
            // Plex draws every subtitle from its file; there is nothing to choose.
            let file = look.keepFileStyle || !adjustable
            menuRow(.fileStyle, symbol: "doc.richtext", title: String(localized: "Gestaltung"),
                    value: file ? String(localized: "Aus der Datei") : String(localized: "Immer mein Stil"))
                .disabled(!adjustable)
        }
    }

    /// One row that shows its value and opens the choice sheet from the bottom, like "Qualität" on the playback page.
    private func menuRow(_ kind: MenuKind, symbol: String, title: String, value: String) -> some View {
        SwiftlyRow(.value, symbol: symbol, title: Text(verbatim: title), value: value,
                   trailingSymbol: "chevron.up.chevron.down", action: {
            shownMenu = kind
            Task { @MainActor in openMenu = kind }
        })
        .inWindow(.menu(choiceEntries(kind).map(\.choice)))
    }

    private var choiceSheet: some View {
        SwiftlySheet(opened: Binding(get: { openMenu != nil }, set: { if !$0 { openMenu = nil } }),
                     title: shownMenu == .fileStyle ? "Gestaltung" : "Stil",
                     entries: choiceEntries(shownMenu),
                     label: { $0.text },
                     isSelected: { $0.selected },
                     select: { $0.perform() })
    }

    private func choiceEntries(_ kind: MenuKind?) -> [SelectionEntry] {
        switch kind {
        case .fileStyle:
            let file = look.keepFileStyle || !model.fileStyleAdjustable
            return [(true, String(localized: "Aus der Datei")), (false, String(localized: "Immer mein Stil"))].map { keep, text in
                SelectionEntry(id: "file-\(keep)", text: text, selected: keep == file) { set { $0.keepFileStyle = keep } }
            }
        case .style, nil:
            return SubtitleLook.Style.allCases.map { style in
                SelectionEntry(id: "style-\(style.rawValue)", text: style.name, selected: style == look.style) { set { $0.style = style } }
            }
        }
    }

    private var resetGroup: some View {
        let locked = look.isStandard
        return CardView {
            Button { resetAsk = true } label: {
                SwiftlyRow(.action, symbol: "arrow.counterclockwise", title: Text("Zurücksetzen"), dimmed: locked)
            }
            .buttonStyle(Theme.PressButton())
            .disabled(locked)
            .accessibilityIdentifier("subtitle-look-reset")
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
        .swiftlyActionList(Text("Untertitel-Aussehen zurücksetzen?"), isPresented: $resetAsk) {
            Button("Zurücksetzen", role: .destructive, action: reset)
        }
    }

    /// One row with segments: title left, segments right; when they do not fit side by
    /// side (large system type, long translation) the segments go below, full width.
    private func segmentRow<Value: Hashable, Label: View>(
        symbol: String, title: String, options: [Value], value: Value, each: CGFloat = 48,
        name: @escaping (Value) -> String, choose: @escaping (Value) -> Void,
        @ViewBuilder label: @escaping (Value) -> Label
    ) -> some View {
        let strip = AppParts.glyphSegments(group: title, options: options, value: value, name: name,
                                  choose: choose, each: each, label: label)
        return ViewThatFits(in: .horizontal) {
            SwiftlyRow(.value, symbol: symbol, title: Text(verbatim: title)) { strip }
            VStack(alignment: .leading, spacing: 0) {
                SwiftlyRow(.value, symbol: symbol, title: Text(verbatim: title))
                    .padding(.bottom, -SwiftlyPending.rowStripLift)
                strip.frame(maxWidth: .infinity).padding(.horizontal, Theme.margin(wide: wide)).padding(.bottom, SwiftlyTokens.Spacing.sm)
            }
        }
    }

    // MARK: Reset

    private func reset() {
        let before = model.subtitleLook
        guard !before.isStandard else { return }
        Theme.jerk(.lightweight)
        withAnimation(Motion.change) {
            // The file switch is part of the look and goes back with it (spec section 3).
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

    /// **"Reset" and "Undo" for 4 seconds**, after the question was answered with yes.
    @ViewBuilder
    private var strip: some View {
        if undo != nil {
            HStack {
                Text("Zurückgesetzt")
                    .growing(15, .semibold)
                    .foregroundStyle(Theme.font)
                Spacer(minLength: 12)
                Button(action: takeBack) {
                    Text("Rückgängig")
                        .growing(15)
                        .foregroundStyle(Theme.fontQuiet)
                        .frame(minHeight: SwiftlyTokens.Size.controlHeight)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
            .frame(minHeight: SwiftlyPending.undoCardHeight)
            .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.bottom, SwiftlyTokens.Spacing.md)
            .transition(Theme.motionReduced ? .opacity : .move(edge: .bottom).combined(with: .opacity))
            .accessibilityElement(children: .combine)
        }
    }
}
