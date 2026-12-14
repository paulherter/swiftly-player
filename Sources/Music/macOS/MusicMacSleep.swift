import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **The sleep timer on the Mac** (the phone's `PlayerMoreMenu` level and `SleepHint`): a moon button in the full
/// player's transport opens the core's options (Aus, minutes, Ende des Songs) as a native menu with a check on the chosen
/// one; the hint under the seek line counts down while it runs. The core words the title and the options and runs the
/// timer; this file only draws it.
struct MusicMacSleepButton: View {
    let player: PlayerModel

    var body: some View {
        let menu = player.sleepMenu()
        let on = player.sleep.choice != .off
        Menu {
            Section(menu.title) {
                ForEach(Array(menu.options.enumerated()), id: \.offset) { _, option in
                    Button { player.setSleepTimer(option.choice) } label: {
                        if option.selected { Label(option.label, systemImage: "checkmark") } else { Text(verbatim: option.label) }
                    }
                }
            }
        } label: {
            Image(icon: "moon", size: 20)
                .foregroundStyle(on ? Theme.accent : Theme.fontQuiet)
                .frame(width: 40, height: 40)   // token-lint: allow transport hit area
                .modifier(MusicMacOnPlate(on: on))
                .contentShape(Rectangle())
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
        .pointerStyle(.link)
        .help(menu.title)
        .accessibilityLabel(Text(verbatim: menu.title))
        .accessibilityValue(Text(verbatim: menu.options.first { $0.selected }?.label ?? ""))
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier("music-sleep")
    }
}

/// The small hint under the seek line while the sleep timer runs: the moon and the time left (counted on the core's
/// clock); paused, the core has no end, so the chosen option's words stand there.
struct MusicMacSleepHint: View {
    let player: PlayerModel

    var body: some View {
        if player.sleep.choice != .off {
            if player.sleep.endsAt != nil {
                TimelineView(.periodic(from: .now, by: 1)) { _ in hint }
            } else {
                hint
            }
        }
    }

    private var hint: some View {
        HStack(spacing: SwiftlyTokens.Spacing.xs) {
            Image(icon: "moon", size: 12)   // token-lint: allow glyph beside the time
            Text(verbatim: text).monospacedDigit()
        }
        .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
        .foregroundStyle(Theme.accent)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(player.sleepMenu().title), \(text)"))
    }

    private var text: String {
        if let end = player.sleep.endsAt {
            return PlayerClock.text(max(end - player.monoNow(), 0).rounded(.up))
        }
        return player.sleepMenu().options.first { $0.selected }?.label ?? ""
    }
}
