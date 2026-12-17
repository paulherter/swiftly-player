import SwiftUI

#if DEBUG
/// Test lever (`SWIFTLY_GLASS_OLD_MOTION`): the motion as it was (the whole glass scaled from 0.94 and the blur radius
/// scrubbed 0 → 1), so the proof shows it failing. Read once: `ProcessInfo.environment` copies the dictionary per call.
private let playerMenuOldMotion = ProcessInfo.processInfo.environment["SWIFTLY_GLASS_OLD_MOTION"] != nil
#else
private let playerMenuOldMotion = false
#endif

// The player's menus as ONE full-screen glass (every menu opens full screen over the picture, "einfach so Vollbild
// und dann dieses Glas"; the sheet from below had too little room and too many curves). Folgen, Untertitel & Ton, Einstellungen
// and the others are the same part with different content: nothing jumps when one turns into another. The levels inside are the
// menu box's (`SwiftlyMenuBox`), so rows, segments and pushed levels are the one menu family.
// Glass only through `swiftlyGlass(.vollbild, ...)` on a shape without corners: no sheen, shadow or gradient of its own.

/// **Mode `.player`, full screen.** Fills the screen it is laid over: the glass edge to edge, a header row (title left, the X
/// right, the safe areas respected in both orientations) and the content below. It opens with a fade and a slight scale of the
/// CONTENT (Reduce Motion: the fade alone); the glass itself is never scaled and never grows: it is laid out at the screen's full
/// size from the first frame and only fades, at its finished blur radius. Scaling or growing the glass showed its edges inside
/// the screen while it opened („sieht man rechts und links die harte Kante“), and scrubbing the blur radius frame by
/// frame re-rendered a full-screen blur per frame on the way out. Opacity and transform only.
///
/// **One X that stays** (closing A: „jetzt gerade animiert sich ja dann doppelt der Schließen-Knopf ein, weil den
/// gibt es ja sowieso im Player“). The X sits exactly on the player's X and is there from the first frame to the last: it neither
/// fades nor scales with the content, so the eye sees one X that now closes the menu. A pushed level puts a round back arrow
/// before its title (`levelTitle`); the X still closes everything. A swipe down on the glass closes too.
public struct SwiftlyPlayerFullMenu<Root: View, Pushed: View>: View {
    private let isOpen: Bool
    private let navigator: SwiftlyMenuNavigator
    private let close: () -> Void
    private let back: () -> Void
    private let contentKey: String
    private let title: Text?
    private let levelTitle: (String) -> Text?
    private let closeLabel: Text
    private let root: Root
    private let pushed: (String) -> Pushed

    /// The menu appears one frame AFTER it is mounted, so opening animates like closing does.
    @State private var shown = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// - `title`: the root's title; `nil` where the content draws its own header (Folgen), which then leaves the X's place free.
    /// - `levelTitle`: the title of a pushed level (by its navigator id), shown after the back arrow.
    /// - `back`: the back arrow of a pushed level.
    public init(isOpen: Bool, navigator: SwiftlyMenuNavigator, close: @escaping () -> Void, back: @escaping () -> Void = {},
                contentKey: String = "", title: Text? = nil, levelTitle: @escaping (String) -> Text? = { _ in nil },
                closeLabel: Text = Text("Schließen"), @ViewBuilder root: () -> Root, @ViewBuilder pushed: @escaping (String) -> Pushed) {
        self.isOpen = isOpen; self.navigator = navigator; self.close = close; self.back = back; self.contentKey = contentKey
        self.title = title; self.levelTitle = levelTitle; self.closeLabel = closeLabel; self.root = root(); self.pushed = pushed
    }

    private var gap: CGFloat { SwiftlyPending.playerSheetHeaderGap }

    private var motion: Animation { reduceMotion ? SwiftlyMotion.reducedFade : (shown ? SwiftlyMotion.sheet : SwiftlyMotion.sheetExit) }
    private var contentScale: CGFloat { reduceMotion || shown ? 1 : (SwiftlyTokens.Motion.menu.scale ?? 1) }

    /// The header shows the root's title, or a pushed level's back arrow and title.
    private var hasHeader: Bool { title != nil || !navigator.path.isEmpty }

    public var body: some View {
        // The outer reader keeps the safe areas (they tell where the notch and the home bar are); the glass itself ignores them.
        GeometryReader { proxy in
            let safe = proxy.safeAreaInsets
            let full = CGSize(width: proxy.size.width + safe.leading + safe.trailing, height: proxy.size.height + safe.top + safe.bottom)
            let side = max(SwiftlyPending.playerMenuSide, safe.leading, safe.trailing)
            #if os(tvOS)
            // The TV's title-safe margin (60 pt) at the top and the bottom: the chips row stood 23 pt from the screen's edge.
            let top = max(CGFloat(60), safe.top)
            let bottomPad = max(CGFloat(60), safe.bottom)
            #else
            let top = max(SwiftlyPending.playerTop, safe.top)
            let bottomPad = max(SwiftlyTokens.Spacing.sheetInset, safe.bottom)
            #endif
            let width = max(0, full.width - 2 * side)
            let header = hasHeader ? SwiftlyPending.playerSheetHeaderHeight + gap : 0
            let inner = max(0, full.height - top - header - bottomPad)
            let content = VStack(spacing: 0) {
                if hasHeader {
                    SwiftlyPlayerSheetHeader(title: title, level: navigator.current.flatMap(levelTitle), levelKey: navigator.current ?? "",
                                             back: back)
                        .contentShape(Rectangle())
                        .modifier(SwipeDownCloses(close: close))
                        .padding(.bottom, gap)
                }
                SwiftlyMenuBox(navigator: navigator, width: width, maxHeight: inner + bottomPad, contentKey: contentKey, framed: false,
                               root: { root }, pushed: pushed)
                    .environment(\.swiftlyMenuBottomInset, bottomPad)
                    .environment(\.swiftlyMenuBleed, side)
                    .environment(\.swiftlyMenuBackInHeader, true)
                    .environment(\.swiftlySheetCentred, min(full.width, full.height) >= SwiftlyPending.playerSheetCentredMinWidth)
                Spacer(minLength: 0)
            }
            .padding(.top, top)
            .padding(.horizontal, side)
            .frame(width: full.width, height: full.height, alignment: .top)
            Group {
                if playerMenuOldMotion {
                    content
                        .swiftlyGlass(.vollbild, in: Rectangle(), blur: shown ? 1 : 0)
                        .opacity(shown ? 1 : 0)
                        .scaleEffect(contentScale)
                } else {
                    ZStack {
                        // The glass: the screen's full size at rest and in flight, fading only. Its empty parts take the swipe down.
                        Color.clear
                            .frame(width: full.width, height: full.height)
                            .swiftlyGlass(.vollbild, in: Rectangle())
                            .opacity(shown ? 1 : 0)
                            .contentShape(Rectangle())
                            .modifier(SwipeDownCloses(close: close))
                        // The content: fade and the menu scale, over the glass.
                        content
                            .opacity(shown ? 1 : 0)
                            .scaleEffect(contentScale)
                    }
                }
            }
            .animation(motion, value: shown)
            // The X: on the player's X, never faded or scaled, so it does not arrive a second time.
            .overlay(alignment: .topTrailing) {
                // Apple TV: no X, the remote's Back closes.
                #if !os(tvOS)
                SwiftlyPlayerSheetClose(label: closeLabel, action: close)
                    .padding(.top, top)
                    .padding(.trailing, side)
                #endif
            }
            .allowsHitTesting(isOpen)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("PlayerFullMenu")
            .accessibilityAddTraits(.isModal)
            .accessibilityAction(.escape, close)
            .ignoresSafeArea()
        }
        .allowsHitTesting(isOpen)
        .onAppear {
            shown = isOpen
            #if DEBUG && (os(iOS) || os(tvOS))
            SwiftlyGlassProbe.shared.mark(isOpen ? "open" : "closed")
            #endif
        }
        .onChange(of: isOpen) { _, now in
            shown = now
            #if DEBUG && (os(iOS) || os(tvOS))
            SwiftlyGlassProbe.shared.mark(now ? "open" : "close")
            #endif
        }
    }
}


/// A swipe down closes (closing A): far enough, or fast enough, and more down than sideways. The TV has no touch:
/// there the remote's Menu button closes, so the modifier does nothing.
private struct SwipeDownCloses: ViewModifier {
    let close: () -> Void
    func body(content: Content) -> some View {
        #if os(tvOS)
        content
        #else
        content.gesture(
            DragGesture(minimumDistance: 12).onEnded { value in
                let down = value.translation.height
                let speed = value.predictedEndTranslation.height - down
                guard down > abs(value.translation.width) * 1.5 else { return }
                if down > SwiftlyPending.playerSheetCloseDistance || speed > SwiftlyPending.playerSheetCloseSpeed * 0.25 { close() }
            }
        )
        #endif
    }
}
