import JellyfinKit
import StoreKit
import SwiftUI
import SwiftlyDesign

// **"Support Swiftly" on Apple TV.** Derived from `Sources/Shared/SupportViews.swift`
// (iPhone leads). The rules from App Review carry over unchanged: nothing is locked,
// "Maybe later" is as visible as a tip, the entry in Settings is always there, and
// there is no other way to pay than the App Store.
//
// What differs is distance and input. Focus is not a choice on a remote, so a press
// on a tip buys right away (the system dialog is the confirmation), and the sheet
// is a full page. The sheet is never pushed on the TV: only the card asks.

// MARK: - Settings entries

/// **The first row of the "Swiftly" area**: the heart, the line, "Thank you" for supporters. The settings' own row
/// (`SwiftlyRow`), like its neighbours: a hand-built row had no font of its own (system type) and grew past the group,
/// cutting the heart and the arrow off when focused.
struct TVSupportEntry: View {
    let action: () -> Void

    var body: some View {
        SwiftlyRow(.navigation, symbol: "heart.fill", title: Text(SupportCopy.supportSwiftly.localized),
                   under: Text(SupportCopy.sayThanksFreeForAll.localized),
                   value: SupportModel.shared.isSupporter ? SupportCopy.thankYou.localized : nil, action: action)
    }
}

/// **App version, with the supporter mark** (accent heart) for supporters.
struct TVVersionEntry: View {
    @Environment(\.settingsLook) private var look
    var body: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
            EntrySymbol(icon: "info.circle")
            Text("Version").font(.app(size: 30, weight: .medium))  // lint-components: allow tv type role pending (Design)
            Spacer(minLength: 40)
            if SupportModel.shared.isSupporter {
                Image(icon: "heart.fill")
                    .font(.app(size: 24))  // lint-components: allow tv type role pending (Design)
                    .foregroundStyle(Theme.accent)
                    .accessibilityHidden(true)
                Text(SupportCopy.supporterBadge.localized)
                    .font(Theme.button)
                    .foregroundStyle(Theme.fontQuiet)
            }
            Text(Version.row).font(Theme.button).foregroundStyle(Theme.fontQuiet)
        }
        .foregroundStyle(Theme.font)
        .padding(.horizontal, look ? 0 : 26)
        .frame(height: Theme.rowsHeight)
        .accessibilityElement(children: .combine)
    }
}

/// **The small heart on the profile picture**, bottom right, supporters only. A ring
/// in the background color separates it from the picture.
struct TVSupporterAvatarBadge: ViewModifier {
    let size: CGFloat

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottomTrailing) {
            if SupportModel.shared.isSupporter {
                Image(icon: "heart.fill")
                    .font(.app(size: size * 0.2, weight: .semibold))
                    .foregroundStyle(Theme.accent)
                    .padding(size * 0.06)
                    .background(Theme.reason, in: Circle())
                    .offset(x: size * 0.04, y: size * 0.04)
                    .accessibilityLabel(Text(SupportCopy.supporterBadge.localized))
            }
        }
    }
}

// MARK: - Presenting

extension View {
    /// **The one place the support page hangs on `presented`**, at the root. Settings
    /// uses its own local flag, so two covers never share one binding. On the TV nothing asks
    /// by itself: the page opens only from Settings.
    func tvSupportPresentation(model: AppModel) -> some View {
        modifier(TVSupportPresentation(model: model))
    }
}

private struct TVSupportPresentation: ViewModifier {
    let model: AppModel

    func body(content: Content) -> some View {
        @Bindable var support = SupportModel.shared
        // While the gift page is up, the support page goes over that one (see `TVGiftView`).
        let shown = Binding(get: { support.presented && GiftFlow.shared.stage == nil },
                            set: { if !$0 { support.presented = false } })
        content
            .fullScreenCover(isPresented: shown, onDismiss: {  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
                support.closed()
                SupportFlow.shared.sheetClosed()
            }) {
                TVSupportPage(model: model)
            }
    }
}
