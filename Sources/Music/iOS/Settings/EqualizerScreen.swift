import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// **Equalizer**, the subpage behind Einstellungen > Wiedergabe: the presets as a list with a checkmark, and the ten
/// bands of the curve that plays now as vertical sliders (-12 to +12 dB).
///
/// Built from the Player's settings parts (`CardView`, `SheetLine`, `Footer`, `GroupsTitle`, `fadingUnderSubpageHeader`)
/// and the settings' own `StepSlider`. The core keeps everything (`playback.eq_preset`, `playback.eq_custom`) and
/// tells the player live; the page reads `part` and sends intents. Moving a band of a fixed preset copies that preset
/// into "Eigene" and selects it (the core's rule), so the sliders always show the curve you hear.
struct EqualizerScreen: View {
    /// Space the mini player takes at the bottom (the page has no tab bar).
    var bottomClearance: CGFloat = 0
    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.horizontalSizeClass) private var sizeClass
    @ScaledMetric(relativeTo: .body) private var bandHeight: CGFloat = 180

    private let session = AppCore.shared.session
    private var settings: MusicSettingsModel { session.settings }
    private var part: MusicSettingsPart { settings.part }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        presets
                        curve.id("curve")
                    }
                    // Regular width (iPad): the groups stand centred at the read width, as on the other settings pages.
                    .musicReadColumn(wide: Theme.isWide(sizeClass))
                    .padding(.top, -Theme.firstGroupTrim)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg + bottomClearance)
                }
                .scrollIndicators(.hidden)
                #if DEBUG
                // Proof run only (`-MusicProofEqScroll 1`): headless runs have no touch input to scroll with.
                .task {
                    guard UserDefaults.standard.string(forKey: "MusicProofEqScroll") != nil else { return }
                    try? await Task.sleep(for: .seconds(1))
                    proxy.scrollTo("curve", anchor: .center)
                }
                #endif
            }
            .fadingUnderSubpageHeader(title: String(localized: "Equalizer")) { back() }
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
    }

    // MARK: Presets

    private var presets: some View {
        VStack(alignment: .leading, spacing: 0) {
            CardView {
                ForEach(Array(settings.eqPresets.enumerated()), id: \.element) { index, preset in
                    if index > 0 { SheetLine() }
                    presetRow(preset)
                }
            }
            Footer("Der Equalizer wirkt nach der Lautstärke-Angleichung. Aus lässt den Klang unverändert.")
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, 14)   // token-lint: allow as the Player's group footer
        }
        .padding(.top, 44)   // token-lint: allow clears the pinned header, no token yet
    }

    /// The selection row of the Player's sheets: the checkmark's place stays when it shows nothing.
    private func presetRow(_ preset: EqPreset) -> some View {
        let chosen = part.eqPreset == preset
        return Button { settings.setEqPreset(preset) } label: {
            HStack(spacing: 14) {   // token-lint: allow as the selection sheet's checkmark gap
                Image(icon: "checkmark", size: 17)
                    .font(Theme.bodyLarge)
                    .foregroundStyle(chosen ? Theme.font : .clear)
                    .frame(width: 18)
                    .accessibilityHidden(true)
                Text(MusicSettingsWords.preset(preset))
                    .growing(Theme.rowTitleSize, chosen ? .semibold : .regular)
                    .foregroundStyle(chosen ? Theme.font : Theme.fontQuiet)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.vertical, Theme.rowPadV)
            .frame(minHeight: Theme.rowHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    // MARK: Curve

    private var curve: some View {
        let gains = (0 ..< settings.eqBandFrequencies.count).map { band in
            band < part.eqGains.count ? Int(part.eqGains[band].rounded()) : 0
        }
        let flat = gains.allSatisfy { $0 == 0 }
        return VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 0) {
                GroupsTitle(text: "Kurve")
                Button { reset(gains) } label: {
                    Text("Zurücksetzen").growing(15).foregroundStyle(flat ? Theme.fontVeryQuiet : Theme.font)   // token-lint: allow as ValueRow's value
                        // 44 pt to tap: the padding counts only with a content shape; the outer minus keeps
                        // the heading where it stood.
                        .padding(.vertical, 12)   // token-lint: allow touch target of a text button
                        .padding(.leading, 12)    // token-lint: allow touch target of a text button
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                .padding(.vertical, -4)   // token-lint: allow keeps the heading's height
                .padding(.leading, -12)   // token-lint: allow keeps the heading's width
                .disabled(flat)
                .padding(.trailing, Theme.margin(wide: wide))
            }
            .padding(.top, Theme.groupTop)
            .padding(.horizontal, Theme.margin(wide: wide) - Theme.edgeSpacing)
            .padding(.bottom, 2)   // token-lint: allow as SettingGroup's heading
            CardView {
                HStack(spacing: 0) {
                    ForEach(Array(gains.enumerated()), id: \.offset) { band, db in
                        column(band: band, db: db)
                    }
                }
                .padding(.vertical, Theme.rowPadV)
                .padding(.horizontal, Theme.tileSpacing / 2)
            }
        }
    }

    private func column(band: Int, db: Int) -> some View {
        let hertz = band < settings.eqBandFrequencies.count ? settings.eqBandFrequencies[band] : 0
        let sign = MusicSettingsWords.signed(db)
        return VStack(spacing: 6) {   // token-lint: allow value, handle and frequency of one band
            Text(verbatim: sign)
                .growing(12, .medium)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.6)   // token-lint: allow a band is a tenth of the card
                .foregroundStyle(db == 0 ? Theme.fontVeryQuiet : Theme.font)
                .accessibilityHidden(true)
            StepSlider(axis: .vertical, range: -12 ... 12, value: db, origin: 0, detent: 0,
                       label: Text(verbatim: MusicSettingsWords.spokenFrequency(hertz)),
                       spoken: Text(String(localized: "\(sign) dB bei \(MusicSettingsWords.spokenFrequency(hertz))")),
                       commit: { settings.setEqBand(band, db: $0) })
                .frame(height: bandHeight)
            Text(verbatim: MusicSettingsWords.shortFrequency(hertz))
                .growing(12)
                .lineLimit(1)
                .minimumScaleFactor(0.6)   // token-lint: allow a band is a tenth of the card
                .foregroundStyle(Theme.fontVeryQuiet)
                .accessibilityHidden(true)
        }
        .frame(maxWidth: .infinity)
    }

    /// All ten bands back to 0 dB, as "Eigene" (the first band copies the preset in, the rest follow).
    private func reset(_ gains: [Int]) {
        Theme.jerk(.lightweight)
        for band in gains.indices { settings.setEqBand(band, db: 0) }
    }

    // MARK: Words

    static func presetName(_ preset: EqPreset) -> String { MusicSettingsWords.preset(preset) }
}
