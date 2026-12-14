import SwiftlyDesign
import SwiftUI

private typealias Tok = SwiftlyDesignTokens.Touch
private typealias Pal = SwiftlyDesignTokens.Palette

/// The numbers of the mini player's place (the card in `SheetFlight` reads them). The look itself (glass, buttons) is
/// the shared `SwiftlyMiniPlayer`: its mini glass over the material, no tint (element-09).
enum MiniLook {
    /// `size.mini-player`.
    static let height: CGFloat = SwiftlyTokens.Size.miniPlayer
    /// Side margin of the capsule and its gap to the tab bar (`space.float-gap`).
    static let side: CGFloat = SwiftlyMiniTheme.side
    static let aboveBar: CGFloat = SwiftlyMiniTheme.aboveBar
    /// The part's capsule: half its height.
    static let corner: CGFloat = SwiftlyTokens.Size.miniPlayer / 2
    /// The cover (`size.mini-cover`, `radius.cover-mini`).
    static let coverSide: CGFloat = SwiftlyTokens.Size.miniCover
    static let coverCorner: CGFloat = SwiftlyTokens.Radius.small
    /// The cover's left edge inside the capsule (the part's Music lead).
    static let coverLead: CGFloat = SwiftlyMiniTheme.musicCoverLead
    static let edgeWidth: CGFloat = SwiftlyPartsTheme.rowHairline
}

/// **The mini player**: the shared floating glass at rest (`MiniSurface`), three glyphs on the right. Tap or a pull up opens the sheet.
///
/// While the sheet is on stage this view stays in the layout but is hidden HARD (`SheetPillPlace`): the card
/// stands in its place and draws the same pixels (`SheetCardLayout`, `SheetPillRest`).
struct MiniPlayer: View {
    let now: NowPlayingSource
    let sheet: SheetState
    /// Candidate B (`MusicPlayerZoom`): opens the system's zoom cover instead of the hand-made sheet.
    var openZoom: (() -> Void)?

    @State private var pullAnchor: CGFloat?
    /// The pill under the finger on its way out (down or sideways), 1:1; `nil` while no swipe-away drag runs.
    @State private var away: CGSize?
    @State private var axis: Axis?
    @State private var zoomOpened = false

    var body: some View {
        let _ = SheetProbe.body("MiniPlayer")
        let hidden = sheet.pillHidden
        // On its way out the pill fades by its distance. The content layers fade one by one; the blur is not under a
        // group opacity (a `UIVisualEffectView` under opacity has no background left to blur) and goes only in the last stretch.
        let fade = 1 - min(Double(away.map { max($0.height, abs($0.width)) } ?? 0) / 260, 0.7)   // token-lint: allow the pill fades while it leaves
        MiniPart(now: now, open: { if let openZoom { openZoom() } else { sheet.send(.open(velocity: 0)) } }, toggle: { now.togglePlay() }, next: { now.next() }) {
            MiniCover(now: now)
        }
        // One open element for VoiceOver: the part's own cover+lines button ("Titel, Künstler"), first, then play/pause, then next.
        .environment(\.swiftlyMiniOpenIdentifier, "mini-player")
        .opacity(fade)
        .frame(height: SheetGeometry.miniHeight)
        .offset(away ?? .zero)
        .hoverEffect(.lift)
        .simultaneousGesture(pull)
        #if DEBUG
        // Proof run only (`-MusicProofMiniAway mid|done`): headless runs have no touch input; the script puts the pill
        // where a finger would hold it (`mid`: 36 pt down) or lets it go through the real exit (`done`).
        .task {
            guard let step = UserDefaults.standard.string(forKey: "MusicProofMiniAway") else { return }
            try? await Task.sleep(for: .seconds(step == "mid" ? 2 : 4))
            if step == "mid" { away = CGSize(width: 0, height: 36) } else { leave(from: CGSize(width: 0, height: 60), velocity: CGSize(width: 0, height: 900)) }
        }
        #endif
        .modifier(SheetPillPlace(visible: hidden ? 0 : 1))
        // Never faded: the stage switches in one frame.
        .transaction(value: hidden) { t in
            t.animation = nil
            t.disablesAnimations = true
        }
        .allowsHitTesting(!hidden)
        // The open sheet owns the accessibility tree: the pill's buttons must not stay reachable behind it.
        .accessibilityHidden(hidden)
    }

    /// **One drag, three outcomes** (old `Minispieler.wischen`): up pulls the sheet open with the finger 1:1; down or
    /// sideways carries the pill itself with the finger, and past 44 pt (or a quick flick) it leaves and playback stops;
    /// shorter, it springs back with the finger's speed.
    private var pull: some Gesture {
        DragGesture(minimumDistance: 10, coordinateSpace: .global)
            .onChanged { value in
                let t = value.translation
                if axis == nil { axis = abs(t.height) >= abs(t.width) ? .vertical : .horizontal }
                if axis == .vertical, t.height < 0 || pullAnchor != nil {
                    // From where the gesture crossed its threshold, so the sheet does not jump by it.
                    let anchor = pullAnchor ?? t.height
                    pullAnchor = anchor
                    away = nil
                    if let openZoom {
                        // B has no finger-follow: an upward pull past a short way opens the zoom once.
                        if t.height - anchor < -24, !zoomOpened { zoomOpened = true; openZoom() }   // token-lint: allow pull distance that opens
                        return
                    }
                    sheet.send(.pull(up: -(t.height - anchor)))
                } else if now.onDismiss != nil, now.device == nil {
                    // Finger-follow: down or sideways, 1:1 (never up here).
                    away = axis == .vertical ? CGSize(width: 0, height: max(t.height, 0)) : CGSize(width: t.width, height: 0)
                }
            }
            .onEnded { value in
                defer { axis = nil }
                if pullAnchor != nil {
                    pullAnchor = nil
                    if openZoom != nil { zoomOpened = false; return }
                    sheet.send(.pullEnd(velocity: value.velocity.height))
                    return
                }
                guard let drop = away else { return }
                let v = axis == .vertical ? value.velocity.height : abs(value.velocity.width)
                let d = axis == .vertical ? drop.height : abs(drop.width)
                if d > Self.awayDistance || v > Self.awayFlick {
                    leave(from: drop, velocity: value.velocity)
                } else {
                    // Home with the finger's speed (per unit of the way back), critically damped: no wobble, no restart from rest.
                    let home = axis == .vertical ? -value.velocity.height : (drop.width < 0 ? value.velocity.width : -value.velocity.width)
                    let carry = Double(min(max(home / max(d, 1), -20), 20))   // token-lint: allow cap of the carried speed, rests per second
                    let back: Animation? = Theme.motionReduced ? nil : .interpolatingSpring(duration: 0.3, bounce: 0, initialVelocity: carry)   // token-lint: allow spring back under the threshold
                    withAnimation(back) { away = nil }
                }
            }
    }

    private static let awayDistance: CGFloat = 44    // token-lint: allow old Minispieler threshold
    private static let awayFlick: CGFloat = 500      // token-lint: allow old Minispieler flick speed, pt/s

    /// Out in the direction of the swipe, carrying the finger's speed, then stop playback and hide the pill.
    private func leave(from: CGSize, velocity: CGSize) {
        Theme.jerk(.medium)
        let sideways = abs(from.width) > from.height
        let target = sideways ? CGSize(width: from.width < 0 ? -500 : 500, height: 0) : CGSize(width: 0, height: 140)   // token-lint: allow off-screen travel
        let speed = max(sideways ? abs(velocity.width) : velocity.height, 1)
        let travel = sideways ? 500 - abs(from.width) : 140 - from.height
        // The finger's speed carries on: a spring that starts at the release velocity (per unit of the way left), no ease-in from rest.
        let carry = Double(min(max(speed, 0) / max(travel, 1), 20))   // token-lint: allow cap of the carried speed, rests per second
        let exit: Animation = Theme.motionReduced ? .linear(duration: 0) : .interpolatingSpring(duration: 0.26, bounce: 0, initialVelocity: carry)
        withAnimation(exit) { away = target } completion: {
            // `away` stays until the pill is back, otherwise it would jump home while it fades out.
            now.onDismiss?()
            away = nil
        }
    }
}

/// **The mini player's cover**: a carousel in its own window (the old `Minispieler`): from the edge of the
/// player to before the title, so no cover travels under the text, which stands and cross-fades. The step is
/// one cover and the gap.
struct MiniCover: View {
    let now: NowPlayingSource

    var body: some View {
        SongCarousel(value: now.coverValue, step: now.step, spacing: SheetGeometry.miniCoverSide + SwiftlyTokens.Spacing.md,
                     isEmpty: { $0.image == nil }) { c in
            SheetCover(image: c.image)
                .frame(width: SheetGeometry.miniCoverSide, height: SheetGeometry.miniCoverSide)
                .overlay {
                    RoundedRectangle(cornerRadius: SheetGeometry.miniCoverCorner, style: .continuous)
                        .strokeBorder(Color(token: Pal.musicCoverEdge), lineWidth: CGFloat(Tok.musicCoverEdgeWidth))
                }
        }
        .frame(width: SheetGeometry.miniCoverSide, height: SheetGeometry.miniCoverSide)
    }
}

/// **The one call of the shared part**, for the mini player at rest and for its face on the card (`MiniFace`): the same
/// arguments and the same environment, so the card's face and the real pill are the same pixels.
struct MiniPart<Cover: View>: View {
    let now: NowPlayingSource
    var open: () -> Void = {}
    var toggle: () -> Void = {}
    var next: () -> Void = {}
    @ViewBuilder let cover: () -> Cover

    var body: some View {
        SwiftlyMiniPlayer(
            app: .music, device: .phone, state: now.isPlaying ? .playing : .paused,
            title: now.title, subtitle: now.device?.label ?? now.artist,
            deviceGlyph: now.device.map { Image(icon: $0.icon, size: 13) },
            open: open, toggle: toggle, next: next,
            cover: cover
        )
        .environment(\.swiftlyTextScales, true)   // the part's lines follow Dynamic Type
        .dynamicTypeSize(...DynamicTypeSize.xLarge)   // the capsule has a fixed height: two lines up to this size
    }
}

/// **The mini player's face on the card while the sheet grows and shrinks**: the shared part itself in its face-only
/// mode (no glass, empty cover slot: the card draws the glass, the flight the cover). Untouchable.
///
/// It used to repeat the part's layout by hand; when the part changed (04.12.: other text style, artist colour, cover
/// place) the copy did not, and at the end of every close the real pill replaced a different picture.
struct MiniFace: View {
    let now: NowPlayingSource

    var body: some View {
        MiniPart(now: now) { Color.clear }
            .environment(\.swiftlyMiniFaceOnly, true)
            .frame(height: SheetGeometry.miniHeight)
            .allowsHitTesting(false)
    }
}
