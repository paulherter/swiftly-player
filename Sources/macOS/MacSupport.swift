import AppKit
import JellyfinKit
import StoreKit
import SwiftUI
import SwiftlyDesign

// **"Support Swiftly" on the Mac.** Derived from `Sources/Shared/SupportViews.swift`
// (iPhone leads); what is asked and when lives in the package and `SupportModel`.
// Deviations are only for pointer, keyboard and window size: a fixed-size sheet,
// Esc on "Maybe later", hover on the buttons, the Dock icon instead of alternate icons.
//
// The App Review rules hold here as well: nothing is locked, "Maybe later" is as
// visible as the purchase (same height and width, directly below), nothing is
// preselected, and support is always reachable from Settings.

// MARK: - Buttons

/// Primary (white) and secondary (filled area) with the same height and width, so the
/// two choices weigh the same. Hover and press follow the other Mac buttons.
// lint-components: allow Mac press/hover look; shared-name shim for Sources/Shared, DimPressStyle.mac differs
private struct SupportButtonStyle: ButtonStyle {
    let primary: Bool

    func makeBody(configuration: Configuration) -> some View {
        StyledLabel(configuration: configuration, primary: primary)
    }

    /// A view of its own, because hover is view state and a style is not a view.
    private struct StyledLabel: View {
        let configuration: ButtonStyleConfiguration
        let primary: Bool
        @Environment(\.isEnabled) private var enabled
        @State private var hovers = false

        var body: some View {
            configuration.label
                .font(Theme.listTitle)
                .frame(maxWidth: .infinity)
                .frame(height: Theme.primaryButtonHeight)
                .foregroundStyle(primary ? (enabled ? Theme.onAccent : Theme.fontVeryQuiet) : Theme.font)
                .background(fill, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
                .contentShape(Rectangle())
                .scaleEffect(configuration.isPressed && !Theme.motionReduced ? 0.97 : 1)
                .onHover { hovers = $0 && enabled }
                .animation(Theme.timeFloat, value: hovers)
        }

        private var fill: Color {
            if primary {
                guard enabled else { return Theme.area }
                return hovers ? Theme.primaryButtonHovers : Theme.font
            }
            return hovers ? Theme.pressedArea : Theme.area
        }
    }
}

// MARK: - Entry points

/// Heart and "Supporter" next to the version, supporters only. The heart carries the
/// accent: being a supporter is a state.
struct MacSupporterMark: View {
    var body: some View {
        if SupportModel.shared.isSupporter {
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                Image(icon: "heart.fill")
                    .foregroundStyle(Theme.accent)
                    .accessibilityHidden(true)
                Text(SupportCopy.supporterBadge.localized)
                    .foregroundStyle(Theme.fontQuiet)
            }
            .font(Theme.small)
            .accessibilityElement(children: .combine)
        }
    }
}

/// The small heart on the avatar, bottom right. The ring in the card color separates
/// it from the picture.
struct MacSupporterAvatarBadge: ViewModifier {
    let size: CGFloat
    /// Only on the account signed in here; the status belongs to this device.
    var shown = true

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottomTrailing) {
            if shown, SupportModel.shared.isSupporter {
                Image(icon: "heart.fill")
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

/// **The settings group "Swiftly"**: always here from the first launch on, it is the
/// entry App Review is pointed to. Like on iPhone: icons come with the looks.
struct MacSupportSettingsGroup: View {
    #if DEBUG
    /// Parity renders only: the debug rows below do not exist in release builds.
    nonisolated(unsafe) static var snapshotWithoutDebugRows = false
    #endif

    var body: some View {
        let support = SupportModel.shared
        SettingGroup(title: "Swiftly") {
            SwiftlyRow(.action, symbol: "heart.fill",
                      title: Text(SupportCopy.supportSwiftly.localized),
                      under: Text(SupportCopy.sayThanks.localized),
                      value: support.isSupporter ? SupportCopy.thankYou.localized : nil,
                      action: { support.open() })
                .padding(SwiftlyTokens.Spacing.lg)
            #if DEBUG
            if !Self.snapshotWithoutDebugRows {
            SwiftlySheetLine().padding(.leading, Theme.separatorInsetCard)
            SwiftlyRow(.value, symbol: "eye", title: Text(verbatim: "Preview (debug)"))
            SwiftlyRow(.action, symbol: "rectangle.bottomhalf.inset.filled", title: Text(verbatim: "Show the card now"),
                      action: { support.debugShowCard() })
            SwiftlyRow(.action, symbol: "party.popper", title: Text(verbatim: "Show the thank-you sheet now"),
                      action: { support.debugShowThanks() })
            SwiftlyRow(.action, symbol: "heart.fill", title: Text(verbatim: "Mark as supporter"),
                      action: { support.debugMarkSupporter() })
            SwiftlyRow(.action, symbol: "creditcard", title: Text(verbatim: "Simulate purchases (no App Store)"),
                      value: support.simulatePurchases ? "On" : "Off",
                      action: { support.simulatePurchases.toggle() })
            SwiftlyRow(.action, symbol: "icloud.slash", title: Text(verbatim: "Prices unavailable in the sheet"),
                      value: support.forcePricesUnavailable ? "On" : "Off",
                      action: { support.forcePricesUnavailable.toggle() })
            SwiftlyRow(.action, symbol: "calendar", title: Text(verbatim: "Halloween season now"),
                      value: LookClock.seasonOverride ? "On" : "Off",
                      action: {
                          LookClock.seasonOverride.toggle()
                          if LookClock.seasonOverride {
                              NotificationCenter.default.post(name: .lookBatNow, object: nil)
                          }
                      })
            SwiftlyRow(.action, symbol: "gift", title: Text(verbatim: "Show the gift pop-up now"),
                      action: { GiftFlow.shared.show(.offer(.halloween)) })
            SwiftlyRow(.action, symbol: "sparkles", title: Text(verbatim: "Show What's New now"),
                      action: {
                          if let entry = WhatsNewPage.bundled(for: "1.0.8") { GiftFlow.shared.show(.whatsNew(entry)) }
                      })
            SwiftlyRow(.action, symbol: "arrow.counterclockwise", title: Text(verbatim: "Reset support state"),
                      action: {
                          support.debugReset()
                          SupportFlow.shared.reset()
                      })
            }
            #endif
        }
    }
}

// MARK: - Presenting

extension View {
    /// **The one place the support sheet hangs**, at the root: every entry point only
    /// sets `SupportModel.presented`. Also decides when to ask: a minute after launch,
    /// after the player closes, when the app returns to the front. Never with the
    /// player open, never in the same moment as the rating prompt or the Discord hint.
    func macSupportPresentation(model: AppModel) -> some View {
        modifier(MacSupportPresentation(model: model))
    }
}

private struct MacSupportPresentation: ViewModifier {
    let model: AppModel
    func body(content: Content) -> some View {
        @Bindable var support = SupportModel.shared
        content
            // lint-components: allow support sheet is hosted by this window, not a new sheet type
            .sheet(isPresented: $support.presented, onDismiss: {
                support.closed()
                SupportFlow.shared.sheetClosed()
            }) {
                // The same sheet as on iPhone, in a 480 pt window sheet.
                SupportGrowPage(model: model)
                    .frame(width: 480, height: 660)
            }
            .task {
                try? await Task.sleep(for: .seconds(SupportPrompt.quietAfterLaunch + 1))
                ask()
            }
            .onChange(of: model.playerOpen) { _, open in
                guard !open else { return }
                // The card may appear behind the closing player; the sheet waits.
                ask()
            }
            // Not scenePhase: on the Mac it does not follow the app being frontmost.
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
                ask()
            }
            // A page (settings, profile, a title) lies over Start: the sheet waits (`GiftFlow.pagesAboveStart`) and asks again
            // when the window is bare.
            .onChange(of: GiftFlow.shared.pagesAboveStart) { _, depth in
                if depth == 0 { ask() }
            }
    }

    private func ask() {
        guard model.phase == .ready, GiftFlow.shared.pagesAboveStart == 0 else { return }
        #if DEBUG
        // Proof hook: `-SwiftlyNoSupportAsk` keeps the ask off the window capture of a running-app proof.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyNoSupportAsk") { return }
        #endif
        SupportModel.shared.evaluate(isPlaying: model.playerOpen)
    }
}


/// **The bat layer on the Mac home page**: the shared `BatLayer`, fed with what the Mac
/// knows (window in front, Reduce Motion, Low Power Mode).
struct MacBatLayer: View {
    let playing: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var active = NSApp?.isActive ?? true
    @State private var lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled

    var body: some View {
        BatLayer(playing: playing, foreground: active, reduceMotion: reduceMotion, lowPower: lowPower)
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in active = true }
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didResignActiveNotification)) { _ in active = false }
            .onReceive(NotificationCenter.default.publisher(for: .NSProcessInfoPowerStateDidChange)) { _ in
                lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
            }
    }
}

// MARK: - Notice

/// **The rare notice at the top of the home page**, the Mac twin of the shared `SupportAsk`: the same notice card and
/// rules (the core's `SupportPrompt`), kept to a form width instead of the phone's reading width.
struct SupportAsk: View {
    var body: some View {
        let support = SupportModel.shared
        SwiftlyNotice(card: SupportCopy.cardAsk.localized, hasPicture: false, picture: { EmptyView() },
                      actionTitle: "Unterstützen", action: { support.open() },
                      closeGlyph: Image(icon: "xmark", size: 13), closeLabel: "Ausblenden",
                      close: { withAnimation(Theme.reveal) { support.closeCard() } })
            .frame(maxWidth: Theme.formWidth + 60, alignment: .leading)
            .transition(.opacity)
    }
}
