import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

// Music's page frame for the tab roots (Start, Bibliothek, Suche): the pinned header and the top glow. The frame owns
// this chrome (Werkzeuge/lint-frame.py); a page only says its title, what hangs under the title line and which picture
// colours the glow.

/// What every root page shares about its pinned header (draft 7: header row 12 below, content 14 further down).
enum PageHeader {
    /// Space under the header's own 12 pt before the first content (rails, capsules).
    static let contentGap: CGFloat = 14   // token-lint: allow draft 7 header 12 + rails 14
}

/// How the header behaves while the page scrolls under it.
enum PinnedHeaderMode {
    /// Start and Bibliothek: the big title leaves with the finger, the glass stays and the small title comes up in the
    /// middle.
    case away
    /// Suche: the title line and the field stay, the glass comes up under them.
    case stays
}

/// **The tab roots' header is the Player's `SwiftlyPageHeader`**: a safe-area inset of the scroll view (no overlay, no
/// measured height, so the content margin cannot feed back); the package draws the glass, the big title, the small
/// title and the way they follow the finger.
private struct PinnedHeader<Below: View>: ViewModifier {
    let title: String
    let mode: PinnedHeaderMode
    /// The small picture the top glow takes its colour from (`lookGlow`: the supporter's look, or a weaker glow in the
    /// content's colour); nil draws none.
    let glow: URL?
    /// Tint keys of the covers the top glow takes its colour from instead (`CoverGlow`); empty: `glow` decides.
    var glowTints: [String] = []
    let showsRow: Bool
    let below: Below
    /// How far the page has scrolled (the finger's path), held only as far as the header still changes.
    @State private var scrolled: CGFloat = 0

    /// Past this the big title is gone and the small title and the glass are full: nothing is written any more.
    private var reach: CGFloat {
        mode == .away ? SwiftlyTokens.Backdrop.headerCompactFrom + SwiftlyTokens.Backdrop.headerCompactSpan + 44   // token-lint: allow the title row's height on top of the compact fade
                      : 30   // token-lint: allow the Player's 30 pt glass fade
    }

    func body(content: Content) -> some View {
        content
            .pageBounce()
            .lookGlow(image: glowTints.isEmpty ? glow : nil)
            .modifier(CoverGlow(tintKeys: glowTints))
            .onScrollGeometryChange(for: CGFloat.self) {
                $0.contentOffset.y + $0.contentInsets.top
            } action: { _, new in
                let clamped = min(max(new, 0), reach)
                if clamped != scrolled { scrolled = clamped }
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                SwiftlyPageHeader(.tab, scrolled: scrolled, away: mode == .away, showsRow: showsRow,
                                  compact: SwiftlyHeaderCompact(Text(verbatim: title)),
                                  leadingInset: Theme.edgeSpacing, trailingInset: Theme.edgeSpacing,
                                  rowBottom: mode == .stays && showsRow ? 12 : 0) {   // token-lint: allow draft 8 title to field, as the Player's
                    SwiftlyHeaderTitle(Text(verbatim: title))
                        .accessibilityAddTraits(.isHeader)
                } lead: {
                    EmptyView()
                } trail: {
                    AccountCircle()
                } below: {
                    below
                }
            }
    }
}

/// The scroll distance of a pushed page. It lives in an observable box, not in the screen's `@State`: the screen's body
/// never reads it, so a scroll writes 120 times a second only into the small `DeepScrolled` views (header, wash) and not
/// into the whole page with all its rows (hitch measurement 2026-12-05).
@MainActor @Observable final class DeepScroll {
    /// The scroll distance, clamped to the range the header uses (see `trackDeepScroll`), so it stops changing after it.
    var y: CGFloat = 0
    /// The top inset of the scroll view (the pinned header), measured once: the page's wash sits in the scroll content and
    /// is lifted by it to the top of the screen.
    var inset: CGFloat = 0

    /// Past this the small title and the glass are full (title fade to its end, plus the title row's height).
    static var headerReach: CGFloat {
        SwiftlyTokens.Backdrop.headerCompactFrom + SwiftlyTokens.Backdrop.headerCompactSpan + 44   // token-lint: allow the title row's height on top of the compact fade
    }
}

/// What the deep page reads from its scroll view: the distance clamped to `0...reach` and the top inset.
private struct DeepScrollSample: Equatable {
    var y: CGFloat
    var inset: CGFloat
}

/// Reads a `DeepScroll` for its content only, clamped at the top (no negative values while the page bounces).
struct DeepScrolled<Content: View>: View {
    let scroll: DeepScroll
    @ViewBuilder let content: (CGFloat) -> Content
    var body: some View { content(max(scroll.y, 0)) }
}

extension View {
    /// Every page scrolls vertically with a bounce, even with three rows.
    /// The default only bounces when the content is taller than the screen; the page frames set this once for all pages.
    func pageBounce() -> some View { scrollBounceBehavior(.always, axes: .vertical) }

    /// Writes the page's scroll distance into `scroll` (see `DeepScroll`), clamped to `0...reach` (the range the header
    /// still changes in) and only when it changed, so a long scroll past it writes nothing. The default `reach` is the plain
    /// deep header's; the artist page passes the photo's height on top.
    func trackDeepScroll(_ scroll: DeepScroll, reach: CGFloat = DeepScroll.headerReach) -> some View {
        onScrollGeometryChange(for: DeepScrollSample.self) {
            DeepScrollSample(y: min(max($0.contentOffset.y + $0.contentInsets.top, 0), reach), inset: $0.contentInsets.top)
        } action: { _, new in
            if scroll.y != new.y { scroll.y = new.y }
            if scroll.inset != new.inset { scroll.inset = new.inset }
        }
    }

    /// The page's wash as the background of the scroll content, so it scrolls with the compositor and no main-thread write
    /// per frame moves it. Lifted by the scroll view's top inset to sit at the top of the screen as before; the colour
    /// `fill` continues above it so a pull-down bounce never shows the page ground.
    func deepWash<W: View>(_ scroll: DeepScroll, fill: Color, @ViewBuilder wash: () -> W) -> some View {
        modifier(DeepWashBackground(scroll: scroll, fill: fill, wash: wash()))
    }

    /// `deepPageHeader` that follows a `DeepScroll` without the screen reading it.
    func deepPageHeader<Trail: View>(title: String?, scroll: DeepScroll, back: @escaping () -> Void,
                                     @ViewBuilder trail: @escaping () -> Trail) -> some View {
        pageBounce().safeAreaInset(edge: .top, spacing: 0) {
            DeepScrolled(scroll: scroll) { DeepPageHeader(title: title, scrolled: $0, back: back, trail: trail) }
        }
    }

    /// Pins the tab root's header (title, account circle, `below`) to the top of a scroll view; the content scrolls under
    /// it. `glow` is the picture the page's top glow takes its colour from.
    func pinnedHeader<Below: View>(_ title: String, mode: PinnedHeaderMode = .away, glow: URL? = nil, showsRow: Bool = true,
                                   @ViewBuilder below: () -> Below) -> some View {
        modifier(PinnedHeader(title: title, mode: mode, glow: glow, showsRow: showsRow, below: below()))
    }

    func pinnedHeader(_ title: String, mode: PinnedHeaderMode = .away, glow: URL? = nil) -> some View {
        pinnedHeader(title, mode: mode, glow: glow) { EmptyView() }
    }

    /// The tab root's header with the top glow in the colour of the covers under `glowTints` (see `CoverGlow`).
    func pinnedHeader(_ title: String, glowTints: [String]) -> some View {
        modifier(PinnedHeader(title: title, mode: .away, glow: nil, glowTints: glowTints, showsRow: true, below: EmptyView()))
    }
}

// MARK: - Deep pages (Album, Künstler, Playlist, Lieblingssongs)

/// **The header of a deep page is the Player's pushed `SwiftlyPageHeader`**: the way back and the page's own buttons stay pinned, the glass comes up with the scroll and
/// the page's name fades in as the small centred title. The big name stands in the page's head, so the header shows no
/// title row of its own (`showsRow: false`).
struct DeepPageHeader<Trail: View>: View {
    /// The page's name for the small title; `nil` while the page is not loaded.
    let title: String?
    /// How far the page has scrolled (the finger's path).
    let scrolled: CGFloat
    let back: () -> Void
    @ViewBuilder let trail: Trail

    var body: some View {
        SwiftlyPageHeader(.pushed, scrolled: scrolled, showsRow: false, stacked: true,
                          compact: title.map { SwiftlyHeaderCompact(Text(verbatim: $0)) },
                          leadingInset: Theme.backInset, trailingInset: Theme.backInset, bottom: 0) {
            EmptyView()
        } lead: {
            SwiftlyBackButton(perform: back)
                .accessibilityIdentifier("page-back")
        } trail: {
            trail
        } below: {
            EmptyView()
        }
    }
}

extension View {
    /// Pins the deep page's header to the top of a scroll view; the content scrolls under its glass.
    func deepPageHeader<Trail: View>(title: String?, scrolled: CGFloat, back: @escaping () -> Void,
                                     @ViewBuilder trail: () -> Trail) -> some View {
        pageBounce().safeAreaInset(edge: .top, spacing: 0) {
            DeepPageHeader(title: title, scrolled: scrolled, back: back, trail: trail)
        }
    }
}

// MARK: - Top glow from the covers

/// **The top glow of a tab root in the colour of the covers it shows**. The colour is the core's tint of the cover (`CoverTintFeeder`), the same one the
/// cover's page, the mini player and the player take, so the glow matches the covers; the picture's hue histogram
/// (`lookGlow(image:)`, `ImageTone`) painted any small coloured patch at a fixed saturation. A look with a glow of its own
/// wins, as with `lookGlow`. Only this modifier reads the tints: a tint arriving re-runs it, not the page. A tint the core
/// knows is there on the first frame; one that arrives later fades in with the glow's own reveal.
struct CoverGlow: ViewModifier {
    let tintKeys: [String]
    /// Only the first 300 pt count, as `lookGlow`: by then the glow is gone.
    @State private var scrolled: CGFloat = 0

    /// No branch around `content`: the grid fills after the page appeared, and a branch would rebuild the scroll view.
    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: CGFloat.self) { geometry in
                tintKeys.isEmpty ? 0 : ((min(max(geometry.contentOffset.y + geometry.contentInsets.top, 0), 300) / 12).rounded() * 12)   // token-lint: allow as lookGlow, in 12 pt steps
            } action: { _, new in
                if new != scrolled { scrolled = new }
            }
            .background(alignment: .top) { layer }
    }

    @ViewBuilder private var layer: some View {
        if !tintKeys.isEmpty, LookStore.shared.palette.glow.opacity <= 0 {
            let tone = Self.tone(of: Self.strongest(tintKeys.map { CoverTintFeeder.shared.tint(for: $0) }))
            SwiftlyPageBackdrop(.home, scrolled: scrolled,
                                glow: SwiftlyBackdropGlow(tone: tone ?? Theme.reason,
                                                          strength: tone == nil ? 0 : SwiftlyTokens.Glow.content))
                .animation(Theme.motionReduced ? Theme.fadeReduced : .smooth(duration: SwiftlyTokens.Motion.glowFade.response),
                           value: tone)
        }
    }

    /// The most colourful of the tints (the core's dominant chroma, already scaled down for grey covers); the first one wins
    /// a tie. `nil` while none is known.
    static func strongest(_ tints: [CoverTint?]) -> CoverTint? {
        tints.compactMap { $0 }.enumerated().max { ($0.element.chroma, -$0.offset) < ($1.element.chroma, -$1.offset) }?.element
    }

    /// The glow's colour: the cover's hue and saturation (from the album head's `headerTop`), at a glow's brightness, the
    /// saturation capped like the content glow's. A grey cover gives a near-white, quiet glow, not a loud hue.
    static func tone(of tint: CoverTint?) -> Color? {
        guard let tint else { return nil }
        let rgb = tint.headerTop
        var hue: CGFloat = 0, saturation: CGFloat = 0, brightness: CGFloat = 0, alpha: CGFloat = 0
        UIColor(red: CGFloat(rgb.r) / 255, green: CGFloat(rgb.g) / 255, blue: CGFloat(rgb.b) / 255, alpha: 1)
            .getHue(&hue, saturation: &saturation, brightness: &brightness, alpha: &alpha)
        // lint-components: allow data colour: the hue of the cover's tint, not a UI colour
        return Color(hue: Double(hue), saturation: min(Double(saturation), SwiftlyTokens.Backdrop.glowContentSaturation), brightness: 1)
    }
}


/// See `View.deepWash`. Reads only `scroll.inset`, which changes once, so the scroll itself re-runs nothing here.
struct DeepWashBackground<W: View>: ViewModifier {
    let scroll: DeepScroll
    let fill: Color
    let wash: W

    func body(content: Content) -> some View {
        content
            .frame(maxWidth: .infinity)
            .background(alignment: .top) {
                wash
                    .overlay(alignment: .top) { fill.frame(height: 800).offset(y: -800) }   // token-lint: allow bounce cover above the wash
                    .offset(y: -scroll.inset)
            }
    }
}
