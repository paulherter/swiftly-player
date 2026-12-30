import SwiftUI
import SwiftlyDesign

extension GiftFlow {
    /// A look that may not be worn is being tried: the home page shows it in full and a
    /// slim bar replaces the panel.
    var showsPreviewBar: Bool { looksOpen && LookStore.shared.isPreviewing }
}

#if os(iOS)

/// **Where the bar hangs, and the clock that ends the preview.** The bar's capsule always stands here, below the edge and
/// invisible; a preview only moves it up. On the iPhone (iOS 27) a bar that was put into this empty overlay with the preview
/// was computed but never came on screen. With it stayed away its X, "Unlock" and the clock: the profile picture was locked
/// until the app was started again. The clock hangs on the place, not on the bar, so a preview always ends.
struct LookPreviewBarPlace: View {
    private var flow: GiftFlow { .shared }

    /// Seconds a preview stays up without a new look being tried.
    private static let previewSpan: Double = 12

    var body: some View {
        let shown = flow.showsPreviewBar
        let ticking = shown && !SupportModel.shared.presented
        LookPreviewBar(shown: shown)
            .offset(y: shown ? 0 : Theme.stripHeight + 160)
            .opacity(shown ? 1 : 0)
            .allowsHitTesting(shown)
            .animation(Theme.motionReduced ? nil : Theme.reveal, value: shown)
            // This long after the last look that was tried on, the look goes back. Not while the support page is open:
            // ending the preview drops the look that waits for the purchase ("Unlock").
            .task(id: ticking ? LookStore.shared.selection : nil) {
                guard ticking else { return }
                try? await Task.sleep(for: .seconds(Self.previewSpan))
                guard !Task.isCancelled else { return }
                flow.close()
            }
    }
}

/// **"Try a look": a slim bar over the tab bar.** Icon, name, "Preview", and "Unlock". The
/// chevrons on both sides of the name (and a swipe on the bar) switch to the previous and
/// next look. A look that may be worn brings the panel back.
struct LookPreviewBar: View {
    /// Without a preview only the empty capsule stands: no button, nothing for VoiceOver.
    let shown: Bool
    private var store: LookStore { .shared }

    var body: some View {
        HStack(spacing: 0) { if shown { content } }
        .frame(maxWidth: .infinity)
        .padding(.leading, SwiftlyTokens.Spacing.xs)
        .padding(.trailing, SwiftlyTokens.Spacing.sm)
        .frame(height: 60)
        .background(SwiftlyTokens.Colors.surfaceControl.color.opacity(0.96), in: Capsule())
        .overlay { Capsule().strokeBorder(Theme.font.opacity(0.12), lineWidth: 1) }
        .contentShape(Capsule())
        .highPriorityGesture(
            DragGesture(minimumDistance: 24)
                .onEnded { value in
                    guard abs(value.translation.width) > abs(value.translation.height) else { return }
                    move(value.translation.width < 0 ? 1 : -1)
                })
        // Small and centred on a wide window, like the now-playing bar.
        .frame(maxWidth: 560)
        .frame(maxWidth: .infinity)
        .padding(.horizontal, SwiftlyTokens.Spacing.page)
        // Above the tab bar. The touch shape is the capsule itself, set before this room: the padding below must not
        // take the tab bar's touches.
        .padding(.bottom, Theme.stripHeight + 12)
        .tint(Theme.accent)
    }

    @ViewBuilder private var content: some View {
        let look = store.selection.look
        HStack(spacing: 0) {
            // The way out: the family's compact X (as on every sheet); it ends the preview and goes back.
            SwiftlyButton("Schließen", symbol: "xmark", symbolSize: 13, style: .icon(area: Theme.raised, size: .compact)) {
                GiftFlow.shared.close()
            }
            chevron("chevron.left", label: Text("Voriger Look")) { move(-1) }
            SwiftlyLookCard(look: look, size: 40)
            VStack(alignment: .leading, spacing: 0) {
                Text(look.name)
                    .growing(15, .semibold)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                Text("Vorschau")
                    .growing(12)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .lineLimit(1)
            }
            .padding(.leading, SwiftlyTokens.Spacing.sm)
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
            chevron("chevron.right", label: Text("Nächster Look")) { move(1) }
            Button { SupportFlow.shared.keep() } label: { Text("Freischalten") }
                .buttonStyle(.play(stretches: false, size: .compact))
                .fixedSize()
                .padding(.leading, SwiftlyTokens.Spacing.xs)
        }
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: Text("Nächster Look")) { move(1) }
        .accessibilityAction(named: Text("Voriger Look")) { move(-1) }
    }

    private func chevron(_ icon: String, label: Text, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(icon: icon, size: 13)
                .font(.app(size: SwiftlyTokens.TypeScale.labelGroup.size, weight: .bold))
                .foregroundStyle(Theme.fontQuiet)
                .frame(width: 30, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(label)
    }

    /// The look `step` places along the picker, round the end; gifts not picked up are skipped.
    private func move(_ step: Int) {
        let looks = store.pickerLooks().filter { !($0.isGift && !store.owned.contains($0.id)) }
        guard looks.count > 1,
              let index = looks.firstIndex(of: store.selection.look) else { return }
        let next = looks[(index + step + looks.count) % looks.count]
        SwiftlyHaptics.select()
        let selection = store.selection.switching(to: next)
        Motion.recolor {
            if store.mayWear(selection) {
                store.endPreview()
                _ = store.choose(selection)
            } else {
                if !store.isPreviewing { store.beginPreview() }
                store.tryOn(selection)
            }
        }
    }
}
#endif
