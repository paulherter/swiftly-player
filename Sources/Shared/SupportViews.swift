import JellyfinKit
import StoreKit
import SwiftUI
import SwiftlyDesign

// **"Support Swiftly" on iPhone and iPad.** The lead version: Mac and Apple TV
// derive their views from this one (`MacSupport.swift`, `TVSupport.swift`).
//
// What is asked and when is decided in the package (`SupportPrompt`) and held by
// `SupportModel`; here is only how it looks. The rules from App Review shape every
// part of it:
//
// - **Nothing is locked.** The tip is a thank-you; the extras are an icon and a heart.
// - **"Maybe later" is as visible as the purchase** (5.6): same height, same width,
//   directly below. Nothing is preselected, the sheet closes without buying.
// - **Always reachable** (2.1): Settings → Support Swiftly, from the first launch on.
//   Card and sheet only come after days of use.
// - **No link anywhere else.** Store builds carry no other way to pay.

// MARK: - Entry points

/// **Heart and "Supporter" next to the version**, only for supporters. The heart
/// carries the accent: being a supporter is a state.
struct SupporterMark: View {
    var body: some View {
        if SupportModel.shared.isSupporter {
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                Image(icon: "heart.fill")
                    .foregroundStyle(Theme.accent)
                    .accessibilityHidden(true)
                Text(SupportCopy.supporterBadge.localized)
                    .foregroundStyle(Theme.font)
            }
            .growing(12)
        }
    }
}

/// **The small heart on the profile picture**, bottom right, only for supporters.
/// The ring of the background color separates it from the picture.
struct SupporterAvatarBadge: ViewModifier {
    let size: CGFloat
    /// Only on the account signed in here; the status belongs to this device.
    var shown = true

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottomTrailing) {
            if shown, SupportModel.shared.isSupporter {
                Image(icon: "heart.fill", size: size * 0.2)
                    .font(.app(size: size * 0.2, weight: .semibold))
                    .foregroundStyle(Theme.accent)
                    .padding(size * 0.06)
                    .background(Theme.groupsArea, in: Circle())
                    .offset(x: size * 0.04, y: size * 0.04)
                    .accessibilityLabel(Text(SupportCopy.supporterBadge.localized))
            }
        }
    }
}

/// **The settings group "Swiftly".** Support is always here, from the first launch
/// on: it is the entry App Review is pointed to.
struct SupportSettingsGroup: View {
    var body: some View {
        let support = SupportModel.shared
        SettingGroup(title: "Swiftly") {
            SwiftlyRow(.navigation, symbol: "heart",
                     title: Text(SupportCopy.supportSwiftly.localized),
                     under: Text(SupportCopy.sayThanks.localized),
                     value: support.isSupporter ? SupportCopy.thankYou.localized : nil,
                     action: { support.open() })
        }
    }
}

// MARK: - Notice

/// **The rare support hint on the home page**, under "Weiterschauen". No pop-up: a card that says Swiftly is free and that
/// supporting is a choice. The cross closes it, a tap opens the support page. Rules (when it shows) are the core's
/// `SupportPrompt`; the drawing is the package's `SwiftlySupportHint`.
struct SupportAsk: View {
    @Environment(\.wide) private var wide

    var body: some View {
        let support = SupportModel.shared
        SwiftlySupportHint(title: Text("Swiftly ist kostenlos"),
                           text: Text("Wenn es dir gefällt, kannst du es freiwillig unterstützen."),
                           button: Text("Unterstützen"), icons: SupportLooks.fan,
                           closeGlyph: Image(icon: "xmark", size: 14), closeLabel: Text("Ausblenden"), wide: wide,
                           open: { support.open() },
                           close: { withAnimation(Theme.reveal) { support.closeCard() } })
            .appParts()
            .padding(.horizontal, Theme.margin(wide: wide))
            .transition(Theme.motionReduced ? .opacity : .opacity.combined(with: .scale(scale: 0.985)))
    }
}

// MARK: - Presenting

extension View {
    /// **Where the support sheet hangs**, at the root: every entry point
    /// (heart, settings row, card, the occasional ask) only sets
    /// `SupportModel.presented`. While the profile lies over the app, its own `supportSheet` takes the page.
    ///
    /// Also decides when the notice shows: a minute after launch, after the player closes,
    /// when the app returns to the front. Never with the player open.
    func supportPresentation(model: AppModel) -> some View {
        modifier(SupportPresentation(model: model))
    }

    /// The support page itself, on the page that is on top: the root, or the profile over it (`overPlace`).
    func supportSheet(model: AppModel, overPlace: Bool) -> some View {
        modifier(SupportSheet(model: model, overPlace: overPlace))
    }
}

private struct SupportSheet: ViewModifier {
    let model: AppModel
    let overPlace: Bool
    @Environment(\.swiftlyGlobalScale) private var scale
    @State private var room = CGSize.zero

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGSize.self) { $0.size } action: { room = $0 }
            // flush-ok: the support page is full height on a phone and a window of its own elsewhere (`SupportFrame`).
            .sheet(isPresented: shown, onDismiss: {
                SupportModel.shared.closed()
                SupportFlow.shared.sheetClosed()
            }) {
                SupportGrowPage(model: model, room: CGSize(width: room.width * scale, height: room.height * scale))
            }
    }

    /// Over the page, and over the looks panel when a "Keep" opens it.
    private var shown: Binding<Bool> {
        let support = SupportModel.shared
        return Binding(get: { support.presented && support.overPlace == overPlace }, set: { support.presented = $0 })
    }
}

private struct SupportPresentation: ViewModifier {
    let model: AppModel
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .supportSheet(model: model, overPlace: false)
            .task {
                try? await Task.sleep(for: .seconds(SupportPrompt.quietAfterLaunch + 1))
                ask()
            }
            .onChange(of: model.playerOpen) { _, open in
                guard !open else { return }
                ask()
            }
            .onChange(of: phase) { _, new in
                if new == .active { ask() }
            }
            // A page lies over Start: the sheet waits (`GiftFlow.pagesAboveStart`) and asks again when Start is bare.
            .onChange(of: GiftFlow.shared.pagesAboveStart) { _, depth in
                if depth == 0 { ask() }
            }
    }

    private func ask() {
        guard model.phase == .ready, GiftFlow.shared.pagesAboveStart == 0 else { return }
        SupportModel.shared.evaluate(isPlaying: model.playerOpen)
    }
}
