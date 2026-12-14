import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **The full player inside the Mac window:** the cover on the left, title, seek line and transport on the right, and
/// beside them the lyrics or the queue (the iPad landscape layout). Esc or the close button returns to the window.
struct MusicMacFullPlayer: View {
    let player: PlayerModel
    let ui: MusicMacPlayerUI
    let session: MusicSession

    /// **The cover column grows with the window.** It was capped at 420 pt, a stamp on a 5K screen in full screen.
    /// Now it is about 60 percent of the window height (the title, seek line and transport keep the rest), never under
    /// the old small-window size.
    private static let coverShare: CGFloat = 0.6
    private static let coverMin: CGFloat = 420   // token-lint: allow full player cover floor, the old cap
    /// **The lyrics/queue column scales with the width between a floor and a reading-width ceiling** instead of a fixed
    /// 380: 28 percent of the window, at least 380 (the old width, so small windows look as before), at most 560.
    private static let paneShare: CGFloat = 0.28
    private static let paneMin: CGFloat = 380    // token-lint: allow full player pane floor, the old width
    private static let paneMax: CGFloat = 560    // token-lint: allow full player pane ceiling, lyrics reading width

    static func coverWidth(height: CGFloat) -> CGFloat { max(coverMin, height * coverShare) }
    static func paneWidth(width: CGFloat) -> CGFloat { min(paneMax, max(paneMin, width * paneShare)) }

    @FocusState private var playFocused: Bool

    var body: some View {
        let now = player.now
        ZStack(alignment: .topLeading) {
            Theme.reason.ignoresSafeArea()
            GeometryReader { window in
                HStack(alignment: .center, spacing: SwiftlyTokens.Spacing.xl) {
                    VStack(spacing: SwiftlyTokens.Spacing.lg) {
                        cover(now)
                        titleBlock(now)
                        MusicMacSeek(player: player)
                        MusicMacSleepHint(player: player)
                        transport(now)
                    }
                    .frame(maxWidth: Self.coverWidth(height: window.size.height))
                    .frame(maxWidth: .infinity)
                    pane
                        .frame(width: Self.paneWidth(width: window.size.width))
                }
            }
            .padding(MusicMacMetric.margin)
            closeButton
        }
        .onExitCommand { ui.close() }
        // With "Keyboard navigation" off in System Settings a button takes no focus, so `playFocused` stays false and
        // `onExitCommand` never fires: Esc is a window shortcut here, independent of focus.
        .background {
            Button(String(localized: "Wiedergabe schließen")) { ui.close() }
                .keyboardShortcut(.cancelAction)
                .focusable(false).opacity(0).allowsHitTesting(false).accessibilityHidden(true)
        }
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
        .accessibilityIdentifier("music-full-player")
        // Opening moves the keyboard focus onto play, so Space, Tab and Esc act inside the player.
        .onAppear { playFocused = true }
    }

    private func cover(_ now: NowPart) -> some View {
        let address = (now.cover?.px1000 ?? now.cover?.px600 ?? now.cover?.px300).flatMap(URL.init(string:))
        return Picture(url: address, ratio: 1, corner: SwiftlyTokens.Radius.tile, symbolText: "music.note.list", characterSize: 64)   // token-lint: allow cover of the full player
            .aspectRatio(1, contentMode: .fit)
    }

    private func titleBlock(_ now: NowPart) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                Text(verbatim: now.title)
                    .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                    .help(now.title)
                if let artist = now.artist, !artist.isEmpty {
                    Text(verbatim: artist)
                        .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(1)
                        .help(artist)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            // The heart already changes shape (filled); VoiceOver hears the state.
            iconButton(now.favourite ? "heart.fill" : "heart", label: Text("Gefällt mir"), color: now.favourite ? Theme.accent : Theme.fontQuiet) {
                player.toggleFavourite()
            }
            .accessibilityAddTraits(now.favourite ? .isSelected : [])
        }
    }

    private func transport(_ now: NowPart) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.xl) {
            iconButton("shuffle", label: Text("Zufall"), color: now.shuffle ? Theme.accent : Theme.fontQuiet, on: now.shuffle) {
                player.setShuffle(!now.shuffle)
            }
            iconButton("backward.fill", size: 26, label: Text("Vorheriger Titel"), color: Theme.font) { player.previous() }
            iconButton(now.playing ? "pause.fill" : "play.fill", size: 34, label: Text(now.playing ? "Pause" : "Abspielen"), color: Theme.font) {
                player.toggle()
            }
            .focused($playFocused)
            iconButton("forward.fill", size: 26, label: Text("Nächster Titel"), color: Theme.font) { player.next() }
            iconButton(now.repeat == .one ? "repeat.1" : "repeat", label: Text("Wiederholen"), color: now.repeat == .off ? Theme.fontQuiet : Theme.accent,
                       on: now.repeat != .off) {
                player.cycleRepeat()
            }
            .accessibilityValue(musicMacRepeatValue(now.repeat))
            MusicMacSleepButton(player: player)
            if let connect = session.connect {
                MusicMacDevicesButton(connect: connect, session: session)
                    .frame(width: 40, height: 40)   // token-lint: allow transport hit area
            }
        }
    }

    @ViewBuilder private var pane: some View {
        VStack(spacing: SwiftlyTokens.Spacing.md) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                paneTab("music.mic", Text("Liedtext"), .lyrics)
                paneTab("music.note.list", Text("Warteschlange"), .queue)
                Spacer(minLength: 0)
            }
            switch ui.pane {
            case .lyrics: MusicMacLyricsPane(player: player)
            case .queue: MusicMacQueuePane(player: player)
            }
        }
        .frame(maxHeight: .infinity, alignment: .top)
    }

    private func paneTab(_ icon: String, _ label: Text, _ wanted: MusicMacPane) -> some View {
        Button { ui.pane = wanted } label: {
            Image(icon: icon, size: 20)
                .foregroundStyle(ui.pane == wanted ? Theme.font : Theme.fontQuiet)
                .frame(width: 40, height: 32)   // token-lint: allow pane tab hit area
                .background(RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous)
                    .fill(Theme.font.opacity(ui.pane == wanted ? 0.18 : 0)))   // token-lint: allow plate like the phone's
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.15), value: ui.pane)   // token-lint: allow active plate
        .accessibilityLabel(label)
        .accessibilityAddTraits(ui.pane == wanted ? .isSelected : [])
    }

    private var closeButton: some View {
        Button { ui.close() } label: {
            Image(icon: "chevron.down", size: 15)   // token-lint: allow glyph inside the close button
                .foregroundStyle(Theme.font)
                .frame(width: 36, height: 36)   // token-lint: allow close button hit area
                .background(Circle().fill(Theme.raised))
                .contentShape(Circle())
        }
        .buttonStyle(Theme.PressButton())
        .padding(MusicMacMetric.margin / 2)
        .accessibilityLabel(Text("Wiedergabe schließen"))
        .accessibilityIdentifier("music-full-close")
    }

    /// `on` marks a switch (shuffle, repeat): its on state gets the plate and the selected trait, not only the colour.
    private func iconButton(_ icon: String, size: CGFloat = 20, label: Text, color: Color, on: Bool? = nil, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(icon: icon, size: size)
                .foregroundStyle(color)
                .frame(width: 40, height: 40)   // token-lint: allow transport hit area
                .modifier(MusicMacOnPlate(on: on ?? false))
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(label)
        .accessibilityAddTraits(on == true ? .isSelected : [])
    }
}

/// The seek line of the full player: the package's pointer time slider with elapsed and remaining beside it.
struct MusicMacSeek: View {
    let player: PlayerModel
    @State private var scrub: Double?

    var body: some View {
        // Local playback has no other clock: only this row re-reads the anchor, ten times a second while a song plays.
        TimelineView(.animation(minimumInterval: 0.1, paused: !(player.now.playing && scrub == nil))) { _ in row }
    }

    private var row: some View {
        let duration = player.now.duration ?? 0
        let position = min(max(scrub ?? player.position(), 0), max(duration, 0))
        return VStack(spacing: SwiftlyTokens.Spacing.xs) {
            SwiftlyTimeSlider(
                position: position, duration: duration, mode: .pointer,
                label: Text("Position"), spokenValue: PlayerClock.text(position),
                mask: { shape in
                    ZStack(alignment: .leading) {
                        Capsule().fill(SwiftlyTokens.Colors.progressTrack.color)
                        Capsule().fill(SwiftlyTokens.Colors.accentSelection.color).frame(width: shape.width * shape.share)
                    }
                    .frame(height: shape.raised ? 6 : 4)   // token-lint: allow the held bar grows from 4 to 6
                    .animation(Theme.motionReduced ? nil : shape.animation, value: shape.raised)
                },
                onScrub: { scrub = $0 },
                onCommit: { player.seek(to: $0); scrub = nil })
                .frame(height: 16)   // token-lint: allow pointer hit height
            HStack {
                Text(verbatim: PlayerClock.text(position))
                Spacer()
                Text(verbatim: duration > 0 ? "-" + PlayerClock.text(duration - position) : "")
            }
            .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
            .monospacedDigit()
            .foregroundStyle(Theme.fontQuiet)
        }
    }
}
