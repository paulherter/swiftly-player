import SwiftUI

private typealias Tok = SwiftlyDesignTokens.Touch

// The head of the Wiedergabe sheet: lyrics or queue instead of the big cover. The cover is the same layer as
// before (`SheetCoverFlight`), it only flies to `SheetGeometry.headCover` by `SheetFlight.head`; this file holds
// what appears beside and below it. Everything is placed from the same `head` number by animatable modifiers,
// so the cover, the title row and the pane move as one, and a tap in the middle of the motion turns it round.

/// **Fades a layer in or out by `head`** (opacity and a small rise, no layout). `toward`: it belongs to the head
/// (0 = away, 1 = shown); otherwise it belongs to the cover view and leaves while the head comes in. `from`/`to`
/// is the stretch of `head` the fade runs over, so the new layer comes in only once the cover is on its way.
nonisolated struct HeadFade: ViewModifier, Animatable {
    var head: CGFloat
    let toward: Bool
    let from: CGFloat
    let to: CGFloat
    var rise: CGFloat = 0

    var animatableData: CGFloat {
        get { head }
        set { head = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        let w = SheetMix.ramp(head, from: from, to: to)
        let shown = toward ? w : 1 - w
        content
            .opacity(shown)
            .offset(y: (1 - shown) * rise)
    }
}

/// **The head row**: the small cover (a hole, the cover layer flies into it), title and artist, the heart. A tap
/// on the cover goes back to the big one; a drag closes the sheet like anywhere else.
struct HeadRow: View {
    let sheet: SheetState
    let now: NowPlayingSource
    let geo: SheetGeometry

    var body: some View {
        HStack(spacing: 12) {   // token-lint: allow draft 7 cover to title in the head row
            Button { sheet.send(.pane(.player)) } label: {
                Color.clear
                    .frame(width: SheetGeometry.headCoverSide, height: SheetGeometry.headCoverSide)
                    .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressButton())
            .accessibilityLabel(Text("Cover zeigen"))
            .accessibilityAddTraits(.isButton)
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow head row title to artist
                CrossFadeText(value: now.titleLine) { line in
                    Text(verbatim: line.id == now.id ? now.title : line.text)
                        .font(Font.appScaled(size: 17, weight: .semibold, relativeTo: .body))   // token-lint: allow Theme.categoryLarge, scaled
                        .foregroundStyle(Theme.font)
                        .lineLimit(1)
                }
                CrossFadeText(value: now.artistLine) { line in
                    Text(verbatim: line.id == now.id ? now.artist : line.text)
                        .font(Font.appScaled(size: 15, relativeTo: .subheadline))   // token-lint: allow Theme.body, scaled
                        .foregroundStyle(Theme.font)
                        .lineLimit(1)
                }
            }
            .dynamicTypeSize(...playerTextCap)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: [now.title, now.artist].filter { !$0.isEmpty }.joined(separator: ", ")))
            .accessibilityAddTraits(.isHeader)
            Button { now.toggleFavorite() } label: {
                Image(icon: now.isFavorite ? "heart.fill" : "heart", size: 22)
                    .font(.app(size: 22))
                    .foregroundStyle(now.isFavorite ? now.tints.heart : Theme.font)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressButton())
            .accessibilityLabel(Text("Favorit"))
            .accessibilityAddTraits(now.isFavorite ? .isSelected : [])
        }
        .padding(.horizontal, geo.headCover.minX)
        .frame(width: geo.full.width, height: SheetGeometry.headCoverSide, alignment: .leading)
    }
}

/// **The pane under the head row**: lyrics and queue stand in the tree once they were asked for and only fade
/// against each other (they are never built in the first frame of a swap). The top and the bottom run out softly.
struct PaneHost: View {
    let sheet: SheetState
    let now: NowPlayingSource

    /// The pane that was left a moment ago: it stays built until its fade-out is over, then it renders nothing at all
    /// (a hidden pane would otherwise re-run on every lyric line and every queue change). Lyrics follow the song
    /// when they come back (`onAppear`), the queue starts at its running song.
    @State private var leaving: SheetState.Pane?

    var body: some View {
        let pane = sheet.pane
        let lyricsLive = pane == .lyrics || leaving == .lyrics
        let queueLive = pane == .queue || leaving == .queue
        ZStack {
            if sheet.lyricsBuilt, lyricsLive {
                LyricsPane(now: now, active: pane == .lyrics)
                    .opacity(pane == .lyrics ? 1 : 0)
                    .allowsHitTesting(pane == .lyrics)
                    .accessibilityHidden(pane != .lyrics)
            }
            if sheet.queueBuilt, queueLive {
                QueuePane(now: now, active: pane == .queue)
                    .opacity(pane == .queue ? 1 : 0)
                    .allowsHitTesting(pane == .queue)
                    .accessibilityHidden(pane != .queue)
            }
        }
        .animation(Motion.fadeShort, value: pane)
        .onChange(of: pane) { old, _ in leaving = old }
        .task(id: pane) {
            guard leaving != nil else { return }
            try? await Task.sleep(for: .milliseconds(300))   // the swap takes 0.2 s
            if !Task.isCancelled { leaving = nil }
        }
        .mask {
            VStack(spacing: 0) {
                PaneEdge(rising: true).frame(height: PaneEdge.top)
                Color.black   // token-lint: allow soft edge mask
                PaneEdge(rising: false).frame(height: PaneEdge.bottom)
            }
        }
    }
}

/// **The soft top and bottom edge of lyrics and queue.** A plain two-colour gradient ends with a kink in its slope,
/// and the eye reads that kink as a line where the fade stops ("Linie oben und unten", Paul). This one follows a
/// smoothstep curve, so the slope runs out to zero at both ends, and it is longer than before (14 and 36 pt).
struct PaneEdge: View {
    let rising: Bool
    static let top: CGFloat = 28       // token-lint: allow soft edge of the panes, no token yet
    static let bottom: CGFloat = 56    // token-lint: allow soft edge of the panes, no token yet

    /// Opacity of the mask at `t` (0 at the pane's edge, 1 inside): smoothstep.
    static func opacity(at t: Double) -> Double {
        let x = min(max(t, 0), 1)
        return x * x * (3 - 2 * x)
    }

    var body: some View {
        let steps = 8
        let stops = (0 ... steps).map { i -> Gradient.Stop in
            let t = Double(i) / Double(steps)
            return .init(color: .black.opacity(Self.opacity(at: rising ? t : 1 - t)), location: t)   // token-lint: allow soft edge mask
        }
        LinearGradient(stops: stops, startPoint: .top, endPoint: .bottom)
    }
}

/// One calm line in the middle of a pane (no lyrics, switched off, failed), with an optional button.
struct PaneMessage: View {
    let text: Text
    var button: (title: Text, action: () -> Void)?

    var body: some View {
        VStack(spacing: 12) {   // token-lint: allow message to button
            Spacer(minLength: 0)
            text
                .growing(Theme.bodyStep)
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
            if let button {
                Button(action: button.action) {
                    button.title
                        .growing(Theme.listTitleStep)
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 16)   // token-lint: allow retry capsule inset, no token yet
                        .frame(minHeight: 44)
                        .background(Theme.raised, in: Capsule())
                        .contentShape(Capsule())
                }
                .buttonStyle(Theme.PressButton())
            }
            Spacer(minLength: 0)
            Color.clear.frame(height: 80)   // token-lint: allow optical centre above the middle
        }
        .padding(.horizontal, CGFloat(Tok.musicSheetInset))
        .frame(maxWidth: .infinity)
    }
}
