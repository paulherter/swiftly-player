import SwiftUI
#if os(tvOS)
import GameController
#if canImport(UIKit)
import UIKit
#endif
#endif

// MARK: - Vocabulary

/// What the tile shows. The platform differences are not modes: they are `SwiftlyTileSize`.
public enum SwiftlyTileMode: Sendable, CaseIterable {
    /// 2:3 cover (film, series, collection).
    case poster
    /// 16:9 still with the progress line ("continue watching", episodes).
    case landscape
    /// 1:1 cover (music).
    case square
    /// Round portrait, centred name and role (cast, watchers).
    case person
    /// Channel logo on a quiet surface (live TV).
    case channel
}

/// The device class the tile is drawn for. One component, four sizes.
public enum SwiftlyTileSize: Sendable, CaseIterable {
    case phone, pad, mac, tv
}

/// The visual state. `normal` lets the tile follow what it can sense itself (hover on the Mac, focus on Apple TV, the
/// press of `SwiftlyTileButtonStyle`); every other case forces that state (state matrix, previews, tests).
public enum SwiftlyTileState: Sendable, CaseIterable {
    case normal, pressed, focused, hover, watched, loading
}

/// The small mark at the top right.
public enum SwiftlyTileBadge: Sendable, Equatable {
    /// The check of a watched title.
    case watched
    /// A short word ("3 open", "2 seasons").
    case text(String)
}

/// The colours that follow the user's look; the app passes them in (the defaults are the design tokens).
public struct SwiftlyTileLook {
    public var title: Color
    /// The title of a tile that is not the focused one (Apple TV) or that is watched.
    public var titleQuiet: Color
    public var subtitle: Color
    public var accent: Color
    public var surface: Color
    /// The app's typeface; `nil` keeps the environment's.
    public var typeface: SwiftlyTypeface?

    public init(title: Color = SwiftlyTokens.Colors.textPrimary.color,
                titleQuiet: Color = SwiftlyTokens.Colors.textSecondary.color,
                subtitle: Color = SwiftlyTokens.Colors.textTertiary.color,
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                surface: Color = SwiftlyTokens.Colors.surfaceControl.color,
                typeface: SwiftlyTypeface? = nil) {
        self.typeface = typeface
        self.title = title
        self.titleQuiet = titleQuiet
        self.subtitle = subtitle
        self.accent = accent
        self.surface = surface
    }
}

/// Pure sizing and state rules, apart from the view so a test can read them.
public enum SwiftlyTileMetrics {
    /// Height over width of the picture.
    public static func ratio(_ mode: SwiftlyTileMode) -> CGFloat {
        switch mode {
        case .poster: 1.5
        case .landscape: SwiftlyTokens.Size.landscapeHeight / SwiftlyTokens.Size.landscapeWidth
        case .square, .person: 1
        case .channel: 5.0 / 8.0
        }
    }

    /// Width of the picture when the caller gives none. Phone is the token; pad scales the phone value by the width the
    /// wide layouts always used (132 over 116); Mac is the desktop poster; Apple TV the ten-foot size.
    public static func width(_ mode: SwiftlyTileMode, _ size: SwiftlyTileSize) -> CGFloat {
        let poster = SwiftlyTokens.Size.posterWidth
        switch (mode, size) {
        case (.landscape, .phone): return SwiftlyTokens.Size.landscapeWidth
        case (.landscape, .pad): return SwiftlyTokens.Size.landscapeWidth * SwiftlyTileTheme.padFactor
        case (.landscape, .mac): return SwiftlyTokens.Size.landscapeWidth
        case (.landscape, .tv): return SwiftlyTileTheme.tvLandscapeWidth
        case (.person, .phone), (.person, .pad), (.person, .mac): return SwiftlyTileTheme.personWidth * (size == .pad ? SwiftlyTileTheme.padFactor : 1)
        case (.person, .tv): return SwiftlyTileTheme.tvPersonWidth
        case (_, .phone): return poster
        // A poster on the iPad is as wide as the library grid draws it (175 at 13"; it was 131: one device, two sizes).
        case (.poster, .pad): return 172
        case (_, .pad): return poster * SwiftlyTileTheme.padFactor
        case (_, .mac): return SwiftlyTileTheme.macPosterWidth
        case (_, .tv): return SwiftlyTileTheme.tvPosterWidth
        }
    }

    /// The picture's size: `width` (or the default) and the mode's ratio.
    public static func picture(_ mode: SwiftlyTileMode, _ size: SwiftlyTileSize, width: CGFloat? = nil) -> CGSize {
        let w = width ?? Self.width(mode, size)
        return CGSize(width: w, height: w * ratio(mode))
    }

    /// Corner radius of the picture. Round for a person; Apple TV scales the phone radius (16 -> 24).
    public static func radius(_ mode: SwiftlyTileMode, _ size: SwiftlyTileSize, width: CGFloat? = nil) -> CGFloat {
        // The Apple TV has corners of its own, drawn against the size its tiles have there.
        if size == .tv {
            switch mode {
            case .poster: return SwiftlyTVLook.poster
            case .landscape, .square: return SwiftlyTVLook.tile
            case .channel, .person: break
            }
        }
        let base: CGFloat
        switch mode {
        case .poster: base = SwiftlyTokens.Radius.tile
        case .landscape: base = SwiftlyCorner.tileWide
        case .square: base = SwiftlyCorner.tileSmall
        case .channel: base = SwiftlyTokens.Radius.thumb
        case .person: return SwiftlyTokens.Radius.pill
        }
        return base * (size == .tv ? SwiftlyTileTheme.tvRadiusFactor : 1)
    }

    public static func progressHeight(_ size: SwiftlyTileSize) -> CGFloat {
        // A height, so the TV's size step (1.5), not the type step: 8 read as a cut band in the picture.
        SwiftlyTokens.Size.progressHeight * (size == .tv ? SwiftlyPartsTheme.tvStep : 1)
    }

    /// Scale of the picture in a state; 1 where the state does not scale it.
    public static func pictureScale(_ state: SwiftlyTileState, _ size: SwiftlyTileSize) -> CGFloat {
        switch state {
        case .hover: size == .mac || size == .pad ? SwiftlyTileTheme.hoverScale : 1
        case .focused: size == .tv ? SwiftlyTileTheme.tvFocusScale : 1
        default: 1
        }
    }

    /// Scale of the whole tile while pressed.
    public static func tileScale(_ state: SwiftlyTileState, reduceMotion: Bool = false) -> CGFloat {
        SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedScale, pressed: state == .pressed, reduceMotion: reduceMotion)
    }

    /// Multiplier of the caption type: Apple TV reads from three metres.
    public static func typeFactor(_ size: SwiftlyTileSize) -> CGFloat { size == .tv ? 2 : 1 }
    /// The top-right mark's factor: on the TV a little under the type factor. Every mark takes it, the Seerr state too, so they are one size.
    public static func badgeFactor(_ size: SwiftlyTileSize) -> CGFloat { size == .tv ? 1.7 : 1 }

    /// Whether a state draws the keyboard ring (Apple TV shows focus by scale and caption instead).
    public static func showsRing(_ state: SwiftlyTileState, _ size: SwiftlyTileSize) -> Bool {
        state == .focused && size != .tv
    }
}

/// Values the tile parts share that no design token names yet.
public enum SwiftlyTileTheme {
    /// Gap between a tile's title and its quiet line.
    public static let captionGap: CGFloat = 2
    /// Gap between the picture and the caption.
    public static let pictureGap: CGFloat = SwiftlyTokens.Spacing.sm
    /// iPad rails: 132 pt posters over the phone's 116.
    public static let padFactor: CGFloat = 132.0 / 116.0
    /// Apple TV: ten-foot sizes (poster 208, landscape 448, person column 168) and 1.5 times the phone radius (16 -> 24).
    public static let tvPosterWidth: CGFloat = 208
    public static let tvLandscapeWidth: CGFloat = 448
    /// The phone's person circle one TV step up; "Gesehen von" takes the same size, so the two rows read as one part.
    public static let tvPersonWidth: CGFloat = personWidth * SwiftlyPartsTheme.tvStep
    /// Name and role may run this much wider than the circle, half on each side: "Nebenrolle" is wider than the circle, and
    /// the gap between two people (52) has the room.
    public static let tvPersonWordRoom: CGFloat = 40
    public static let tvRadiusFactor: CGFloat = 1.5
    /// Mac poster width (desktop size.poster-width).
    public static let macPosterWidth: CGFloat = 150
    /// A person tile's column.
    public static let personWidth: CGFloat = 88
    /// Picture scale under the pointer (Mac, iPad trackpad) and under the focus (Apple TV).
    public static let hoverScale: CGFloat = 1.04
    /// iPad pointer: the whole tile (picture and caption) grows by this much, once (`swiftlyHoverGrow`).
    public static let padHoverScale: CGFloat = 1.025
    /// What a rail leaves free above and below itself for a tile grown by `padHoverScale` (a 400 pt tile grows 5 pt each way).
    public static let hoverRoom: CGFloat = 8
    public static let focusScale: CGFloat = 1.06
    /// Apple TV: the focused picture grows like a small thing, so it stands out from three metres among equal
    /// neighbours. The numbers below mirror `Werkzeuge/tv-spec.json` (`focusMagnifierTile`, `focusRim*`, `tileSheen`,
    /// `tileCaptionDrop`), which Android TV reads too; `gen-tv-spec.sh --check` fails when they drift.
    public static let tvFocusScale: CGFloat = 1.1
    /// The edge of light and the sheen band of `tv-spec.json` (Android TV draws them; Apple TV's soft focus does not, the
    /// numbers stay mirrored for the spec check).
    public static let tvRimWidth: CGFloat = 2
    public static let tvRimTop: Double = 0.55
    public static let tvRimBottom: Double = 0.12
    public static let tvSheen: Double = 0.22
    /// Largest tilt (degrees, around x and y) of the focused picture, followed from the remote's touch surface.
    public static let tvTiltDegrees: Double = 4.5
    /// The focus rim of a picture on Apple TV: white at this opacity, this wide.
    public static let tvFocusRim: Double = 0.08
    public static let tvFocusRimWidth: CGFloat = 1.5
    /// Opacity of the shadow under the focused picture: with no rim, the lifted, larger picture and its shadow carry focus.
    public static let tvFocusShadow: Double = 0.5
    /// The focused tile's caption steps down so it clears the magnified picture.
    public static let focusCaptionDrop: CGFloat = 16
    /// Height of the shade that lifts the progress line off a bright still.
    public static let progressShade: CGFloat = 44
    public static let badgeHeight: CGFloat = 22
    public static let badgeInset: CGFloat = 6
    /// A long word in the mark ("fehlgeschlagen", "заблокировано") gets smaller down to this before it is cut: on the
    /// narrowest tile the longest word needs 0.8.
    public static let badgeWordMinScale: CGFloat = 0.75
    /// Delay of the pointer resting on a tile before the app is told (sweeping across a row must not ask).
    public static let hoverRest: Duration = .milliseconds(150)
}

// MARK: - Apple TV focus

#if os(tvOS)
/// How a focused picture shows focus on Apple TV.
///
/// - `soft` (default): the system lift (size and shadow), our own tilt that follows the thumb on the remote,
///  and a soft light from the top that moves with it. The system highlight reads too strong on dark films and not at all on bright ones;
///  the tilt stays. The
///   system sheen has no strength setting (TVPosterView, TVCardView and `adjustsImageWhenAncestorFocused` all draw the
///   same one), so the light is ours; the lift's shadow carries focus on bright covers.
/// - `system`: Apple's `.highlight` (lift, specular sheen, gimbal tilt), launch argument `-SwiftlyTileFocus system`.
enum SwiftlyTileFocusStyle {
    case soft, system
    static let current: SwiftlyTileFocusStyle =
        UserDefaults.standard.string(forKey: "SwiftlyTileFocus") == "system" ? .system : .soft
}

struct SwiftlyTileTVFocus<S: InsettableShape>: ViewModifier {
    let shape: S
    let focused: Bool
    @ObservedObject var touch: SwiftlyRemoteTouch
    let reduceMotion: Bool

    func body(content: Content) -> some View {
        switch SwiftlyTileFocusStyle.current {
        case .system:
            content
                .contentShape(.hoverEffect, shape)
                .hoverEffect(.highlight)
        case .soft:
            // **Only larger, and a faint shimmer along the rim**: Apple's own effect is off. No
            // system lift, no tilt, no light on the picture: the tilt read the remote's touch surface on every move of
            // the thumb, also while scrolling, and redrew the tile each time.
            content
                .overlay {
                    // glass-check: allow tvOS focus rim approved (shimmer along the edge, not glass)
                    shape.strokeBorder(LinearGradient(colors: [.white.opacity(SwiftlyTileTheme.tvFocusRim),
                                                                .white.opacity(SwiftlyTileTheme.tvFocusRim * 0.25)],
                                                       startPoint: .topLeading, endPoint: .bottomTrailing),
                                       lineWidth: SwiftlyTileTheme.tvFocusRimWidth)
                        .opacity(focused ? 1 : 0)
                        .allowsHitTesting(false)
                }
                .scaleEffect(focused ? SwiftlyTileTheme.tvFocusScale : 1)
                .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: focused)
        }
    }
}

/// The same focus look for any picture outside a `SwiftlyTile` (the "Gesehen von" circles): lift, tilt with the
/// thumb, soft light and rim, in the picture's own shape.
public struct SwiftlyTVFocusLook<S: InsettableShape>: ViewModifier {
    let shape: S
    let focused: Bool
    @StateObject private var touch = SwiftlyRemoteTouch()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(shape: S, focused: Bool) {
        self.shape = shape
        self.focused = focused
    }

    public func body(content: Content) -> some View {
        content.modifier(SwiftlyTileTVFocus(shape: shape, focused: focused, touch: touch, reduceMotion: reduceMotion))
    }
}

// MARK: - Apple TV tilt

/// Where the thumb rests on the Siri Remote's touch surface, -1...1 on both axes (0 = centre or lifted). Read only while a
/// tile is focused (`track`), through the micro gamepad's absolute d-pad; nothing else in the app uses that handler.
@MainActor final class SwiftlyRemoteTouch: ObservableObject {
    @Published var x: Double = 0
    @Published var y: Double = 0

    /// The pad's handler is one slot shared by every tile. The tile that set it last owns it; focus moves fire the new
    /// tile's `track(true)` before the old tile's `track(false)` as often as after, so a tile only clears what it owns.
    private static var owner = 0
    private static var issued = 0
    private var token = 0

    func track(_ on: Bool) {
        guard let pad = GCController.controllers().compactMap({ $0.microGamepad }).first else { x = 0; y = 0; return }
        if on {
            Self.issued &+= 1
            token = Self.issued
            Self.owner = token
            pad.reportsAbsoluteDpadValues = true
            pad.dpad.valueChangedHandler = { [weak self] _, dx, dy in
                Task { @MainActor in
                    guard let self else { return }
                    // Ignore sub-0.02 jitter of the thumb; a return to centre always goes through.
                    let nx = Double(dx), ny = Double(dy)
                    if abs(nx - self.x) >= 0.02 || (nx == 0 && self.x != 0) { self.x = nx }
                    if abs(ny - self.y) >= 0.02 || (ny == 0 && self.y != 0) { self.y = ny }
                }
            }
        } else {
            if token != 0, Self.owner == token {
                pad.dpad.valueChangedHandler = nil
                Self.owner = 0
            }
            token = 0
            x = 0; y = 0
        }
    }
}
#endif

// MARK: - Press

private struct SwiftlyTilePressedKey: EnvironmentKey { static let defaultValue = false }

extension EnvironmentValues {
    /// Set by `SwiftlyTileButtonStyle` while the finger is down.
    var swiftlyTilePressed: Bool {
        get { self[SwiftlyTilePressedKey.self] }
        set { self[SwiftlyTilePressedKey.self] = newValue }
    }
}

extension EnvironmentValues {
    /// Whether tiles draw their progress line (Profile > Appearance). The app sets it once at the root.
    @Entry public var swiftlyTileShowsProgress: Bool = true
}

/// Press style for a tile that is a button: the tile reads the press and draws it (scale, instant down, spring up).
public struct SwiftlyTileButtonStyle: ButtonStyle {
    private let onDown: (() -> Void)?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(onDown: (() -> Void)? = nil) { self.onDown = onDown }

    public func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .swiftlyHoverGrow()
            .swiftlyMacLight(pressed: pressed)
            .environment(\.swiftlyTilePressed, pressed)
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion),
                       value: pressed)
            .onChange(of: pressed) { _, now in if now { onDown?() } }
    }
}

// MARK: - Tile

/// The one tile: picture, progress, mark and caption in every mode, size and state. Model-free: the picture comes in as
/// a view (the app's image loader), strings and the look's colours go in. A button around it is optional (`action`);
/// without one the tile can be the label of a `NavigationLink`.
/// **Hands each tile's screen frame to whoever asks** (the app's seasonal snow lands on the tiles). `nil` in the
/// environment: tiles report nothing and measure nothing. A frame of `nil` means the tile left.
public final class SwiftlyTileFrames: @unchecked Sendable {
    public let report: (UUID, CGRect?) -> Void
    public init(report: @escaping (UUID, CGRect?) -> Void) { self.report = report }
}

extension EnvironmentValues {
    @Entry public var swiftlyTileFrames: SwiftlyTileFrames? = nil
    /// A corner of the place's own, where the tile's does not fit; `nil`: the tile's. The film player keeps its smaller ones with it.
    @Entry public var swiftlyTileCorner: CGFloat? = nil
}

/// Reports the tile's frame while someone asks for it; when the asking stops (a tab goes to the back) or the tile
/// leaves, it takes its frame back.
private struct TileFrameReport: ViewModifier {
    let frames: SwiftlyTileFrames?
    @State private var id = UUID()
    @State private var reported: SwiftlyTileFrames?
    func body(content: Content) -> some View {
        // One shape for both cases, so the tile keeps its identity (and `reported`) when the asking stops.
        content
            .onGeometryChange(for: CGRect?.self) { frames == nil ? nil : $0.frame(in: .global) } action: { frame in
                guard let frames, let frame else { return }
                frames.report(id, frame)
                if reported !== frames { reported = frames }
            }
            .onChange(of: frames == nil) { _, gone in
                if gone { reported?.report(id, nil); reported = nil }
            }
            .onDisappear { reported?.report(id, nil); reported = nil }
    }
}

#if !os(tvOS)
/// The pointer on the tile. A tile whose size draws nothing for it carries neither the pointer's watch nor the task: a grid builds
/// a whole row of tiles in one frame while it scrolls.
private struct TileHover: ViewModifier {
    let watched: Bool
    @Binding var hovering: Bool
    let onRest: (() -> Void)?

    func body(content: Content) -> some View {
        if watched {
            content
                .onHover { hovering = $0 }
                .task(id: hovering) {
                    guard hovering, let onRest else { return }
                    try? await Task.sleep(for: SwiftlyTileTheme.hoverRest)
                    guard !Task.isCancelled else { return }
                    onRest()
                }
        } else {
            content
        }
    }
}
#endif

public struct SwiftlyTile<Content: View>: View {
    private let mode: SwiftlyTileMode
    private let size: SwiftlyTileSize
    private let title: String
    private let subtitle: String?
    private let progress: Double?
    private let badge: SwiftlyTileBadge?
    private let state: SwiftlyTileState
    private let width: CGFloat?
    private let fills: Bool
    private let look: SwiftlyTileLook
    private let subtitleLines: Int
    private let fixedLines: Bool
    private let faded: Bool
    private let showsCaption: Bool
    private let fadesIn: Bool
    private let corner: AnyView?
    private let leadingCorner: AnyView?
    private let accessibilityText: String?
    private let accessibilityState: String?
    private let action: (() -> Void)?
    private let onHoverRest: (() -> Void)?
    private let picture: Content

    @State private var hovering = false
    #if os(tvOS)
    @StateObject private var touch = SwiftlyRemoteTouch()
    #endif
    /// Picture and caption arrive together (`fadesIn`): the image alone fading in left the labels standing first.
    @State private var present = true
    @Environment(\.isFocused) private var focusedByEnvironment
    @Environment(\.swiftlyTilePressed) private var pressedByEnvironment
    @Environment(\.swiftlyTileShowsProgress) private var showsProgress
    @Environment(\.swiftlyTypeface) private var typeface
    @Environment(\.swiftlyTileFrames) private var tileFrames
    @Environment(\.swiftlyTileCorner) private var ownCorner
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// - `width`: the picture's width; `nil` is the mode's width for the size. The height follows the mode's ratio.
    /// - `fadesIn`: picture and caption fade in together on first appearance.
    /// - `fills`: the tile takes its column's width (a grid) and keeps the ratio; `width` then only sizes the decode.
    /// - `progress`: 0...1, drawn inside the picture's rounded edge.
    /// - `corner`: a custom mark at the top right (the Seerr status capsule) instead of a `badge`.
    /// - `leadingCorner`: a mark at the top left that belongs to the picture ("Läuft"): it grows and moves with the focused picture.
    /// - `accessibilityLabel`/`accessibilityValue`: what VoiceOver says; the title and subtitle if `nil`.
    /// - `onHoverRest`: the pointer rested 150 ms on the tile (Mac).
    public init(mode: SwiftlyTileMode, size: SwiftlyTileSize, title: String, subtitle: String? = nil,
                progress: Double? = nil, badge: SwiftlyTileBadge? = nil, state: SwiftlyTileState = .normal,
                width: CGFloat? = nil, fills: Bool = false, look: SwiftlyTileLook = SwiftlyTileLook(), subtitleLines: Int = 1,
                fixedLines: Bool = true, faded: Bool = false, showsCaption: Bool = true, fadesIn: Bool = false,
                corner: AnyView? = nil, leadingCorner: AnyView? = nil, accessibilityLabel: String? = nil, accessibilityValue: String? = nil,
                action: (() -> Void)? = nil, onHoverRest: (() -> Void)? = nil,
                @ViewBuilder picture: () -> Content) {
        self.mode = mode
        self.size = size
        self.title = title
        self.subtitle = subtitle
        self.progress = progress
        self.badge = badge
        self.state = state
        self.width = width
        self.fills = fills
        self.look = look
        self.subtitleLines = subtitleLines
        self.fixedLines = fixedLines
        self.faded = faded
        self.showsCaption = showsCaption
        self.fadesIn = fadesIn
        _present = State(initialValue: !fadesIn)
        self.corner = corner
        self.leadingCorner = leadingCorner
        self.accessibilityText = accessibilityLabel
        self.accessibilityState = accessibilityValue
        self.action = action
        self.onHoverRest = onHoverRest
        self.picture = picture()
    }

    // MARK: Rules

    /// The state the tile draws: a forced one, else what it senses.
    static func resolved(forced: SwiftlyTileState, size: SwiftlyTileSize, pressed: Bool, focused: Bool, hovering: Bool) -> SwiftlyTileState {
        // Watched and loading are marks of the content: the tile still answers hover, focus and press.
        if forced != .normal, forced != .watched, forced != .loading { return forced }
        if pressed { return .pressed }
        if size == .tv, focused { return .focused }
        // iPad answers a trackpad pointer like the Mac (onHover never fires for a finger).
        if size == .mac || size == .pad, hovering { return .hover }
        return .normal
    }

    private var current: SwiftlyTileState {
        Self.resolved(forced: state, size: size, pressed: pressedByEnvironment, focused: focusedByEnvironment, hovering: hovering)
    }
    private var isWatched: Bool { state == .watched || badge == .watched }
    private var isLoading: Bool { state == .loading }
    private var metrics: CGSize { SwiftlyTileMetrics.picture(mode, size, width: width) }
    private var radius: CGFloat { ownCorner ?? SwiftlyTileMetrics.radius(mode, size, width: width) }
    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: radius, style: .continuous) }
    private var focusedOnTV: Bool { size == .tv && current == .focused }
    private var animation: Animation? { SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion) }

    // MARK: Parts

    private var pictureArea: some View {
        ZStack(alignment: .bottom) {
            look.surface
            if isLoading {
                SwiftlyTileBreathe()
            } else {
                picture
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .clipped()
                    // No dim for a watched tile (covers keep their full colour, the check says it).
                if let progress, progress > 0, showsProgress {
                    progressLine(progress)
                }
            }
        }
        .modifier(PictureFrame(fills: fills, size: metrics, ratio: SwiftlyTileMetrics.ratio(mode)))
        .clipShape(shape)
        .overlay(alignment: .topTrailing) { if !isLoading { mark } }
        // Inside the picture's frame, before the focus look: the mark is part of the picture and goes where it goes.
        .overlay(alignment: .topLeading) { if !isLoading, let leadingCorner { leadingCorner } }
        .overlay {
            if SwiftlyTileMetrics.showsRing(current, size) {
                shape.inset(by: -SwiftlyTokens.State.focusRing)
                    .strokeBorder(look.accent, lineWidth: SwiftlyTokens.State.focusRing)
            }
        }
        // On iPad the pointer grows picture and caption together (`swiftlyHoverGrow` on the button style), not the picture alone.
        .scaleEffect(size == .pad || size == .tv ? 1 : SwiftlyTileMetrics.pictureScale(current, size))
        #if os(tvOS)
        // **Apple's own focus look**: lift, specular highlight and gimbal motion
        // from the system, on the picture only, as Apple's media catalog sample does. No own sheen band, tilt or shadow
        // on tvOS any more; Android TV keeps its own look from tv-spec.json. In the picture's own shape: without it the
        // effect drew a square rim around the round person pictures.
        .modifier(SwiftlyTileTVFocus(shape: shape, focused: focusedOnTV, touch: touch, reduceMotion: reduceMotion))
        // The system reads the effect's outline from the button border shape (Apple's catalog sample:
        // `.buttonBorderShape(.circle)`); a content shape alone left its default rounded square around the people.
        .buttonBorderShape(mode == .person ? .circle : .roundedRectangle(radius: radius))
        #endif
        // Inside a zoom source the picture alone is what flies into the page and back; the caption stays where it is.
        .swiftlyZoomPicture()
    }

    /// The line sits inside the rounded mask (an overlay outside it would stick out square past the corners), lifted off
    /// bright pictures by a short dark shade.
    private func progressLine(_ share: Double) -> some View {
        let height = SwiftlyTileMetrics.progressHeight(size)
        return ZStack(alignment: .bottom) {
            LinearGradient(colors: [SwiftlyTokens.Colors.scrimTileProgress.color, SwiftlyTokens.Colors.baseBlack.color.opacity(0)], startPoint: .bottom, endPoint: .top)
                .frame(height: SwiftlyTileTheme.progressShade * SwiftlyTileMetrics.typeFactor(size))
                .frame(maxHeight: .infinity, alignment: .bottom)
                .allowsHitTesting(false)
            ZStack(alignment: .leading) {
                Rectangle().fill(SwiftlyTokens.Colors.progressTrack.color)
                // Scaled from its leading edge: a long grid costs no layout pass.
                Rectangle().fill(look.accent).scaleEffect(x: min(max(share, 0), 1), y: 1, anchor: .leading)
            }
            .frame(height: height)
            // Flush along the picture's bottom edge on every device, as on iPhone and iPad (an inset capsule floated over the tile). The system sheen that
            // washed it is gone with the soft focus.
        }
        .accessibilityHidden(true)
    }

    @ViewBuilder private var mark: some View {
        if let corner {
            corner.padding(SwiftlyTileTheme.badgeInset)
        } else if let badge {
            SwiftlyTileBadgeView(badge: badge, factor: SwiftlyTileMetrics.badgeFactor(size)).padding(SwiftlyTileTheme.badgeInset)
        } else if state == .watched {
            SwiftlyTileBadgeView(badge: .watched, factor: SwiftlyTileMetrics.badgeFactor(size)).padding(SwiftlyTileTheme.badgeInset)
        }
    }

    /// The caption is never hidden for the zoom: the picture alone is the zoom's source (`swiftlyZoomPicture`).
    @ViewBuilder private var captionArea: some View {
        captionContent
            .background { if SwiftlyZoomCaptionMark.on { SwiftlyZoomCaptionMark(title: title) } }
    }

    @ViewBuilder private var captionContent: some View {
        if showsCaption {
            if isLoading {
                SwiftlyTileCaptionPlaceholder(factor: SwiftlyTileMetrics.typeFactor(size))
            } else {
                SwiftlyTileCaption(title: title, subtitle: subtitle,
                                   titleColor: titleColor, subtitleColor: look.subtitle,
                                   subtitleLines: mode == .person ? (size == .tv ? 2 : 1) : subtitleLines, fixedLines: fixedLines && mode != .person,
                                   monospacedSubtitle: mode != .person, factor: SwiftlyTileMetrics.typeFactor(size),
                                   centered: mode == .person, titleLines: mode == .person ? 2 : 1,
                                   wordWidth: mode == .person ? metrics.width + wordRoom : nil)
                    .padding(.horizontal, -wordRoom / 2)
                    .offset(y: focusedOnTV ? SwiftlyTileTheme.focusCaptionDrop : 0)
            }
        }
    }

    private var wordRoom: CGFloat { mode == .person && size == .tv ? SwiftlyTileTheme.tvPersonWordRoom : 0 }

    private var titleColor: Color {
        if size == .tv { return focusedOnTV ? look.title : look.titleQuiet }
        return isWatched || faded ? look.titleQuiet : look.title
    }

    private var column: some View {
        VStack(alignment: mode == .person ? .center : .leading,
               spacing: SwiftlyTileTheme.pictureGap * SwiftlyTileMetrics.typeFactor(size)) {
            pictureArea
            captionArea
        }
        .modifier(ColumnFrame(fills: fills, width: metrics.width, centered: mode == .person))
        .scaleEffect(SwiftlyTileMetrics.tileScale(current, reduceMotion: reduceMotion))
        .animation(animation, value: current)
    }

    private var spoken: String {
        accessibilityText ?? [title, subtitle].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
    }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        Group {
            if let action {
                Button(action: action) { column.contentShape(Rectangle()) }
                    .buttonStyle(SwiftlyTileButtonStyle())
            } else {
                column
            }
        }
        #if !os(tvOS)
        .modifier(TileHover(watched: size == .mac || size == .pad || onHoverRest != nil, hovering: $hovering, onRest: onHoverRest))
        #endif
        .modifier(TileFrameReport(frames: tileFrames))
        .opacity(present ? 1 : 0)
        .onAppear {
            guard !present else { return }
            withAnimation(animation) { present = true }
        }
        .environment(\.swiftlyTypeface, look.typeface ?? typeface)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: isLoading ? "" : spoken))
        .accessibilityValue(Text(verbatim: accessibilityState ?? ""))
        .accessibilityHidden(isLoading)
        .accessibilityAddTraits(action == nil ? [] : .isButton)
    }
}

// MARK: - Pieces

#if os(iOS)
/// Test probe (SWIFTLY_ZOOM_TOP_LOG): an empty, touch-free view under a tile's caption, so the zoom probe can read the
/// caption's opacity on screen frame by frame. Never built into the tree without the variable.
struct SwiftlyZoomCaptionMark: UIViewRepresentable {
    static let on = ProcessInfo.processInfo.environment["SWIFTLY_ZOOM_TOP_LOG"] != nil
    let title: String
    func makeUIView(context: Context) -> SwiftlyZoomCaptionMarkView { let v = SwiftlyZoomCaptionMarkView(); v.title = title; return v }
    func updateUIView(_ view: SwiftlyZoomCaptionMarkView, context: Context) { view.title = title }
}
final class SwiftlyZoomCaptionMarkView: UIView {
    var title = ""
    override init(frame: CGRect) { super.init(frame: frame); isUserInteractionEnabled = false }
    required init?(coder: NSCoder) { fatalError() }
}
#else
struct SwiftlyZoomCaptionMark: View {
    static let on = false
    let title: String
    var body: some View { EmptyView() }
}
#endif

/// A fixed picture frame, or (in a grid) the column's width at the mode's ratio.
private struct PictureFrame: ViewModifier {
    let fills: Bool
    let size: CGSize
    let ratio: CGFloat
    func body(content: Content) -> some View {
        if fills {
            content.frame(maxWidth: .infinity).aspectRatio(1 / ratio, contentMode: .fit)
        } else {
            content.frame(width: size.width, height: size.height)
        }
    }
}

private struct ColumnFrame: ViewModifier {
    let fills: Bool
    let width: CGFloat
    let centered: Bool
    func body(content: Content) -> some View {
        if fills {
            content.frame(maxWidth: .infinity, alignment: centered ? .center : .leading)
        } else {
            content.frame(width: width, alignment: centered ? .center : .leading)
        }
    }
}

/// The check or the short word at a tile's top right: white on the dark plate, not the accent (the accent carries
/// progress and selection; a mark is information).
struct SwiftlyTileBadgeView: View {
    let badge: SwiftlyTileBadge
    let factor: CGFloat
    @Environment(\.swiftlyTypeface) private var typeface

    var body: some View {
        // The type grows with the plate: at the TV factor the plate was twice as tall around iPhone-size words, so the
        // word read thin and small with too much room above and below.
        let token = SwiftlyTileCaption.scaled(SwiftlyTokens.TypeScale.captionStrong, factor)
        HStack(spacing: 4 * factor) {
            switch badge {
            case .watched:
                Image(systemName: "checkmark").font(typeface.font(token)).fontWeight(.bold)
            case .text(let text):
                Text(verbatim: text).font(typeface.font(token)).tracking(typeface.tracking(token)).lineLimit(1)
            }
        }
        .modifier(SwiftlyTileBadgePlate(factor: factor))
    }
}

/// The plate of a tile's top-right mark (the watched check, a word, the Seerr state): white on the dark plate,
/// 22 high, the small radius. One look for every mark, so a new kind of mark never draws its own plate.
public struct SwiftlyTileBadgePlate: ViewModifier {
    let factor: CGFloat
    public init(factor: CGFloat = 1) { self.factor = factor }

    public func body(content: Content) -> some View {
        content
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .padding(.horizontal, SwiftlyTokens.Size.tileBadgePadH * factor)
            .frame(height: SwiftlyTileTheme.badgeHeight * factor)
            .frame(minWidth: SwiftlyTileTheme.badgeHeight * factor)
            .background(SwiftlyTokens.Colors.badgeTileSurface.color, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small * factor, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// The loading surface: a slow breathing fill the size of the picture, never a spinner.
struct SwiftlyTileBreathe: View {
    var body: some View {
        SwiftlyLoopFrame(active: true) { loops, time in
            let fade = loops ? SwiftlyLoop.wave(time: time, period: SwiftlyTokens.Motion.skeleton.response * 2) : 1
            Rectangle().fill(SwiftlyTokens.Colors.surfaceControl.color)
                .opacity(SwiftlyTokens.State.skeletonLow + (1 - SwiftlyTokens.State.skeletonLow) * fade)
        }
        .accessibilityHidden(true)
    }
}

/// Two bars where the caption's two lines will stand: same line heights, so nothing moves when the text arrives.
struct SwiftlyTileCaptionPlaceholder: View {
    let factor: CGFloat
    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTileTheme.captionGap * factor) {
            SwiftlyTileBreathe().frame(height: SwiftlyTokens.Size.tileSkeletonTitleH * factor).clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Size.tileSkeletonTitleCorner * factor, style: .continuous))
                .frame(height: SwiftlyTokens.TypeScale.labelTile.lineHeight * factor)
            SwiftlyTileBreathe().frame(width: SwiftlyTokens.Size.tileSkeletonSubW * factor, height: SwiftlyTokens.Size.tileSkeletonSubH * factor).clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Size.tileSkeletonSubCorner * factor, style: .continuous))
                .frame(height: SwiftlyTokens.TypeScale.captionSmall.lineHeight * factor, alignment: .leading)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// MARK: - Caption

extension EnvironmentValues {
    /// A small mark in front of a tile's quiet line (Music: "on this device"); `nil`, the default, changes nothing.
    @Entry public var swiftlyTileLineMark: AnyView?
}

/// Caption under a tile: the title (label.tile) and one quiet line below it (caption.small). Model-free: strings and the
/// two colours go in. The width is the tile's; the part only sets type, gap and line limits.
public struct SwiftlyTileCaption: View {
    private let title: String
    private let subtitle: String?
    private let titleColor: Color
    private let subtitleColor: Color
    private let subtitleLines: Int
    private let fixedLines: Bool
    private let monospacedSubtitle: Bool
    private let baseFactor: CGFloat
    private let centered: Bool
    private let baseTitleLines: Int
    private let wordWidth: CGFloat?

    /// - `fixedLines`: every line gets its token line height, so tiles of a row end at the same height.
    /// - `factor`: type multiplier (Apple TV 2).
    public init(title: String, subtitle: String?, titleColor: Color, subtitleColor: Color,
                subtitleLines: Int = 1, fixedLines: Bool = false, monospacedSubtitle: Bool = false,
                factor: CGFloat = 1, centered: Bool = false, titleLines: Int = 1, wordWidth: CGFloat? = nil) {
        self.wordWidth = wordWidth
        self.title = title
        self.subtitle = subtitle
        self.titleColor = titleColor
        self.subtitleColor = subtitleColor
        self.subtitleLines = subtitleLines
        self.fixedLines = fixedLines
        self.monospacedSubtitle = monospacedSubtitle
        self.baseFactor = factor
        self.centered = centered
        self.baseTitleLines = titleLines
    }

    // Pure rules, apart from the view so a test can read them.
    static var titleToken: TypeToken { SwiftlyTokens.TypeScale.labelTile }
    static var subtitleToken: TypeToken { SwiftlyTokens.TypeScale.captionSmall }
    static func lineHeight(_ token: TypeToken, fixed: Bool) -> CGFloat? { fixed ? token.lineHeight : nil }
    public static func scaled(_ token: TypeToken, _ factor: CGFloat) -> TypeToken {
        factor == 1 ? token : TypeToken(size: token.size * factor, weight: token.weight, tracking: token.tracking * factor,
                                        lineHeight: token.lineHeight * factor)
    }

    @Environment(\.swiftlyTypeface) private var typeface
    @Environment(\.swiftlyTileLineMark) private var lineMark
    @Environment(\.swiftlyTileCaptionScales) private var follows
    @Environment(\.dynamicTypeSize) private var typeSize
    @ScaledMetric(relativeTo: .body) private var scaleOf15: CGFloat = 15

    /// The caller's multiplier, times the system text size where the tile follows it.
    private var factor: CGFloat { follows ? baseFactor * scaleOf15 / 15 : baseFactor }
    private var titleLines: Int { follows && typeSize.isAccessibilitySize ? max(baseTitleLines, 2) : baseTitleLines }

    /// The title as it is drawn. On Apple TV a name in a narrow column (the cast) breaks only between words and ends
    /// with "…" after a whole word: "Anna-Katharina Testmann-Schwarzenberger" broke at its hyphen and mid-word
    ///. Elsewhere the text system's own wrapping stays.
    private func shownTitle(_ token: TypeToken) -> String { wordLines(token) ?? title }

    /// The title broken by words, or nothing where the text system wraps it itself.
    private func wordLines(_ token: TypeToken) -> String? {
        #if os(tvOS)
        guard let wordWidth, titleLines > 1 else { return nil }
        // By family, as the app's `Font.custom` resolves it: `UIFont(name:)` wants a face name and fell back to the
        // wider system font, so no name ever fit.
        let font = UIFont(descriptor: UIFontDescriptor(fontAttributes: [.family: SwiftlyTokens.fontFamily]), size: token.size)
        // A small reserve for rounding between this measure and the drawn text.
        return Self.wordFit(title, lines: titleLines, width: wordWidth) {
            ($0 as NSString).size(withAttributes: [.font: font, .kern: token.tracking]).width * 1.02
        }
        #else
        return nil
        #endif
    }

    /// Greedy word wrap into at most `lines` lines. Words break only between words, and a double name too wide for one
    /// line only at its own hyphen ("Anna-" / "Katharina"), never inside a part. When the text does not fit, the last
    /// line ends with "…" after the last whole part. A part wider than the column is left to the text system (nil).
    static func wordFit(_ text: String, lines: Int, width: CGFloat, measure: (String) -> CGFloat) -> String? {
        // Pieces with what joins them to the next one: a space between words, nothing after a hyphen.
        var pieces: [(text: String, joiner: String)] = []
        for word in text.split(separator: " ").map(String.init) {
            if measure(word) <= width || !word.contains("-") {
                pieces.append((word.replacingOccurrences(of: "-", with: "\u{2011}"), " "))
            } else {
                let parts = word.split(separator: "-", omittingEmptySubsequences: false).map(String.init)
                for (n, part) in parts.enumerated() {
                    pieces.append(n < parts.count - 1 ? (part + "\u{2011}", "") : (part, " "))
                }
            }
        }
        guard let first = pieces.first, measure(first.text) <= width else { return nil }
        var rows: [String] = [first.text]
        var joiner = first.joiner
        for piece in pieces.dropFirst() {
            let joined = rows[rows.count - 1] + joiner + piece.text
            if measure(joined) <= width { rows[rows.count - 1] = joined; joiner = piece.joiner; continue }
            if rows.count < lines, measure(piece.text) <= width { rows.append(piece.text); joiner = piece.joiner; continue }
            var last = rows[rows.count - 1]
            while measure(last + "…") > width, let cut = last.lastIndex(where: { $0 == " " || $0 == "\u{2011}" }) {
                last = String(last[..<cut])
            }
            rows[rows.count - 1] = last + "…"
            break
        }
        return rows.joined(separator: "\n")
    }

    /// The quiet line. Built as `Text` all the way, since `monospacedDigit` exists only there.
    private func subtitleText(_ string: String) -> Text {
        let token = Self.scaled(Self.subtitleToken, factor)
        let text = Text(verbatim: string).font(typeface.font(token)).tracking(typeface.tracking(token))
        return monospacedSubtitle ? text.monospacedDigit() : text
    }

    private func quietLine(_ line: String, _ alignment: Alignment) -> some View {
        subtitleText(line)
            .frame(height: Self.lineHeight(Self.scaled(Self.subtitleToken, factor), fixed: fixedLines), alignment: alignment)
            .foregroundStyle(subtitleColor)
            .lineLimit(subtitleLines)
            .multilineTextAlignment(centered ? .center : .leading)
            .swiftlyWord(.line)
    }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        let titleToken = Self.scaled(Self.titleToken, factor)
        let alignment: Alignment = centered ? .center : .leading
        VStack(alignment: centered ? .center : .leading, spacing: SwiftlyTileTheme.captionGap * factor) {
            // One line unless the caller allows more: two would end the tiles of a row at different heights.
            let lines = wordLines(titleToken)
            Text(verbatim: lines ?? title)
                .font(typeface.font(titleToken)).tracking(typeface.tracking(titleToken))
                // Broken by words already: the text system must not wrap again (it broke "Anna-Katharina" at the
                // hyphen in a column a few points narrower than measured).
                .fixedSize(horizontal: lines != nil, vertical: false)
                // A second line at the accessibility sizes needs its own height.
                .frame(height: Self.lineHeight(titleToken, fixed: fixedLines && titleLines == baseTitleLines), alignment: alignment)
                .foregroundStyle(titleColor)
                .lineLimit(titleLines)
                .multilineTextAlignment(centered ? .center : .leading)
            if let lineMark {
                HStack(spacing: SwiftlyTokens.Spacing.xs) {
                    lineMark
                    if let subtitle { quietLine(subtitle, alignment) }
                }
                .frame(height: Self.lineHeight(Self.scaled(Self.subtitleToken, factor), fixed: fixedLines), alignment: alignment)
            } else if let subtitle {
                quietLine(subtitle, alignment)
            }
        }
    }
}


/// The watched dim only exists while it changes the picture (white 1 multiplies to nothing but still costs a filter).
struct WatchedDim: ViewModifier {
    let dims: Bool
    @ViewBuilder func body(content: Content) -> some View {
        if dims { content.colorMultiply(Color.swiftlyGrey(SwiftlyTokens.State.watchedBrightness)) } else { content }
    }
}

/// The focus shadow is only built on TV tiles (`applies` is fixed per tile); everywhere else it was an opacity-0 shadow.
struct TVFocusShadow: ViewModifier {
    let applies: Bool
    let focused: Bool
    @ViewBuilder func body(content: Content) -> some View {
        if applies { content.shadow(color: .black.opacity(focused ? SwiftlyTileTheme.tvFocusShadow : 0), radius: 24, y: 14) } else { content }
    }
}

