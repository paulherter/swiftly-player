import SwiftUI

/// The small label at the top of the picture while a hold on it runs the film at 2x (iPhone, iPad, Mac): the same
/// capsule as the time over the scrubber preview. On Apple TV the sizes are the player's own (the offer pill's icon,
/// `Theme.body`, the hint's padding).
struct HoldPill: View {
    #if os(tvOS)
    private let gap: CGFloat = 14, iconSize: CGFloat = 28, across: CGFloat = 28, down: CGFloat = 14
    private let font = Theme.body.monospacedDigit()
    #else
    private let gap: CGFloat = 5, iconSize: CGFloat = 12, across: CGFloat = 12, down: CGFloat = 6
    private let font = Font.app(size: CGFloat(SwiftlyDesignTokens.Desktop.textLabelTileCaptionSize), weight: .semibold).monospacedDigit()   // token label.tile-caption
    #endif

    var body: some View {
        HStack(spacing: gap) {
            Image(icon: "forward.fill", size: iconSize)
            Text(verbatim: "2×").font(font)
        }
        .foregroundStyle(Theme.font)
        .padding(.horizontal, across)
        .padding(.vertical, down)
        .background(Capsule().fill(Theme.reason.opacity(0.82)))
    }
}
