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

/// **The rare notice at the top of the home page.** No pop-up: a card of the notice family that says Swiftly is
/// free and that supporting is a choice. One tap on the cross closes it; "Unterstützen" opens the support page.
/// Rules (when it shows) are the core's `SupportPrompt`.
struct SupportAsk: View {
    @Environment(\.wide) private var wide

    var body: some View {
        let support = SupportModel.shared
        SwiftlyNotice(card: SupportCopy.cardAsk.localized, hasPicture: false, picture: { EmptyView() },
                      actionTitle: "Unterstützen", action: { support.open() },
                      closeGlyph: Image(icon: "xmark", size: 13), closeLabel: "Ausblenden",
                      close: { withAnimation(Theme.reveal) { support.closeCard() } })
            .appParts()
            .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
            .padding(.horizontal, Theme.margin(wide: wide))
            .transition(.opacity)
    }
}

// MARK: - Presenting

extension View {
    /// **The one place the support sheet hangs**, at the root: every entry point
    /// (heart, settings row, card, the occasional ask) only sets
    /// `SupportModel.presented`.
    ///
    /// Also decides when the notice shows: a minute after launch, after the player closes,
    /// when the app returns to the front. Never with the player open.
    func supportPresentation(model: AppModel) -> some View {
        modifier(SupportPresentation(model: model))
    }
}

private struct SupportPresentation: ViewModifier {
    let model: AppModel
    @Environment(\.scenePhase) private var phase
    func body(content: Content) -> some View {
        @Bindable var support = SupportModel.shared
        content
            // flush-ok: the support sheet is full height (`.presentationDetents([.large])`).
            .sheet(isPresented: rootSheet, onDismiss: {
                support.closed()
                SupportFlow.shared.sheetClosed()
            }) {
                SupportGrowPage(model: model)
            }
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

    /// The support sheet from the root: over the page, and over the looks panel when a
    /// "Keep" opens it.
    private var rootSheet: Binding<Bool> {
        let support = SupportModel.shared
        return Binding(get: { support.presented }, set: { support.presented = $0 })
    }

    private func ask() {
        guard model.phase == .ready, GiftFlow.shared.pagesAboveStart == 0 else { return }
        SupportModel.shared.evaluate(isPlaying: model.playerOpen)
    }
}

#if DEBUG
/// Preview block for debug builds: the new surfaces without days of use.
struct SupportDebugList: View {
    var body: some View {
        let support = SupportModel.shared
        SwiftlySheetLine()
        SwiftlyRow(.value, symbol: "eye", title: Text(verbatim: "Preview (debug)"))
        SwiftlyRow(.navigation, symbol: "rectangle.bottomhalf.inset.filled", title: Text(verbatim: "Show the card now"),
                 action: { support.debugShowCard() })
        SwiftlyRow(.navigation, symbol: "party.popper", title: Text(verbatim: "Show the thank-you sheet now"),
                 action: { support.debugShowThanks() })
        SwiftlyRow(.navigation, symbol: "heart.fill", title: Text(verbatim: "Mark as supporter"),
                 action: { support.debugMarkSupporter() })
        SwiftlyRow(.navigation, symbol: "creditcard", title: Text(verbatim: "Simulate purchases (no App Store)"),
                 value: support.simulatePurchases ? "On" : "Off",
                 action: { support.simulatePurchases.toggle() })
        SwiftlyRow(.navigation, symbol: "icloud.slash", title: Text(verbatim: "Prices unavailable in the sheet"),
                 value: support.forcePricesUnavailable ? "On" : "Off",
                 action: { support.forcePricesUnavailable.toggle() })
        // Halloween before its window: the clock of the looks stands on 26 Oct, and the gift
        // pop-up and What's New can be called up by hand.
        SwiftlyRow(.navigation, symbol: "calendar", title: Text(verbatim: "Halloween season now"),
                 value: LookClock.seasonOverride ? "On" : "Off",
                 action: {
                     LookClock.seasonOverride.toggle()
                     // Switched on: a bat flies at once, to see the effect without waiting.
                     if LookClock.seasonOverride {
                         NotificationCenter.default.post(name: .lookBatNow, object: nil)
                     }
                 })
        SwiftlyRow(.navigation, symbol: "gift", title: Text(verbatim: "Show the gift pop-up now"),
                 action: { GiftFlow.shared.show(.offer(.halloween)) })
        SwiftlyRow(.navigation, symbol: "sparkles", title: Text(verbatim: "Show What's New now"),
                 action: {
                     if let entry = WhatsNewPage.bundled(for: "1.0.8") { GiftFlow.shared.show(.whatsNew(entry)) }
                 })
        SwiftlyRow(.navigation, symbol: "arrow.counterclockwise", title: Text(verbatim: "Reset support state"),
                 action: {
                     support.debugReset()
                     SupportFlow.shared.reset()
                 })
    }
}
#endif
