import AppKit
import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// The subpages of Einstellungen on the Mac that the phone has too: Equalizer, Überblenden, Smart Downloads detail.
/// Same core models and words as `EqualizerScreen`, `CrossfadeRow` and `SmartDownloadsScreen` (`MusicSettingsWords`,
/// the shared `StepSlider`); the core keeps every value and tells the player live.
extension MusicMacSettings {
    // MARK: Überblenden

    /// One row with the length beside the title and a slider under it, "Aus" at the left end.
    @ViewBuilder var crossfade: some View {
        let levels = settings.crossfadeLevels.map(Int.init)
        let low = levels.min() ?? 0
        let high = levels.max() ?? 12
        let seconds = Int(settings.part.crossfadeS)
        let hint = String(localized: "Blendet das Ende eines Songs in den nächsten. Songs, die auf einem Album direkt aufeinander folgen, bleiben lückenlos.")
        SwiftlyRow(.value, symbol: "waveform", title: Text("Überblenden"), under: Text(verbatim: hint),
                   value: MusicSettingsWords.fade(seconds))
        StepSlider(axis: .horizontal, range: low ... high, value: seconds, origin: low, detent: low,
                   label: Text("Überblenden"), spoken: Text(MusicSettingsWords.fade(seconds)),
                   commit: { settings.setCrossfade(UInt32($0)) })
            .padding(.horizontal, SwiftlyTokens.Spacing.md)
        HStack {
            Text("Aus")
            Spacer(minLength: 0)
            Text(MusicSettingsWords.fade(high))
        }
        .font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
        .padding(.horizontal, SwiftlyTokens.Spacing.md)
        .padding(.bottom, SwiftlyTokens.Spacing.sm)
        .accessibilityHidden(true)
    }

    // MARK: Equalizer

    @ViewBuilder var equalizerPage: some View {
        let part = settings.part
        let gains = (0 ..< settings.eqBandFrequencies.count).map { band in
            band < part.eqGains.count ? Int(part.eqGains[band].rounded()) : 0
        }
        SettingGroup {
            ForEach(settings.eqPresets, id: \.self) { preset in
                SwiftlyRow(.listEntry, title: Text(verbatim: MusicSettingsWords.preset(preset)),
                           selected: part.eqPreset == preset, action: { settings.setEqPreset(preset) })
            }
        }
        Text("Der Equalizer wirkt nach der Lautstärke-Angleichung. Aus lässt den Klang unverändert.")
            .font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
            .padding(.top, SwiftlyTokens.Spacing.sm).padding(.horizontal, SwiftlyTokens.Spacing.md)
        group("Kurve") {
            HStack(spacing: 0) {
                ForEach(Array(gains.enumerated()), id: \.offset) { band, db in
                    bandColumn(band: band, db: db)
                }
            }
            .padding(.vertical, SwiftlyTokens.Spacing.md)
            SwiftlyRow(.action, symbol: "arrow.counterclockwise", title: Text("Zurücksetzen"),
                       dimmed: gains.allSatisfy { $0 == 0 },
                       action: gains.allSatisfy { $0 == 0 } ? nil : {
                           for band in gains.indices { settings.setEqBand(band, db: 0) }
                       })
        }
    }

    private func bandColumn(band: Int, db: Int) -> some View {
        let hertz = band < settings.eqBandFrequencies.count ? settings.eqBandFrequencies[band] : 0
        let sign = MusicSettingsWords.signed(db)
        return VStack(spacing: SwiftlyTokens.Spacing.sm) {
            Text(verbatim: sign).font(Theme.small).monospacedDigit().lineLimit(1)
                .foregroundStyle(db == 0 ? Theme.fontVeryQuiet : Theme.font)
                .accessibilityHidden(true)
            StepSlider(axis: .vertical, range: -12 ... 12, value: db, origin: 0, detent: 0,
                       label: Text(verbatim: MusicSettingsWords.spokenFrequency(hertz)),
                       spoken: Text(String(localized: "\(sign) dB bei \(MusicSettingsWords.spokenFrequency(hertz))")),
                       commit: { settings.setEqBand(band, db: $0) })
                .frame(height: 160)
            Text(verbatim: MusicSettingsWords.shortFrequency(hertz)).font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
                .accessibilityHidden(true)
        }
        .frame(maxWidth: .infinity)
    }

    // MARK: Smart Downloads

    @ViewBuilder var smartDownloadsPage: some View {
        let view = smart
        let on = view.settings.budget != .off
        SettingGroup {
            SwiftlyRow(.value, symbol: MusicSettingsWords.symbol(view.state), title: Text(verbatim: view.status),
                       under: on ? Text("\(MusicSettingsWords.size(view.autoBytes)) von \(MusicSettingsWords.size(view.budgetBytes))") : nil,
                       value: nil)
            if on {
                SwiftlyProgress(view.fraction, mode: .row)
                    .padding(.horizontal, SwiftlyTokens.Spacing.md)
                    .padding(.bottom, SwiftlyTokens.Spacing.md)
                    .accessibilityHidden(true)
            }
            if view.state == .error {
                SwiftlyRow(.action, symbol: "arrow.clockwise", title: Text("Erneut versuchen"),
                           action: { session.smartDownloads.refresh() })
            }
            SwiftlyRow(.value, symbol: "arrow.down.circle", title: Text(verbatim: view.manualLabel),
                       value: MusicSettingsWords.size(view.manualBytes))
        }
        SettingGroup(title: LocalizedStringKey(view.budgetTitle)) {
            ForEach(Array(view.budgetChoices.enumerated()), id: \.offset) { _, choice in
                SwiftlyRow(.listEntry, title: Text(verbatim: choice.label), selected: choice.selected,
                           action: { settings.setSmartBudget(choice.budget) })
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.lg)
        group("Was geladen wird") {
            ForEach(Array(view.kindChoices.enumerated()), id: \.element.kind) { _, choice in
                SwiftlyRow(.toggle, symbol: MusicSettingsWords.symbol(choice.kind), title: Text(verbatim: choice.label),
                           isOn: Binding(get: { choice.on }, set: { settings.setSmartKind(choice.kind, on: $0) }))
                    .disabled(!on)
            }
        }
        Text(verbatim: view.footer).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
            .padding(.top, SwiftlyTokens.Spacing.sm).padding(.horizontal, SwiftlyTokens.Spacing.md)
    }
}

/// "Protokoll teilen" on the Mac: the last hour worded by the core (`logShareText`), saved through the save panel.
@MainActor
enum MusicMacLogFile {
    static func text(now: Date = Date()) -> String {
        let info = Bundle.main.infoDictionary
        let version = "\(info?["CFBundleShortVersionString"] as? String ?? "?") (\(info?["CFBundleVersion"] as? String ?? "?"))"
        let v = ProcessInfo.processInfo.operatingSystemVersion
        let system = SwiftlyMusicCore.logShareSystemMacos(
            major: Int64(v.majorVersion), minor: Int64(v.minorVersion), patch: Int64(v.patchVersion))
        return SwiftlyMusicCore.logShareText(
            version: version, system: system, nowUnixSeconds: now.timeIntervalSince1970,
            lines: LogRing.shared.excerpt(seconds: 3600, now: now))
    }

    static func save() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = SwiftlyMusicCore.logShareFileName()
        panel.canCreateDirectories = true
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { try Data(text().utf8).write(to: url, options: .atomic) } catch {
            print("[music-log] could not write the log file: \(error.localizedDescription)")
        }
    }
}
