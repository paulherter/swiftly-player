import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **The now-playing bar at the bottom of the window:** the package's player bar (`SwiftlyMiniPlayer` in its Mac mode,
/// the same part as the phone's pill), fed by the core's player model, with the app's controls (shuffle, repeat, lyrics, queue,
/// volume) in the part's trailing slot. Cover and title open the full player.
struct MusicMacBar: View {
    let player: PlayerModel
    let ui: MusicMacPlayerUI
    let session: MusicSession
    /// Volume 0 to 1, kept across titles (the Player Mac's key); the value before a mute is kept to unmute.
    @AppStorage("playerLautstaerke") private var volume = 1.0
    @AppStorage("playerLautstaerkeDavor") private var volumePrior = 1.0

    var body: some View {
        let now = player.now
        // While another device plays and is mirrored, the bar shows its song and the buttons go to that device.
        let mirrored = session.connect.flatMap { connect in connect.remote?.song.map { (connect, $0, connect.remote?.phase == .playing) } }
        // Only the time row ticks (ten times a second, like the phone's `ConnectModel.remotePosition`): local playback has
        // no other clock, and while another device plays the core only reports now and then.
        let ticking = mirrored?.2 ?? (now.playing && !now.loadingVisible)
        let time: @MainActor () -> SwiftlyMiniTime = {
            let duration = mirrored?.1.duration ?? now.duration ?? 0
            let position = min(max(mirrored.map { $0.0.remotePosition() } ?? player.position(), 0), duration)
            return SwiftlyMiniTime(progress: duration > 0 ? position / duration : nil,
                                   elapsed: Self.clock(position), remaining: duration > 0 ? "-" + Self.clock(duration - position) : "")
        }
        let openTitle = mirrored?.1.title ?? now.title
        let openArtist = (mirrored?.1.artist ?? now.artist) ?? ""
        let openLabel = openArtist.isEmpty ? openTitle : "\(openTitle), \(openArtist)"
        let miniBar = SwiftlyMiniPlayer(
            app: .music, device: .mac,
            state: mirrored != nil ? (mirrored!.2 ? .playing : .paused) : now.loadingVisible ? .loading : (now.playing ? .playing : .paused),
            title: mirrored?.1.title ?? now.title, subtitle: (mirrored?.1.artist ?? now.artist) ?? "",
            toggle: { mirrored?.0.control(.toggle) ?? player.toggle() }, next: { mirrored?.0.control(.next) ?? player.next() },
            previous: { mirrored?.0.control(.previous) ?? player.previous() },
            time: time, ticking: ticking,
            cover: {
                let address = ((mirrored?.1.cover ?? now.cover)?.px300 ?? (mirrored?.1.cover ?? now.cover)?.px120).flatMap(URL.init(string:))
                Picture(url: address, width: 48, height: 48, corner: 0, symbolText: "music.note.list", characterSize: 20)   // token-lint: allow bar cover, the part clips it
            },
            trailing: { controls(now) }
        )
        // The part's bar has no open tap: a clear button over its left third (cover and the two lines) opens the player.
        return miniBar
            .overlay(alignment: .leading) {
                GeometryReader { box in
                    let side = max((box.size.width - SwiftlyTokens.Size.barCenter - SwiftlyTokens.Spacing.lg * 4) / 2, 0)
                    Button { ui.isOpen ? ui.close() : ui.open() } label: { Color.clear.contentShape(Rectangle()) }
                        .buttonStyle(.plain)
                        .frame(width: side)
                        .padding(.leading, SwiftlyTokens.Spacing.lg)
                        .accessibilityLabel(Text(verbatim: openLabel))
                        .accessibilityHint(Text("Wiedergabe öffnen"))
                        .accessibilityAddTraits(.isButton)
                        .help(openLabel)
                        .accessibilityIdentifier("music-bar-open")
                }
            }
            .accessibilityIdentifier("music-bar")
    }

    /// Shuffle, repeat, lyrics, queue and volume: the app's own controls on the right of the part's bar.
    @ViewBuilder private func controls(_ now: NowPart) -> some View {
        barButton("shuffle", Text("Zufall"), on: now.shuffle) { player.setShuffle(!now.shuffle) }
        barButton(now.repeat == .one ? "repeat.1" : "repeat", Text("Wiederholen"), on: now.repeat != .off,
                  value: musicMacRepeatValue(now.repeat)) { player.cycleRepeat() }
        barButton("music.mic", Text("Liedtext"), on: ui.isOpen && ui.pane == .lyrics) { ui.toggle(.lyrics) }
        barButton("music.note.list", Text("Warteschlange"), on: ui.isOpen && ui.pane == .queue) { ui.toggle(.queue) }
        if let connect = session.connect { MusicMacDevicesButton(connect: connect, session: session) }
        let sonos = session.connect.flatMap { $0.sonosName != nil ? $0 : nil }
        // While a Sonos group carries the sound, the slider is the group's volume (0...100 in the core), not this Mac's.
        let sliderValue = Binding<Double>(
            get: { sonos.map { Double($0.output.volume ?? 0) / 100 } ?? volume },
            set: { value in
                if let sonos { sonos.sonosVolume(Int((value * 100).rounded())) } else { volume = value; player.setVolume(value) }
            })
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            barButton(volume <= 0 ? "speaker.slash" : "speaker.wave.2", Text("Ton"), on: false) {
                if let sonos { sonos.sonosVolumeStep(-1); return }
                if volume > 0 { volumePrior = volume; volume = 0 } else { volume = max(volumePrior, 0.1) }
                player.setVolume(volume)
            }
            Slider(value: sliderValue, in: 0...1)
                .controlSize(.mini)
                .disabled(sonos != nil && sonos?.output.volume == nil)
                .frame(width: 80)   // token-lint: allow volume slider width
                .accessibilityLabel(Text("Lautstärke"))
        }
    }

    private func barButton(_ icon: String, _ label: Text, on: Bool, value: Text? = nil, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(icon: icon, size: 16)
                .frame(width: 28, height: 28)   // token-lint: allow bar button hit area
                .contentShape(Rectangle())
        }
        .buttonStyle(MusicMacBarButtonStyle(on: on))
        .accessibilityLabel(label)
        .accessibilityValue(value ?? Text(verbatim: ""))
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private static func clock(_ seconds: Double) -> String { PlayerClock.text(seconds) }
}

/// What VoiceOver says for the repeat button's mode (the phone's words).
func musicMacRepeatValue(_ mode: SwiftlyMusicCore.Repeat) -> Text {
    switch mode {
    case .off: Text("Aus")
    case .one: Text("Ein Lied")
    case .all: Text("Alle")
    }
}

/// The on state as a shape, not only a colour: the soft plate the full player's pane tabs wear.
struct MusicMacOnPlate: ViewModifier {
    let on: Bool

    func body(content: Content) -> some View {
        content.background(RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous)
            .fill(Theme.font.opacity(on ? 0.18 : 0)))   // token-lint: allow plate like the pane tabs
    }
}


/// A bar button: quiet glyph that lights up under the pointer (instant, it happens all day) and dips on press.
private struct MusicMacBarButtonStyle: ButtonStyle {
    let on: Bool
    @State private var hovering = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(on ? Theme.accent : (hovering ? Theme.font : Theme.fontQuiet))
            .modifier(MusicMacOnPlate(on: on))
            .scaleEffect(configuration.isPressed && !Theme.motionReduced ? 0.94 : 1)
            .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.12), value: configuration.isPressed)   // token-lint: allow press dip
            .onHover { hovering = $0 }
    }
}
