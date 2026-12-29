import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

// One mini player family: the glass capsule above the tab bar (iPhone, iPad) and the player bar at the bottom of the
// desktop window (Mac) are modes of the same part, for the video Player and for Music. "We change the mini player" means
// one edit here: the glass, the cover, the two lines, the buttons, the press, the loading state. A page or an app never
// draws its own. The app keeps the logic (what plays, what a tap does, the pull-up sheet); the part draws.

/// Which app the part speaks for. The video Player has one button (play and pause) and a wide cover; Music has the cover as
/// a square and a next button.
public enum SwiftlyMiniApp: Sendable, Equatable {
    case player, music
}

/// What the playback is doing.
public enum SwiftlyMiniState: Sendable, Equatable {
    case playing
    /// Stopped by the user: the button offers to play.
    case paused
    /// Starting or buffering: the cover breathes, the button is a ring and takes no taps.
    case loading
}

/// The words (VoiceOver) and glyph names of the part. The defaults are the app's own; a platform passes its icon set here.
public struct SwiftlyMiniLook: Sendable {
    public var pause: Text
    public var play: Text
    public var next: Text
    public var previous: Text
    public var loading: Text
    public var open: Text
    /// The play/pause button keeps ONE label; the state goes into its value (VoiceOver says the change, not a new name).
    public var toggle: Text
    public var statePlaying: Text
    public var statePaused: Text
    /// A glyph by SF name (`pause.fill`, `play.fill`, `forward.fill`, `backward.fill`). The default is the app's own glyph.
    public var icon: @MainActor @Sendable (String) -> Image

    public init(pause: Text = Text("Pause"), play: Text = Text("Abspielen"), next: Text = Text("Nächster Titel"),
                previous: Text = Text("Vorheriger Titel"), loading: Text = Text("Lädt"), open: Text = Text("Wiedergabe öffnen"),
                toggle: Text = Text("Wiedergabe"), statePlaying: Text = Text("Läuft"), statePaused: Text = Text("Pause"),
                icon: @escaping @MainActor @Sendable (String) -> Image = SwiftlyMiniGlyph.image) {
        self.pause = pause
        self.play = play
        self.next = next
        self.previous = previous
        self.loading = loading
        self.open = open
        self.toggle = toggle
        self.statePlaying = statePlaying
        self.statePaused = statePaused
        self.icon = icon
    }
}

/// The app's glyphs for the four transport names (the same assets the app's `Image(icon:)` maps them to); a name or a
/// platform without such an asset keeps the SF Symbol.
public enum SwiftlyMiniGlyph {
    static let assets: [String: String] = [
        "pause.fill": "icon.pause.fill",
        "play.fill": "icon.play.fill",
        "forward.fill": "icon.fast-forward.fill",
        "backward.fill": "icon.skip-back.fill",
    ]

    @MainActor
    public static func image(_ name: String) -> Image {
        #if os(iOS)
        if let asset = assets[name], UIImage(named: asset) != nil { return Image(asset) }
        #elseif os(macOS)
        if let asset = assets[name], NSImage(named: asset) != nil { return Image(asset) }
        #endif
        return Image(systemName: name)
    }
}

extension EnvironmentValues {
    @Entry public var swiftlyMiniLook: SwiftlyMiniLook = SwiftlyMiniLook()
    /// Test handle of the capsule's open button (cover and lines); empty = none.
    @Entry public var swiftlyMiniOpenIdentifier: String = ""
}

/// Values the mini player needs that no design token names as a type step.
public enum SwiftlyMiniTheme {
    /// Side margin of the capsule: the page's own (`space.page`), so it is exactly as wide as the content, the tabs and
    /// the floating search field.
    public static let side: CGFloat = SwiftlyTokens.Spacing.page
    /// iPad: the capsule is this wide at most, centred; the phone's capsule takes the width its caller gives.
    public static let padWidth: CGFloat = 420
    public static let aboveBar: CGFloat = SwiftlyTokens.Spacing.floatGap
    /// Space between the capsule's edge and the cover (leading, top, bottom): (48 - cover 32) / 2, the approved Apple size.
    public static let innerPad: CGFloat = SwiftlyTokens.Spacing.sm
    /// The capsule's height: the cover and the inner padding on both sides.
    public static let height: CGFloat = SwiftlyTokens.Size.miniPlayer
    /// The capsule where its lines grow with the system text size (`swiftlyMiniTextGrows`): the two lines and 5 points above
    /// and below them, never lower than `height`.
    public static func height(textScale: CGFloat) -> CGFloat {
        let lines = SwiftlyTokens.TypeScale.labelMiniTitle.lineHeight + SwiftlyTokens.TypeScale.captionSmall.lineHeight
        return max(height, (lines * textScale + 10).rounded())   // token-lint: allow air above and below grown lines
    }
    /// Music: the space left of the square cover: the capsule's radius minus the cover's corner. The cover's corner then
    /// keeps the top/bottom inset to the capsule's rounding all around (square, a bit further right, not round).
    public static let musicCoverLead: CGFloat = height / 2 - SwiftlyTokens.Radius.small
    /// A button that is off (the last title: no next).
    public static let offOpacity: Double = 0.45
    /// Music: share of the cover tone laid over the glass (the capsule takes its colour from the cover).
    public static let tintShare: Double = 0.35
    /// The type step of the buttons' glyphs: sized by `size.mini-glyph`, not a text.
    static let glyph = TypeToken(size: SwiftlyTokens.Size.miniGlyph, weight: .regular, tracking: 0, lineHeight: SwiftlyTokens.Size.miniGlyph)
    static let glyphNext = TypeToken(size: SwiftlyTokens.Size.miniGlyphNext, weight: .regular, tracking: 0, lineHeight: SwiftlyTokens.Size.miniGlyphNext)
    static let glyphBar = TypeToken(size: SwiftlyTokens.Size.barGlyph, weight: .regular, tracking: 0, lineHeight: SwiftlyTokens.Size.barGlyph)
    static let glyphMeta = TypeToken(size: SwiftlyTokens.Size.miniMetaGlyph, weight: .regular, tracking: 0, lineHeight: SwiftlyTokens.Size.miniMetaGlyph)
    static let glyphMetaBar = TypeToken(size: SwiftlyTokens.Size.barMetaGlyph, weight: .regular, tracking: 0, lineHeight: SwiftlyTokens.Size.barMetaGlyph)
}

extension EnvironmentValues {
    /// The capsule's two lines follow the system text size and the capsule grows with them. Its app then leaves
    /// `SwiftlyMiniTheme.height(textScale:)` of room.
    @Entry public var swiftlyMiniTextGrows = false
    /// Share of `glass.mini` over the blur: under 1 more of the page shows through (Swiftly Music).
    @Entry public var swiftlyMiniVeil = 1.0
}

/// Pure rules, apart from the view so a test can read them.
enum SwiftlyMiniRules {
    /// Phone and pad draw the capsule, the Mac the bar; the TV has its own "now playing" chip.
    static func isBar(_ device: SwiftlyDevice) -> Bool { device == .mac }

    /// The button's glyph for a state: the one the tap would turn it into is never shown, the one that is true now is not
    /// either: a playing item shows pause (what a tap does), a stopped one shows play.
    static func glyphName(_ state: SwiftlyMiniState) -> String { state == .playing ? "pause.fill" : "play.fill" }

    static func coverWidth(_ app: SwiftlyMiniApp, bar: Bool) -> CGFloat {
        switch (app, bar) {
        case (.player, false): SwiftlyTokens.Size.miniCoverWide
        case (.music, false): SwiftlyTokens.Size.miniCover
        case (.player, true): SwiftlyTokens.Size.barCoverWide
        case (.music, true): SwiftlyTokens.Size.barCover
        }
    }

    static func coverHeight(bar: Bool) -> CGFloat { bar ? SwiftlyTokens.Size.barCover : SwiftlyTokens.Size.miniCover }

    static func coverRadius(_ app: SwiftlyMiniApp, bar: Bool) -> CGFloat {
        // The Player's wide cover is concentric to the capsule: inner radius = outer radius - the padding between them.
        // Music's square cover and the bar's covers take `small`, the radius of every other small cover; Music's stands
        // further in (`musicCoverLead`).
        switch (app, bar) {
        case (.music, _), (.player, true): SwiftlyTokens.Radius.small
        case (.player, false): SwiftlyMiniTheme.height / 2 - SwiftlyMiniTheme.innerPad
        }
    }

    /// The space between the capsule's left edge and the cover.
    static func coverLead(_ app: SwiftlyMiniApp) -> CGFloat {
        app == .music ? SwiftlyMiniTheme.musicCoverLead : SwiftlyMiniTheme.innerPad
    }

    /// Whether the next button takes taps.
    static func canSkip(_ state: SwiftlyMiniState, hasNext: Bool) -> Bool { hasNext && state != .loading }
}

/// The Mac bar's time line: the progress (`nil` hides the line) and the two times.
public struct SwiftlyMiniTime: Sendable, Equatable {
    public var progress: Double?
    public var elapsed: String
    public var remaining: String
    public init(progress: Double? = nil, elapsed: String = "", remaining: String = "") {
        self.progress = progress
        self.elapsed = elapsed
        self.remaining = remaining
    }
}

/// The mini player. Model-free: strings, a cover and closures in; the app owns what they mean.
///
/// - Phone and pad: the glass capsule (`size.mini-player` high), one tap opens the player.
/// - Mac: the player bar (`size.player-bar` high): cover and lines on the left, transport and time in the middle, the
///   app's own controls (`trailing`) on the right.
public struct SwiftlyMiniPlayer<Cover: View, Trailing: View>: View {
    @Environment(\.swiftlyMiniLook) private var look
    @Environment(\.swiftlyMiniOpenIdentifier) private var openIdentifier
    @Environment(\.swiftlyMiniTextGrows) private var textGrows
    /// As `PartFont` measures it.
    @ScaledMetric(relativeTo: .body) private var scaleOf15: CGFloat = 15
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let app: SwiftlyMiniApp
    private let device: SwiftlyDevice
    private let state: SwiftlyMiniState
    private let title: String
    private let subtitle: String
    private let deviceGlyph: Image?
    private let hasNext: Bool
    private let hasPrevious: Bool
    private let progress: Double?
    private let elapsed: String
    private let remaining: String
    private let open: () -> Void
    private let toggle: () -> Void
    private let next: () -> Void
    private let previous: () -> Void
    private let cover: Cover
    private let trailing: Trailing
    private let tint: Color?
    /// Optional live time line (Mac bar): while `ticking`, only the time row asks this ten times a second; the rest of the
    /// bar is not rebuilt. When nil the static `progress`, `elapsed`, `remaining` are used.
    private let time: (@MainActor () -> SwiftlyMiniTime)?
    private let ticking: Bool

    /// - Parameters:
    ///   - deviceGlyph: the glyph in front of the second line when the playback runs on another device (`Wohnzimmer`).
    ///   - hasNext: Music: there is a next title; `false` dims the button. The Player never has the button.
    ///   - progress / elapsed / remaining: the Mac bar's time line; `nil` progress hides it (a loading start).
    ///   - open: tap on the capsule (the bar has no open tap).
    ///   - cover: the picture; the part clips it. Hidden while loading (the cover surface breathes instead).
    public init(app: SwiftlyMiniApp, device: SwiftlyDevice = .current, state: SwiftlyMiniState,
                title: String, subtitle: String, deviceGlyph: Image? = nil,
                hasNext: Bool = true, hasPrevious: Bool = true,
                progress: Double? = nil, elapsed: String = "", remaining: String = "",
                open: @escaping () -> Void = {}, toggle: @escaping () -> Void,
                next: @escaping () -> Void = {}, previous: @escaping () -> Void = {},
                tint: Color? = nil,
                time: (@MainActor () -> SwiftlyMiniTime)? = nil, ticking: Bool = false,
                @ViewBuilder cover: () -> Cover, @ViewBuilder trailing: () -> Trailing) {
        self.tint = tint
        self.time = time
        self.ticking = ticking
        self.app = app
        self.device = device
        self.state = state
        self.title = title
        self.subtitle = subtitle
        self.deviceGlyph = deviceGlyph
        self.hasNext = hasNext
        self.hasPrevious = hasPrevious
        self.progress = progress
        self.elapsed = elapsed
        self.remaining = remaining
        self.open = open
        self.toggle = toggle
        self.next = next
        self.previous = previous
        self.cover = cover()
        self.trailing = trailing()
    }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        Group { if SwiftlyMiniRules.isBar(device) { bar } else { capsule } }
            // Fixed-height bar, and the capsule unless its app lets it grow: the cover and the buttons keep their size.
            .environment(\.swiftlyTextScales, false)
    }

    // MARK: Pieces

    private var loading: Bool { state == .loading }

    private func coverView(bar: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyMiniRules.coverRadius(app, bar: bar), style: .continuous)
        return ZStack {
            SwiftlyTokens.Colors.surfaceRaised.color
            if !loading { cover.scaledToFill() }
        }
        .frame(width: SwiftlyMiniRules.coverWidth(app, bar: bar), height: SwiftlyMiniRules.coverHeight(bar: bar))
        .clipShape(shape)
        .swiftlyBreathing(loading)
        .accessibilityHidden(true)
    }

    private func lines(bar: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(verbatim: title)
                .partText(SwiftlyTokens.TypeScale.labelMiniTitle)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .lineLimit(1)
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                if let deviceGlyph {
                    deviceGlyph
                        .partFont(bar ? SwiftlyMiniTheme.glyphMetaBar : SwiftlyMiniTheme.glyphMeta)
                        .foregroundStyle(SwiftlyTokens.Colors.accentSelection.color)
                        .accessibilityHidden(true)
                }
                Text(verbatim: subtitle)
                    .partText(SwiftlyTokens.TypeScale.captionSmall)
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                    .lineLimit(1)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The play and pause button: a ring while loading.
    private func toggleButton(token: TypeToken) -> some View {
        Button(action: toggle) {
            Group {
                if loading {
                    SwiftlySpinner(color: SwiftlyTokens.Colors.textPrimary.color, diameter: SwiftlyPartsTheme.spinner)
                } else {
                    look.icon(SwiftlyMiniRules.glyphName(state)).partFont(token)
                }
            }
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .frame(width: SwiftlyTokens.Size.miniButton, height: SwiftlyTokens.Size.miniButton)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(loading)
        .accessibilityLabel(look.toggle)
        .accessibilityValue(loading ? look.loading : (state == .playing ? look.statePlaying : look.statePaused))
        .accessibilityAddTraits(loading ? .updatesFrequently : [])
    }

    private func skipButton(forward: Bool, token: TypeToken) -> some View {
        let enabled = forward ? SwiftlyMiniRules.canSkip(state, hasNext: hasNext) : (hasPrevious && !loading)
        return Button(action: forward ? next : previous) {
            look.icon(forward ? "forward.fill" : "backward.fill").partFont(token)
                .foregroundStyle(enabled ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyTokens.Colors.textTertiary.color)
                .opacity(enabled ? 1 : SwiftlyMiniTheme.offOpacity)
                .frame(width: SwiftlyTokens.Size.miniButton, height: SwiftlyTokens.Size.miniButton)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .accessibilityLabel(forward ? look.next : look.previous)
    }

    // MARK: Capsule (phone, pad)

    private var capsule: some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            // The cover and the two lines are one button: a tap opens the player. The buttons beside it are their own.
            Button(action: open) {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    coverView(bar: false)
                    lines(bar: false).environment(\.swiftlyTextScales, textGrows)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: "\(title), \(subtitle)"))
            .accessibilityHint(look.open)
            .accessibilityIdentifier(openIdentifier)
            toggleButton(token: SwiftlyMiniTheme.glyph)
            if app == .music { skipButton(forward: true, token: SwiftlyMiniTheme.glyphNext) }
        }
        .padding(.leading, SwiftlyMiniRules.coverLead(app))
        .padding(.trailing, SwiftlyTokens.Spacing.sm)
        .frame(height: textGrows ? SwiftlyMiniTheme.height(textScale: scaleOf15 / 15) : SwiftlyMiniTheme.height)
        .modifier(MiniGlass(shape: Capsule(), tint: tint))
        .modifier(MiniPadWidth(device: device))
    }

    // MARK: Bar (Mac)

    private func timeRow(_ t: SwiftlyMiniTime) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            timeSlot(t.elapsed, alignment: .trailing, shape: Self.timeShape(t.elapsed, t.remaining))
            SwiftlyProgress(t.progress ?? 0, mode: .bar, device: device)
                .opacity(t.progress == nil ? 0 : 1)
            timeSlot(t.remaining, alignment: .leading, shape: Self.timeShape(t.elapsed, t.remaining))
        }
        .partText(SwiftlyTokens.TypeScale.captionSmall)
        .monospacedDigit()
        .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
    }

    private var bar: some View {
        HStack(spacing: SwiftlyTokens.Spacing.lg) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                coverView(bar: true)
                lines(bar: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            VStack(spacing: SwiftlyTokens.Spacing.sm) {
                HStack(spacing: SwiftlyTokens.Spacing.lg) {
                    if app == .music { skipButton(forward: false, token: SwiftlyMiniTheme.glyphNext) }
                    toggleButton(token: SwiftlyMiniTheme.glyphNext)
                    if app == .music { skipButton(forward: true, token: SwiftlyMiniTheme.glyphNext) }
                }
                if let time {
                    TimelineView(.animation(minimumInterval: 0.1, paused: !ticking)) { _ in timeRow(time()) }
                } else {
                    timeRow(SwiftlyMiniTime(progress: progress, elapsed: elapsed, remaining: remaining))
                }
            }
            .frame(width: SwiftlyTokens.Size.barCenter)
            HStack(spacing: SwiftlyTokens.Spacing.lg) { trailing }
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .frame(maxWidth: .infinity, alignment: .trailing)
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.lg)
        .frame(height: SwiftlyTokens.Size.playerBar)
        .background(SwiftlyTokens.Colors.surfaceBase.color)
        .accessibilityElement(children: .contain)
    }
}

extension SwiftlyMiniPlayer where Trailing == EmptyView {
    public init(app: SwiftlyMiniApp, device: SwiftlyDevice = .current, state: SwiftlyMiniState,
                title: String, subtitle: String, deviceGlyph: Image? = nil,
                hasNext: Bool = true, hasPrevious: Bool = true,
                progress: Double? = nil, elapsed: String = "", remaining: String = "",
                open: @escaping () -> Void = {}, toggle: @escaping () -> Void,
                next: @escaping () -> Void = {}, previous: @escaping () -> Void = {},
                tint: Color? = nil,
                time: (@MainActor () -> SwiftlyMiniTime)? = nil, ticking: Bool = false,
                @ViewBuilder cover: () -> Cover) {
        self.init(app: app, device: device, state: state, title: title, subtitle: subtitle, deviceGlyph: deviceGlyph,
                  hasNext: hasNext, hasPrevious: hasPrevious, progress: progress, elapsed: elapsed, remaining: remaining,
                  open: open, toggle: toggle, next: next, previous: previous, tint: tint, time: time, ticking: ticking, cover: cover, trailing: { EmptyView() })
    }
}

/// The floating glass of the capsule: the blur, `glass.float` over it, one hairline edge; a press scales it to
/// `state.pressed-mini` and lights it to `glass.float-pressed`.
struct MiniGlass<S: InsettableShape>: ViewModifier {
    let shape: S
    var tint: Color? = nil
    /// The whole surface gives way under a touch. Off for a wide player with sliders and many buttons.
    var presses = true
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.swiftlyMiniVeil) private var veil
    @State private var pressed = false

    func body(content: Content) -> some View {
        content
            .background {
                // Reduce Transparency: an opaque raised surface instead of blur and glass.
                if reduceTransparency {
                    shape.fill(SwiftlyTokens.Colors.surfaceRaised.color)
                } else {
                    // glass-check: allow the mini player keeps its own look (Glass.swift header).
                    shape.fill(.ultraThinMaterial)
                    shape.fill(SwiftlyTokens.Colors.glassMini.color.opacity(veil))
                }
                if pressed { shape.fill(SwiftlyTokens.Colors.glassPlayerPressed.color) }
                if let tint { shape.fill(tint.opacity(SwiftlyMiniTheme.tintShare)) }
            }
            .overlay { shape.strokeBorder(SwiftlyTokens.Colors.glassMiniEdge.color, lineWidth: SwiftlyPartsTheme.rowHairline) }
            .scaleEffect(SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedMini, pressed: pressed, reduceMotion: reduceMotion))
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion),
                       value: pressed)
            // Press feedback starts on touch-down and never takes the touch from the buttons inside.
            .modifier(MiniPressFeedback(pressed: $pressed, on: presses))
    }
}

extension View {
    /// The mini player's glass on another shape, without its press: the wide floating player of Music on iPad and Mac.
    public func swiftlyMiniGlass<S: InsettableShape>(in shape: S, tint: Color? = nil) -> some View {
        modifier(MiniGlass(shape: shape, tint: tint, presses: false))
    }
}

/// Touch-down feedback; the TV has no touch, focus is its feedback.
private struct MiniPressFeedback: ViewModifier {
    @Binding var pressed: Bool
    let on: Bool
    func body(content: Content) -> some View {
        #if os(tvOS)
        content
        #else
        content.simultaneousGesture(DragGesture(minimumDistance: 0)
            .onChanged { _ in pressed = true }
            .onEnded { _ in pressed = false }, including: on ? .all : .subviews)
        #endif
    }
}

/// iPad mode of the capsule: a small one, centred, instead of one that runs the width of the screen.
private struct MiniPadWidth: ViewModifier {
    let device: SwiftlyDevice
    func body(content: Content) -> some View {
        if device == .pad {
            content.frame(maxWidth: SwiftlyMiniTheme.padWidth).frame(maxWidth: .infinity)
        } else {
            content
        }
    }
}

extension SwiftlyMiniPlayer {
    /// The shape both time slots reserve: the longer time with every digit as 0. With monospaced digits each slot keeps
    /// one width, so the bar does not grow while the times are still empty (a loading start) and does not jump each
    /// second; it only moves when a time gains a digit (9:59 to 10:00).
    static func timeShape(_ elapsed: String, _ remaining: String) -> String {
        let longer = elapsed.count >= remaining.count ? elapsed : remaining
        let shape = String(longer.map { $0.isNumber ? "0" : $0 })
        return shape.isEmpty ? "0:00" : shape
    }

    func timeSlot(_ text: String, alignment: Alignment, shape: String) -> some View {
        ZStack(alignment: alignment) {
            Text(verbatim: shape).hidden().accessibilityHidden(true)
            Text(verbatim: text)
        }
    }
}
