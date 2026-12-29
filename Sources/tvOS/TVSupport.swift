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

/// **The first row of the "Swiftly" area**: the app icons, the line, "Thank you" for supporters. The settings' own row
/// (`SwiftlyRow`), like its neighbours: a hand-built row had no font of its own (system type) and grew past the group,
/// cutting the mark and the arrow off when focused.
struct TVSupportEntry: View {
    let action: () -> Void

    var body: some View {
        SwiftlyRow(.navigation, mark: TVSupportMark(), markWidth: TVSupportMark.width,
                   title: Text(SupportCopy.supportSwiftly.localized),
                   under: Text(SupportCopy.sayThanks.localized),
                   value: SupportModel.shared.isSupporter ? Text(SupportCopy.thankYou.localized) : nil, action: action)
    }
}

/// The picture of the support row, the iPhone's: the app icons in a fan, for a supporter the icon of their look.
struct TVSupportMark: View {
    static var width: CGFloat { SupportModel.shared.isSupporter ? SwiftlyLookMetric.stackMiddle : SwiftlyIconFanMetric.room(.centred, wide: false).width }

    var body: some View {
        if SupportModel.shared.isSupporter {
            SwiftlyLookCard(look: LookStore.shared.palette.look, size: SwiftlyLookMetric.stackMiddle)
        } else {
            SwiftlyIconFan(icons: SupportLooks.fan, place: .centred)
        }
    }
}

/// **App version, with the supporter mark** (a heart after the number) for supporters: the settings' own value row,
/// like its neighbours.
struct TVVersionEntry: View {
    var body: some View {
        SwiftlyRow(.value, symbol: "info.circle", title: Text("Version"), value: Version.row,
                   trailingSymbol: SupportModel.shared.isSupporter ? "heart.fill" : nil)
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
