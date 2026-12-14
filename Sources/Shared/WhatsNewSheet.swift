import JellyfinKit
import SwiftUI
import SwiftlyDesign
import struct SwiftlyCore.WhatsNewLine

/// **"What's new": once after an update, filled from `whatsnew/<version>.json`.**
///
/// Kept plain on purpose, so every future version looks right without touching this view:
/// a small version line, the title, three to five entries, an optional gift card, one main
/// button. The entry symbols are SF Symbols in one size, one weight, monochrome; no tiles,
/// no colors, no illustrations. Values: `Notizen/Supporter/WHATS-NEW-SYSTEM.md`,
/// "Umgesetzt (iOS)".
///
/// Lives in the gift sheet (`GiftFlow`), so it never meets another sheet from below.
/// Included in the iPhone/iPad and Mac targets.
struct WhatsNewPane: View {
    let entry: WhatsNewPage
    /// The gift of the entry can still be picked up (in its window, not owned).
    let giftAvailable: Bool
    let icon: Namespace.ID

    private var gift: Look? { giftAvailable ? entry.giftLook : nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Neu in Version \(entry.version)")
                .giftFont(13, .semibold)
                .foregroundStyle(Theme.fontVeryQuiet)
                .padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm)
            Text(verbatim: entry.title)
                .giftFont(28, .bold)
                .foregroundStyle(Theme.font)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, SwiftlyTokens.Spacing.xs)

            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.page) {
                ForEach(entry.lines.indices, id: \.self) { index in
                    row(entry.lines[index])
                }
            }
            .padding(.top, SwiftlyTokens.Spacing.xl)

            if let gift {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    SwiftlyLookCard(look: gift, size: 44)
                        .matchedGeometryEffect(id: "gift", in: icon)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(verbatim: gift.name)
                            .giftFont(15, .semibold)
                            .foregroundStyle(Theme.font)
                        Text("Geschenk, bleibt für immer in deiner Sammlung")
                            .giftFont(13)
                            .foregroundStyle(Theme.fontVeryQuiet)
                    }
                    Spacer(minLength: 0)
                }
                .padding(SwiftlyTokens.Spacing.md)
                .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
                .padding(.top, SwiftlyTokens.Spacing.xl)
            }

            Spacer(minLength: 16)

            VStack(spacing: SwiftlyTokens.Spacing.sm) {
                Button(action: primary) { Text(primaryTitle) }
                    .buttonStyle(.primary(lockedArea: Theme.raised))
                if gift != nil {
                    Button { GiftFlow.shared.close() } label: { Text("Nicht jetzt") }
                        .buttonStyle(.secondary(area: Theme.raised))
                }
            }
        }
        .padding(.horizontal, Theme.sheetInset)
        .padding(.bottom, SwiftlyTokens.Spacing.lg)
        .closeCorner { GiftFlow.shared.close() }
    }

    /// One entry: the symbol in a fixed 28 pt square, centered on the text block beside it
    /// (the line when there is one, both lines when there are two). `firstTextBaseline`
    /// put the symbol's baseline on the title's and so the symbol above the middle.
    private func row(_ item: WhatsNewLine) -> some View {
        HStack(alignment: .center, spacing: SwiftlyTokens.Spacing.md) {
            Image(icon: item.symbol, size: 19)
                .font(.app(size: SwiftlyTokens.TypeScale.labelAccount.size, weight: .regular))
                .symbolRenderingMode(.monochrome)
                .foregroundStyle(Theme.font)
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: item.title)
                    .giftFont(15, .semibold)
                    .foregroundStyle(Theme.font)
                if let detail = item.detail {
                    Text(verbatim: detail)
                        .giftFont(13)
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private var primaryTitle: LocalizedStringKey {
        // Without the gift (window over, or picked up already) "Grab it" has nothing to do.
        switch gift == nil && entry.primaryLabel == "grab" ? "continue" : entry.primaryLabel {
        case "grab": "Hol ihn dir"
        case "try": "Ausprobieren"
        case "tryLook": "Look ausprobieren"
        default: "Verstanden"
        }
    }

    private func primary() {
        let action = entry.primaryAction
        if action.hasPrefix("applyLook:"), let gift {
            GiftFlow.shared.grab(gift)
        } else if action == "open:looks" {
            GiftFlow.shared.openLooks()
        } else {
            GiftFlow.shared.close()
        }
    }
}
