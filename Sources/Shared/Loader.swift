import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

// Small pieces every app compiles, whichever Style file it uses: the Player's iPhone, TV and
// Mac targets compile their own Style.swift (or the shared kit), so these live apart.

/// **How far the home page has scrolled, outside the page.**
///
/// As `@State` in `HomeView` every scroll step rebuilt the whole page. As an
/// observed object, only the views that actually read `value` are rebuilt: the
/// header.
@Observable
final class ScrollDistance {
    var value: CGFloat = 0

    /// **Only write when someone sees it.** The detail header varies between 150 and
    /// 220 pt; beyond that and for fractions of a point the value stays put and
    /// nobody is rebuilt. The bounds themselves are always reached so the header
    /// never stops half-way.
    func setDown(_ new: CGFloat, until: CGFloat = 240) {
        let clamped = min(max(new, 0), until)
        guard clamped != value else { return }
        if abs(clamped - value) >= 0.5 || clamped == 0 || clamped == until {
            value = clamped
        }
    }
}

extension EnvironmentValues {
    /// **Whether tiles show their progress bar**, Profile → Appearance.
    ///
    /// It existed as a setting and was stored, but **nobody** read it: the tiles
    /// always drew the bar. A switch that does nothing, on four versions: the
    /// pattern known as "built but not connected".
    ///
    /// **Via the environment, not via 33 call sites.** That many pass `progress:`
    /// along; touching all of them would mean writing the same check thirty-three
    /// times, and the thirty-fourth call would not have it. It is read at the one
    /// place per platform where the bar is actually created.
    @Entry var progressOnTiles: Bool = true
}

struct Loader: View {
    var size: CGFloat = 34
    var strength: CGFloat = 3

    @Environment(\.swiftlyLoopsStopped) private var stopped

    /// The ring turns while it is on screen, stands still under Reduce Motion and in the gate runs.
    private var turns: Bool { !Theme.motionReduced && !stopped }

    var body: some View {
        // **Driven by the clock, never by `repeatForever`** (the rule of `SwiftlySpinner` and the placeholders).
        // A `repeatForever` animation counts as an animation in flight for as long as the ring is on screen, so the
        // app never reports "animations complete": XCUITest then waits 60 s before every tap while a stream stalls
        // or an episode switches (proof/idle: "App animations complete notification not received"). A `TimelineView`
        // redraws on the display's beat and is nothing to wait for; it ends with the view.
        //
        // **Faster spins feel faster.** At the same load time a quick ring feels shorter than a leisurely one; this
        // is perceived, not measured performance. It stays linear; a curve would stutter in a continuous rotation.
        TimelineView(.animation(paused: !turns)) { context in
            let turn = turns ? (context.date.timeIntervalSinceReferenceDate / SwiftlyTokens.Motion.spin.response)
                .truncatingRemainder(dividingBy: 1) : 0
            Circle()
                .trim(from: 0, to: 0.22)
                .stroke(Theme.accent, style: StrokeStyle(lineWidth: strength, lineCap: .round))
                .frame(width: size, height: size)
                .rotationEffect(.degrees(turn * 360))
        }
        .background {
            Circle()
                .stroke(Theme.accent.opacity(0.18), lineWidth: strength)
                .frame(width: size, height: size)
        }
    }
}
