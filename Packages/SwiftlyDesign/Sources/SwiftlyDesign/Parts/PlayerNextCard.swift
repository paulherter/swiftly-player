import SwiftUI

// The next-episode card of the player (v2 `.nx`): one glass card, the still and two lines on top, two pills under them.
// Glass only through `swiftlyGlass`. The still itself is drawn by the player (it zooms into the picture when the next
// episode starts), so the card leaves its space free and only reports where it is.

public struct SwiftlyPlayerNextCard: View {
    private let kicker: Text
    private let title: String
    private let endLabel: Text
    private let playLabel: Text
    private let playHint: Text
    private let fill: ((Date) -> Double)?
    private let onEnd: () -> Void
    private let onPlay: () -> Void
    @Environment(\.swiftlyMenuLook) private var look

    /// - `endLabel`: the quiet pill ("Abspann": stay with the credits); `playLabel`: the filled pill ("In 10 s": start now).
    /// - `fill`: how much of the countdown has run at a date (0...1); `nil` without a countdown.
    public init(kicker: Text, title: String, endLabel: Text, playLabel: Text, playHint: Text, fill: ((Date) -> Double)?,
                onEnd: @escaping () -> Void, onPlay: @escaping () -> Void) {
        self.kicker = kicker; self.title = title; self.endLabel = endLabel; self.playLabel = playLabel
        self.playHint = playHint; self.fill = fill; self.onEnd = onEnd; self.onPlay = onPlay
    }

    /// The card's size for a width; the height is fixed by its content.
    public static var height: CGFloat {
        SwiftlyPending.playerNextPad * 3 + SwiftlyPending.playerNextThumbHeight + SwiftlyPlayerTheme.pillHeight
    }

    /// The card's width between the page margins of a screen: its own, less only where the screen is narrower.
    public static func width(safeWidth: CGFloat, page: CGFloat) -> CGFloat {
        min(SwiftlyPending.playerNextWidth, safeWidth - 2 * page)
    }

    public var body: some View {
        let pad = SwiftlyPending.playerNextPad
        VStack(alignment: .leading, spacing: pad) {
            HStack(spacing: pad) {
                Color.clear.frame(width: SwiftlyPending.playerNextThumbWidth, height: SwiftlyPending.playerNextThumbHeight)
                VStack(alignment: .leading, spacing: 0) {
                    kicker.partFont(SwiftlyPending.playerNextKicker)
                        .foregroundStyle(SwiftlyPending.playerSheetDim.color)
                    Text(verbatim: title).partFont(SwiftlyPending.playerNextTitle)
                        .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                }
                .lineLimit(1)
                Spacer(minLength: 0)
            }
            HStack(spacing: SwiftlyPending.playerControlGap) {
                Button(action: onEnd) {
                    endLabel.partFont(SwiftlyPending.playerNextPill)
                        .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                        .frame(maxWidth: .infinity)
                        .frame(height: SwiftlyPlayerTheme.pillHeight)
                        .background(SwiftlyPending.playerSheetFillQuiet.color, in: Capsule())
                        .contentShape(Capsule())
                }
                .buttonStyle(.swiftlyPress(.standard))
                Button(action: onPlay) {
                    HStack(spacing: SwiftlyPlayerTheme.pillGlyphGap) {
                        look.icon("play.fill", 16).font(.system(size: SwiftlyTokens.Size.nextCardGlyphFont, weight: .semibold))
                        playLabel.partFont(SwiftlyPending.playerNextPill).monospacedDigit()
                    }
                    .foregroundStyle(SwiftlyPending.playerNextPillInk.color)
                    .frame(maxWidth: .infinity)
                    .frame(height: SwiftlyPlayerTheme.pillHeight)
                    .background {
                        ZStack(alignment: .leading) {
                            SwiftlyPending.playerNextPillFill.color
                            if let fill { SkipPillFill(fill: fill, color: .white) }
                        }
                        .clipShape(Capsule())
                    }
                    .contentShape(Capsule())
                }
                .buttonStyle(.swiftlyPress(.standard))
                .accessibilityValue(playHint)
            }
        }
        .padding(pad)
        .frame(maxWidth: SwiftlyPending.playerNextWidth)
        .swiftlyGlass(.menue, in: RoundedRectangle(cornerRadius: SwiftlyPending.playerNextRadius, style: .continuous))
    }
}
