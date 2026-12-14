import SwiftUI
import SwiftlyDesign

/// **"Ablehnen" asks once.** Seerr takes no reason with a decline, so nothing is asked and nothing is promised:
/// the sheet says what the person will see.
struct DeclineHost: View {
    @Binding var opened: Bool
    let title: String
    let confirm: () -> Void

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: $opened) {
                SwiftlySheetTitle(text: Text("Anfrage ablehnen?"))
                Text(verbatim: title)
                    .font(.app(size: SwiftlyTokens.TypeScale.labelButton.size, weight: .semibold))
                    .foregroundStyle(Theme.font)
                    .lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Theme.edgeSpacing)
                Text("Wer sie gestellt hat, sieht nur „Abgelehnt“.")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontQuiet)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.top, SwiftlyTokens.Spacing.xs)
                    .padding(.bottom, SwiftlyTokens.Spacing.md)
                SwiftlySheetLine()
                Button {
                    opened = false
                    confirm()
                } label: {
                    Text("Ablehnen")
                        .font(.app(size: SwiftlyTokens.TypeScale.labelButton.size, weight: .semibold))
                        .foregroundStyle(Theme.warning)
                        .frame(maxWidth: .infinity, minHeight: Theme.rowHeight)
                }
                .buttonStyle(Theme.PressRow())
                .accessibilityIdentifier("decline-confirm")
                SwiftlySheetLine()
                SwiftlySheetCancel { opened = false }
            }
    }
}
