import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **What Seerr adds to the Home page**, in two sections that sit in the Home row order like any other row
/// (Settings > Darstellung > Startseite): the banner "<Titel> ist da" with Abspielen and a close X plus the
/// manager's "Wartet auf dich" line (`.arrival`), and the "Meine Anfragen" rail (`.requests`).
///
/// Every word and the decision whether anything shows come from the core (`SeerrHomeInfo.show`): without a
/// connection, or with nothing to say, nothing is drawn, not even a heading. The Home page loads this together
/// with its own rows; until Seerr answers, the banner's room of the last start holds a calm skeleton of the card's
/// final shape (`SwiftlySkeletonStack`) that the real card fades in over, and the other parts keep their room blank
/// (`SeerrReserved`), so nothing pops in and pushes the rows down.
struct SeerrHomeBlock: View {
    /// Which section of the core's block this draws.
    enum Part { case arrival, requests }

    let part: Part
    let flow: SeerrHomeFlow
    let model: AppModel
    /// "Abspielen": the library item of the arrived title.
    let play: (_ libraryId: String) -> Void
    /// A tap on a card or its cover: the title's page.
    let open: (_ libraryId: String) -> Void

    @Environment(\.wide) private var wide

    var body: some View {
        // A part with nothing in it is not a view at all, so it adds no gap between the rows.
        if let info = flow.block(model), has(info) {
            VStack(alignment: .leading, spacing: Theme.railsSpacing) {
                if part == .arrival {
                    let pending = info.state == .pending
                    VStack(spacing: SwiftlyTokens.Spacing.md) {
                        if !info.arrivals.isEmpty {
                            ArrivalStack(arrivals: info.arrivals,
                                         expanded: info.arrivalsExpanded,
                                         play: play,
                                         openTitle: open,
                                         close: { flow.dismissArrival($0) },
                                         setExpanded: { flow.setArrivalsExpanded($0) })
                                // **On iPad the card ends with the second "Weiterschauen" tile**, the phone card scaled
                                // to the grid, so "Abspielen" stands near the text instead of at the far window edge
                                .frame(maxWidth: arrivalWidth, alignment: .leading)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .modifier(SeerrReserved(pending: pending))
                                // Pending: the skeleton of the exact final shape sits under the (invisible) cards and
                                // stays until the real ones are opaque, so the card tone never dips in between.
                                .background {
                                    if pending {
                                        SwiftlySkeletonStack.arrival(count: info.arrivals.count, wide: wide)
                                            .transition(.asymmetric(
                                                insertion: .identity,
                                                removal: .opacity.animation(Theme.reveal.delay(SwiftlyTokens.Motion.select.response))))
                                    }
                                }
                                .transition(.opacity)
                                #if DEBUG
                                // Proof hook (Werkzeuge/arrivals-run.sh): `-SwiftlyLiveExpandArrivals <ms>` taps the closed stack open
                                // (the same `setArrivalsExpanded(true)` the tap calls) <ms> after the real cards are in.
                                .task(id: pending) {
                                    let args = ProcessInfo.processInfo.arguments
                                    guard !pending, !info.arrivalsExpanded, info.arrivals.count > 1,
                                          let at = args.firstIndex(of: "-SwiftlyLiveExpandArrivals"), at + 1 < args.count,
                                          let ms = Int(args[at + 1]) else { return }
                                    try? await Task.sleep(for: .milliseconds(ms))
                                    flow.setArrivalsExpanded(true)
                                }
                                #endif
                        }
                        if let attention = info.attention {
                            AttentionLine(attention: attention)
                                .modifier(SeerrReserved(pending: pending))
                        }
                    }
                }
                if part == .requests {
                    requested(info)
                }
            }
            // Pending: the core's blank content of the last shape takes the room, invisible (the banner part shows its
            // skeleton instead, see above).
            .modifier(SeerrReserved(pending: part == .requests && info.state == .pending))
        }
    }

    /// The width of the arrival stack: the whole row on the phone; on iPad two landscape tiles of the row below plus
    /// the page margins (the card carries the margins itself).
    private var arrivalWidth: CGFloat {
        guard wide else { return .infinity }
        return 2 * Theme.railsLandscapeWidth(wide: true) + Theme.tileSpacing + 2 * Theme.margin(wide: true)
    }

    private func has(_ info: SwiftlyCore.SeerrHomeInfo) -> Bool {
        switch part {
        case .arrival: info.arrival != nil || info.attention != nil
        case .requests: !info.rail.isEmpty
        }
    }

    private func requested(_ info: SwiftlyCore.SeerrHomeInfo) -> some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            RailTitle(name: info.railTitle)
                .padding(.horizontal, Theme.margin(wide: wide))
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(info.rail) { card in
                        SeerrTitleLink(card, row: "seerr-requests") {
                            SwiftlyTile(card: card, width: Theme.railsWidth(wide: wide))
                        }
                        .buttonStyle(Theme.PressButton())
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
            .swiftlyNoScrollBars()
            // Room for a tile growing under the pointer (the rail cut the caption and the picture's corners).
            .swiftlyRailHoverRoom()
            .swiftlyNoScrollBars()
            .railPaging(.posters(wide: wide))
        }
    }
}

/// **Several "ist da" notices as a stack** (like the notification stacks of iOS). The state lives in the core
/// (`ArrivalDeck`, `arrivalsExpanded`); this draws the cards by their place in the core's order.
///
/// - Closed: the front card, up to two cards peek out below it (lifted by a shadow, edged by a light hairline, so they
/// read on a dark page) and a small count sits in the front card. A tap on the stack opens it.
/// - Open: every card in a list, each slides to its place a little after the one above it, "Weniger anzeigen" below
/// closes it again. All cards are the same views in both states, so open and close are one interruptible spring.
/// - Dismiss: any card moves away to either side with the finger (`SwipeAwayCard`, scroll physics: 1:1, momentum, rubber
/// band) or with its X; the cards below close the gap with the same spring. The last card closes the block.
/// - Reduce Motion: cards switch place at once, only opacity eases.
private struct ArrivalStack: View {
    let arrivals: [SwiftlyCore.SeerrArrival]
    let expanded: Bool
    let play: (_ libraryId: String) -> Void
    let openTitle: (_ libraryId: String) -> Void
    let close: (_ requestId: Int64) -> Void
    let setExpanded: (_ on: Bool) -> Void

    /// Height of one card (measured from the front card; the cards are the same size).
    @State private var cardHeight: CGFloat = 84

    /// Peek of each card behind, gap in the open list, room of "Weniger anzeigen", and how many cards peek at all.
    private let peek = ArrivalMotion.peek
    private let gap: CGFloat = 8
    private let footer: CGFloat = 44
    private let shownBehind = 2

    private var stacked: Bool { arrivals.count > 1 }
    private var open: Bool { expanded && stacked }
    private var calm: Bool { Theme.motionReduced }

    var body: some View {
        let count = arrivals.count
        ZStack(alignment: .top) {
            ForEach(Array(arrivals.enumerated()), id: \.element.requestId) { index, arrival in
                let behind = open ? 0 : min(index, shownBehind)
                SwipeAwayCard(arrival: arrival,
                              badge: stacked && !open && index == 0 ? count : nil,
                              depth: behind,
                              lifted: stacked && !open && index < shownBehind,
                              play: { play(arrival.libraryId) },
                              // The first tap on a closed stack opens it; after that a tap opens the title.
                              tap: { stacked && !open ? setExpanded(true) : openTitle(arrival.libraryId) },
                              close: { close(arrival.requestId) })
                    // **Its own height, never the stack's.** The notice's button column holds a `Spacer`, so a card
                    // proposed the stack's height (card + closed room) took all of it; that height was measured back
                    // into `cardHeight`, the stack grew by the room again, and so on: an endless layout loop that froze
                    // the app with two or more arrivals (iPad, 99 % CPU in layout).
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { height in
                        if index == 0, height > 0 { cardHeight = height }
                    }
                    .scaleEffect(open ? 1 : 1 - 0.05 * CGFloat(behind), anchor: .bottom)
                    .offset(y: open ? CGFloat(index) * (cardHeight + gap) : CGFloat(behind) * peek)
                    .animation(calm ? nil : ArrivalMotion.spring.delay(stagger(index, of: count)), value: open)
                    .opacity(!open && index > shownBehind ? 0 : 1)
                    .animation(calm ? Theme.reveal : ArrivalMotion.spring.delay(stagger(index, of: count)), value: open)
                    .zIndex(Double(count - index))
                    .allowsHitTesting(open || index == 0)
                    .accessibilityHidden(!open && index != 0)
                    .transition(.opacity)
            }
        }
        .frame(height: height(count), alignment: .top)
        .frame(maxWidth: .infinity, alignment: .top)
        .overlay(alignment: .bottom) { if open { collapseButton } }
        // A tap on the cards peeking out below opens the closed stack. Behind the cards, not around them: the buttons of the
        // front card keep their own clicks.
        .background { Color.clear.contentShape(Rectangle()).onTapGesture { if stacked, !open { setExpanded(true) } } }
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: Text("Alle Meldungen anzeigen")) { if stacked { setExpanded(true) } }
    }

    private func height(_ count: Int) -> CGFloat {
        if open { return CGFloat(count) * cardHeight + CGFloat(count - 1) * gap + footer }
        return cardHeight + (count > 1 ? ArrivalMotion.closedRoom : 0)
    }

    /// Each card follows the one above it by a breath, not more (the whole change stays under a quarter second longer).
    private func stagger(_ index: Int, of count: Int) -> Double {
        calm ? 0 : 0.03 * Double(min(index, 4))
    }

    private var collapseButton: some View {
        Button { setExpanded(false) } label: {
            Text("Weniger anzeigen")
                .font(.app(size: SwiftlyTokens.TypeScale.captionDefault.size, weight: .semibold))
                .foregroundStyle(Theme.fontQuiet)
                .padding(.horizontal, SwiftlyTokens.Spacing.md)
                .frame(height: 32)
                .background(Theme.groupsArea, in: Capsule())
                // 32 drawn, 44 to hit.
                .frame(height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .transition(.opacity)
        .animation(calm ? Theme.reveal : ArrivalMotion.spring.delay(SwiftlyTokens.Motion.pressRowsDelay.response), value: open)
    }
}

/// One arrival card that goes away to either side. **Scroll physics instead of a drag gesture of ours** (same reason as
/// `SwipeRow`): the card sits in a horizontal scroll area between two empty fields, so UIKit decides horizontal against
/// vertical, the card follows the finger 1:1, carries its speed and bounces at the end. Once it has left the area
/// (and the finger is up) the core drops it and the cards below close the gap.
// lint-components: allow swipe-away scroll physics of the arrivals; the package has no swipe card
private struct SwipeAwayCard: View {
    let arrival: SwiftlyCore.SeerrArrival
    let badge: Int?
    let depth: Int
    let lifted: Bool
    let play: () -> Void
    let tap: () -> Void
    let close: () -> Void

    private enum Field: Hashable { case away, card, gone }
    @State private var width: CGFloat = 0
    @State private var offset: CGFloat = 0
    @State private var phase: ScrollPhase = .idle
    @State private var left = false
    /// A finger (or the pointer) moved the card since it last stood in its place. **Only a hand takes a card away**: every
    /// other offset comes from the layout (first frame, a new width, an area that was out of sight) and is put right.
    @State private var moved = false
    /// Where the area stands (see `seat`), and whether it was asked to go back to its place.
    @State private var asked = false
    @State private var position = ScrollPosition(id: Field.card, anchor: .center)
    @Environment(\.wide) private var wide

    /// From this share of the card's width outside the area, the card counts as gone.
    private let leaves: CGFloat = 0.7

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 0) {
                Color.clear.frame(height: 1).containerRelativeFrame(.horizontal).id(Field.away)
                // The same side margin as every other card on the page (`CardView` carried it; the package notice does not).
                ArrivalBanner(arrival: arrival, badge: badge, depth: depth, lifted: lifted, play: play, tap: tap, close: close)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .containerRelativeFrame(.horizontal)
                    .id(Field.card)
                Color.clear.frame(height: 1).containerRelativeFrame(.horizontal).id(Field.gone)
            }
            .scrollTargetLayout()
        }
        .swiftlyNoScrollBars()
        .scrollClipDisabled()
        .scrollTargetBehavior(.viewAligned)
        // The card starts in the middle field, without a scroll animation (a scroll position set after the first frame
        // would slide the card in from the side).
        .defaultScrollAnchor(.center)
        .scrollPosition($position)
        .onScrollGeometryChange(for: [CGFloat].self) { [$0.contentOffset.x, $0.containerSize.width, $0.contentSize.width] } action: { _, new in
            // A new width: the old offset says nothing about a hand any more.
            if abs(new[1] - width) > 1, phase != .interacting { moved = false }
            offset = new[0]
            width = new[1]
            decide()
        }
        .onScrollPhaseChange { _, new in
            phase = new
            if new == .interacting || new == .decelerating { moved = true }
            decide()
        }
        .accessibilityAction(named: Text("Ausblenden")) { close() }
    }

    private func decide() {
        guard !left, width > 0, phase != .interacting else { return }
        if abs(offset - width) < 1 {
            guard phase == .idle else { return }
            moved = false
            // In its place again: the request is done, so the next one is a change (the same request twice moves nothing).
            if asked { asked = false; position = ScrollPosition(idType: Field.self) }
        } else if moved, abs(offset - width) > width * leaves {
            left = true
            Theme.jerk(.lightweight)
            close()
        } else if phase == .idle {
            moved = false
            seat()
        }
    }

    /// **Puts the card back in its place.** The area keeps or loses its offset when its width changes (the iPad's width cap,
    /// a turn, a layout without any width while the page is covered); at offset 0 the empty field shows and the card stands
    /// off to the right with only its edge in the picture. After this layout, not in it: an area that just got its width back
    /// has not laid out its three fields yet, and a move in the same pass ends at 0 again.
    private func seat() {
        DispatchQueue.main.async {
            guard !left, !moved, phase == .idle, width > 0, abs(offset - width) >= 1 else { return }
            asked = true
            position.scrollTo(x: width)
        }
    }
}

/// "<Titel> ist da": a card of the page's group tone with the poster, the core's line, one Abspielen pill and the X.
private struct ArrivalBanner: View {
    let arrival: SwiftlyCore.SeerrArrival
    /// How many cards the closed stack holds (only on its front card).
    var badge: Int?
    /// 0 = in front; behind the front card it grows (a little darker, a light hairline so the edge reads on dark).
    var depth: Int = 0
    /// A shadow below the card, so the card behind it reads as a separate sheet.
    var lifted = false
    let play: () -> Void
    /// A tap on the card or its cover (the pill and the X keep their own taps).
    let tap: () -> Void
    let close: () -> Void
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        SwiftlyNotice(card: arrival.line, caption: "Deine Anfrage", badge: badge,
                      hasPicture: arrival.poster.flatMap { URL(string: $0) } != nil,
                      picture: { Picture(url: arrival.poster.flatMap { URL(string: $0) }, corner: 0) },
                      actionTitle: "Abspielen", actionGlyph: Image(icon: "play.fill", size: 11), action: play,
                      closeGlyph: Image(icon: "xmark", size: 13), closeLabel: "Ausblenden", close: close,
                      tapValue: badge.map { String(localized: "\($0) Meldungen") } ?? "", tap: tap)
            .appParts()
            .background {
                // Reduce Transparency: the stacked cards behind must not shine through.
                if reduceTransparency {
                    RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous).fill(Theme.groupsArea)
                }
            }
            // Behind the front card a card shows its edge only: its poster reached down into that edge as a coloured strip.
            .overlay(
                RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous)
                    .fill(Theme.reason)
                    .overlay(RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous).fill(Theme.groupsArea))
                    .opacity(depth > 0 ? 1 : 0)
                    .allowsHitTesting(false)
            )
            .overlay(
                RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous)
                    .fill(Color.black.opacity(SwiftlyTokens.State.stackStepDim * Double(depth)))
                    .allowsHitTesting(false)
            )
            .overlay(
                RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous)
                    .strokeBorder(SwiftlyTokens.Colors.borderHairline.color.opacity(depth > 0 ? 1 : 0), lineWidth: SwiftlyPartsTheme.rowHairline)
                    .allowsHitTesting(false)
            )
            .shadow(color: SwiftlyTokens.Shadows.small.color.color.opacity(lifted ? 1 : 0), radius: SwiftlyTokens.Shadows.small.blur,
                    y: SwiftlyTokens.Shadows.small.y)
    }
}

/// **The card before it exists**, in the phone's metrics: while Seerr has not answered, the banner's room of the last start
/// (one card, or the stack with its peeking cards) holds the card's own shape (`SwiftlySkeletonStack`). It is laid out by the
/// real, invisible cards on top of it, so it has exactly their size; the real card fades in over it in place.
private extension SwiftlySkeletonStack {
    static func arrival(count: Int, wide: Bool) -> some View {
        GeometryReader { box in
            let card = max(box.size.height - (count > 1 ? ArrivalMotion.closedRoom : 0), 0)
            SwiftlySkeletonStack(
                count: count, cardHeight: card, shownBehind: 2, peek: ArrivalMotion.peek, corner: Theme.cornerCard,
                fill: Theme.groupsArea, barFill: Theme.area, depthTone: .black, hairline: Color.white.opacity(0.12),
                light: Color.white.opacity(0.08), shadow: true,
                bars: SwiftlySkeletonCardBars(
                    poster: SwiftlyNoticeMetric.picture,
                    lines: [CGSize(width: 150, height: 14), CGSize(width: 84, height: 11)],
                    pill: CGSize(width: 92, height: Theme.pillMinHeight), tail: 28, spacing: SwiftlyTokens.Spacing.md,
                    padding: EdgeInsets(top: SwiftlyNoticeMetric.padding, leading: SwiftlyNoticeMetric.padding,
                                        bottom: SwiftlyNoticeMetric.padding, trailing: SwiftlyNoticeMetric.padding)))
                .padding(.horizontal, Theme.margin(wide: wide))
                .frame(width: box.size.width, height: box.size.height, alignment: .top)
        }
    }
}

/// The manager's line: what waits for a decision, leading to the administration page.
private struct AttentionLine: View {
    let attention: SwiftlyCore.SeerrAttention

    var body: some View {
        CardView {
            NavigationLink(value: SeerrAdminRoute()) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    Image(icon: "clock", size: Theme.rowSymbolSize)
                        .font(.app(size: Theme.rowSymbolSize))
                        .frame(width: Theme.rowIconWidth)
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(verbatim: attention.title)
                            .font(.app(size: Theme.rowTitleSize, weight: .medium))
                        Text(verbatim: attention.detail)
                            .font(Theme.small)
                            .foregroundStyle(Theme.fontVeryQuiet)
                    }
                    Spacer(minLength: 0)
                    SeerrCountMark(count: Int(attention.count))
                    Image(icon: "chevron.right", size: 13)
                        .font(.app(size: SwiftlyTokens.TypeScale.captionDefault.size, weight: .semibold))
                        .accessibilityHidden(true)
                }
                .foregroundStyle(Theme.font)
                .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                .padding(.vertical, Theme.rowPadV)
                .frame(minHeight: Theme.rowHeight)
                .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            .accessibilityElement(children: .combine)
        }
    }
}

/// The number on a line that waits for someone (the warning tone, dark text on it, like the tile capsules).
struct SeerrCountMark: View {
    let count: Int

    var body: some View {
        if count > 0 {
            Text(verbatim: count.formatted())
                .font(Theme.badge)
                .monospacedDigit()
                .foregroundStyle(Theme.reason)
                .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                .padding(.vertical, SwiftlyTokens.Spacing.xs)
                .background(Theme.warning, in: Capsule())
                .accessibilityHidden(true)
        }
    }
}
