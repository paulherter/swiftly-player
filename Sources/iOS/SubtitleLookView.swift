import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **Playback -> "Subtitle look" (iPhone and iPad).** The look of text subtitles on one
/// page, with a picture that shows it. Layout and numbers: `Notizen/Mehrserver/
/// UNTERTITEL-ENTWURF.md`.
///
/// **Narrow (iPhone, iPad upright): the picture stands still at the top**, the rows scroll
/// below it. **Wide (iPad landscape): two columns**, picture left, rows right; a picture
/// across the whole width would be so tall at 900 pt that the rows fall out of view.
///
/// The values are written to `AppModel.subtitleLook` on every tap; it travels with the
/// profile settings. The player takes it when the library is created, see
/// `VLCPlayerView.library`.
struct SubtitleLookView: View {
    let model: AppModel

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    /// The look before "Reset", for the strip's "Undo" (4 seconds).
    @State private var undo: SubtitleLook?
    @State private var undoTimer: Task<Void, Never>?

    private var look: SubtitleLook { model.subtitleLook }

    var body: some View {
        ZStack(alignment: .bottom) {
            Theme.reason.ignoresSafeArea()
            VStack(spacing: 0) {
                SubpageHeader(title: String(localized: "Untertitel"), back: { back() }, bottom: wide ? 18 : 8) { EmptyView() }
                if wide {
                    HStack(alignment: .top, spacing: (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.xs)) {
                        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                            preview
                            notes
                            Spacer(minLength: 0)
                        }
                        .frame(minWidth: SwiftlyTokens.Size.formWidth, maxWidth: SwiftlyPending.subtitleLookMaxWidth)
                        .padding(.leading, Theme.margin(wide: true))
                        rows
                    }
                } else {
                    preview
                        .padding(.horizontal, Theme.margin(wide: false))
                    rows
                }
            }
            strip
        }
        .tint(Theme.accent)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        .onDisappear { undoTimer?.cancel() }
    }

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

    private var rows: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                appearance
                if !wide {
                    Footer("Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind.")
                        .padding(.horizontal, Theme.margin(wide: false))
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
            LinearGradient(colors: [Theme.reason, Theme.reason.opacity(0)], startPoint: .top, endPoint: .bottom)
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
            if look.background {
                segmentRow(symbol: "circle.lefthalf.filled", title: String(localized: "Deckkraft"),
                           options: SubtitleLook.BoxOpacity.allCases, value: look.boxOpacity, each: 70, name: \.name,
                           choose: { value in set { $0.boxOpacity = value } }) { step in
                    Text(step.name)
                }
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
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: Theme.motionReduced), value: look.keepFileStyle)
        }
    }

    private var resetGroup: some View {
        let locked = look.isStandard
        return CardView {
            Button(action: reset) {
                SwiftlyRow(.action, symbol: "arrow.counterclockwise", title: Text("Zurücksetzen"), dimmed: locked)
            }
            .buttonStyle(Theme.PressButton())
            .disabled(locked)
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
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

    /// **"Reset" and "Undo" for 4 seconds:** it does not ask first, because it can be
    /// reversed (BRAND 7).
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
