import SwiftUI
import SwiftlyMusicCore

/// "Überblenden" in Einstellungen > Wiedergabe: one settings row with the length beside the title and a slider under
/// it, "Aus" at the left end, up to the core's longest fade at the right (like Apple Music's crossfade). The core keeps
/// the value (`playback.crossfade_s`) and tells the player live; this row only reads `part.crossfadeS` and sends the
/// step. Songs that follow each other on one album stay gapless by the core's rule, whatever is set here.
struct CrossfadeRow: View {
    @Environment(\.wide) private var wide

    private let session = AppCore.shared.session
    private var settings: MusicSettingsModel { session.settings }

    var body: some View {
        let levels = settings.crossfadeLevels.map(Int.init)
        let low = levels.min() ?? 0
        let high = levels.max() ?? 12
        let seconds = Int(settings.part.crossfadeS)
        let name = MusicSettingsWords.fade(seconds)
        VStack(alignment: .leading, spacing: 0) {
            RowsLayout(symbol: "waveform", title: Text("Überblenden"),
                       under: Text("Blendet das Ende eines Songs in den nächsten. Songs, die auf einem Album direkt aufeinander folgen, bleiben lückenlos."),
                       dimmedDown: false) {
                Text(name).growing(15).foregroundStyle(Theme.font).lineLimit(1)   // token-lint: allow as ValueRow's value
            }
            .accessibilityHidden(true)
            StepSlider(axis: .horizontal, range: low...high, value: seconds, origin: low, detent: low,
                       label: Text("Überblenden"), spoken: Text(name),
                       commit: { settings.setCrossfade(UInt32($0)) })
                .accessibilityHint(Text("Blendet das Ende eines Songs in den nächsten. Songs, die auf einem Album direkt aufeinander folgen, bleiben lückenlos."))
                .padding(.leading, Theme.rowIconWidth + 14)   // token-lint: allow icon to title gap of a settings row
                .padding(.horizontal, Theme.margin(wide: wide))
            HStack {
                Text("Aus")
                Spacer(minLength: 0)
                Text(MusicSettingsWords.fade(high))
            }
            .growing(12)
            .foregroundStyle(Theme.fontVeryQuiet)
            .padding(.leading, Theme.rowIconWidth + 14)   // token-lint: allow icon to title gap of a settings row
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.bottom, Theme.rowPadV)
            .accessibilityHidden(true)
        }
    }
}
