import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Einstellungen**, the Player's profile page (`ProfileView.newOrder` on redesign-next) with Music's entries: the
/// compact account card, "Funktionen", "Einstellungen" (one row per topic, each its own subpage), one "Hilfe" row in a
/// group of its own, the version line. Same parts, same order, same spacing as the Player: `CardView`, `SettingGroup`,
/// `SwiftlyRow`, `Footer`, the subpage frame `MusicSubpage` (the Player's `Subpage` list layout).
///
/// The settings look like the Player's settings, as designed there.
///
/// **What is bound.** Accounts come from `MusicSession.accounts`; every switch and quality row is bound to
/// `MusicSession.settings` (the core's `MusicSettingsVm`); nothing is stored on the side.
struct MusicSettingsScreen: View {
    /// Space the mini player takes at the bottom (no tab bar on this page).
    let bottomClearance: CGFloat

    @State private var page: MusicSettingsPage?
    /// "Wechseln" on the account card: the people of this device in the sheet (the Player's "Konto wechseln").
    @State private var accountPick = false

    private let session = AppCore.shared.session
    private var settings: MusicSettingsModel { session.settings }
    private var smart: SmartDownloadsView { session.smartDownloads.view }
    private var active: AccountRow? { session.accounts.rows.first(where: \.active) }

    var body: some View {
        MusicSubpage(title: String(localized: "Profil"), bottomClearance: bottomClearance) {
            MusicAccountCard(account: active, many: session.accounts.rows.count > 1,
                             open: { page = .konto }, pick: { accountPick = true })
                .padding(.top, Theme.cardGap)
            if active?.kind == .jellyfin {
                SettingGroup(title: "Funktionen") { DroppedNeedleSettingsRow() }
            }
            SettingGroup(title: "Einstellungen") {
                SwiftlyRow(.navigation, symbol: "play", title: Text("Wiedergabe"),
                           value: MusicQuality.name(settings.part.qualityWifiKbps), action: { page = .wiedergabe })
                SwiftlyRow(.navigation, symbol: "square.grid.2x2", title: Text("Aussehen"), action: { page = .aussehen })
                SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: Text("Downloads"),
                           value: ByteCountFormatter.string(fromByteCount: Int64(clamping: smart.autoBytes + smart.manualBytes), countStyle: .file),
                           action: { page = .downloads })
                SwiftlyRow(.navigation, symbol: "server.rack", title: Text("Server"),
                           value: active?.serverName, action: { page = .server })
            }
            // A normal row in a group like the others (the loose row looked random).
            SettingGroup {
                SwiftlyRow(.navigation, symbol: "lifepreserver", title: Text("Hilfe"), action: { page = .hilfe })
            }
            MusicVersionFooter()
        }
        .navigationDestination(item: $page) { page in
            switch page {
            case .konto: MusicKontoPage()
            case .wiedergabe: MusicPlaybackPage(bottomClearance: bottomClearance)
            case .downloads: MusicDownloadsPage()
            case .aussehen: MusicLookPage()
            case .server: MusicServerPage()
            case .hilfe: MusicHelpPage()
            }
        }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $accountPick, title: "Konto wechseln", entries: session.accounts.rows.map(MusicAccountChoice.init),
                         label: { $0.row.userName },
                         isSelected: { $0.row.active },
                         select: { choice in if !choice.row.active { session.switchTo(account: choice.row.key) } })
        }
        #if DEBUG
        // Proof run only (`-MusicProofSettings playback|offline|look|smart|eq|server`, `-MusicProofSettingsAct check|share|clear`):
        // headless runs have no touch input, so the subpage the hook names opens by script.
        .task {
            let defaults = UserDefaults.standard
            let proof = defaults.string(forKey: "MusicProofSettings")
            let act = defaults.string(forKey: "MusicProofSettingsAct")
            let target: MusicSettingsPage? = switch (proof, act) {
            case (_, "check"), ("server", _): .server
            case (_, "share"): .hilfe
            case (_, "clear"), ("offline", _), ("smart", _): .downloads
            case ("playback", _), ("eq", _): .wiedergabe
            case ("look", _): .aussehen
            default: nil
            }
            guard let target else { return }
            try? await Task.sleep(for: .seconds(1))
            page = target
        }
        #endif
    }
}

/// The subpages of Einstellungen.
enum MusicSettingsPage: Hashable, Identifiable {
    case konto, wiedergabe, downloads, aussehen, server, hilfe
    var id: Self { self }
}

/// One person in the "Konto wechseln" sheet.
private struct MusicAccountChoice: Identifiable {
    let row: AccountRow
    var id: String { row.key }
}

/// **The Player's `Subpage` in its list layout**, for Einstellungen and every page under it: the app's back arrow and
/// the title in one line (`fadingUnderSubpageHeader`), the groups scrolling under it, no system bar, the swipe from the
/// edge goes back. Margins as the Player's settings pages (`SettingsView`): the first group pulled up by
/// `firstGroupTrim`, `xl + lg` under the last one. iPad: the read width, leading-aligned like the Player's profile.
struct MusicSubpage<Content: View>: View {
    let title: String
    var bottomClearance: CGFloat = 0
    @ViewBuilder let content: () -> Content
    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.horizontalSizeClass) private var sizeClass

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                VStack(alignment: .leading, spacing: 0) { content() }
                    .padding(.top, -Theme.firstGroupTrim)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg + bottomClearance)
                    // Regular width (iPad): the groups stand centred at the read width, as on the other settings pages.
                    .musicReadColumn(wide: wide || Theme.isWide(sizeClass))
            }
            .scrollIndicators(.hidden)
            .fadingUnderSubpageHeader(title: title) { back() }
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
    }
}

/// The Player's compact account card (`AccountPane.compactCard`): picture, name, server and its kind; the card leads to
/// "Konto"; with more than one person "Wechseln" stands beside it.
private struct MusicAccountCard: View {
    let account: AccountRow?
    let many: Bool
    let open: () -> Void
    let pick: () -> Void
    @Environment(\.wide) private var wide

    var body: some View {
        CardView {
            HStack(spacing: 0) {
                Button(action: open) {
                    HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                        SwiftlyAvatar(name: account?.userName ?? "?", image: account?.imageUrl.flatMap(URL.init(string:)),
                                      size: 56)   // token-lint: allow as the Player's account card (ProfileCharacter 56)
                        VStack(alignment: .leading, spacing: 0) {
                            Text(verbatim: account?.userName ?? String(localized: "Angemeldet"))
                                .font(Theme.categoryLarge)
                                .tracking(Theme.lockCategory)
                                .foregroundStyle(Theme.font)
                            Text(verbatim: account?.serverName ?? "")
                                .growing(12)
                                .foregroundStyle(Theme.fontVeryQuiet)
                                .lineLimit(1)
                            Text(verbatim: AccountRow.serverName(account))
                                .growing(12)
                                .foregroundStyle(Theme.fontVeryQuiet)
                                .lineLimit(1)
                        }
                        // One account: the card leads to "Konto" like every other row, so it carries the same chevron.
                        if !many {
                            Spacer(minLength: 0)
                            Image(icon: "chevron.right", size: Theme.chevronSize)
                                .font(.app(size: Theme.chevronSize, weight: .semibold))
                                .foregroundStyle(Theme.font)
                                .accessibilityHidden(true)
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.vertical, Theme.rowPadV)
                    .frame(maxWidth: many ? nil : .infinity, minHeight: Theme.rowHeight, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
                if many {
                    Spacer(minLength: 0)
                    SwiftlyButton("Wechseln", glyph: Image(icon: "arrow.left.arrow.right", size: Theme.chevronSize),
                                  style: SwiftlyButtonStyle(.secondary, size: .compact, stretches: false), action: pick)
                        .padding(.horizontal, Theme.margin(wide: wide))
                }
            }
        }
    }
}

/// The version line under the last group, as on the Player's profile (`versionFooter`).
private struct MusicVersionFooter: View {
    @Environment(\.wide) private var wide

    var body: some View {
        Footer(Text(verbatim: MusicVersion.line))
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.top, SwiftlyTokens.Spacing.pageWide)
    }
}

// MARK: Konto

/// "Konto" (the Player's `KontoView`): the people of this device in the shared switcher, add an account, sign out.
private struct MusicKontoPage: View {
    private let session = AppCore.shared.session
    @State private var adding = false
    @State private var signOutSheet = false
    private var active: AccountRow? { session.accounts.rows.first(where: \.active) }

    var body: some View {
        MusicSubpage(title: String(localized: "Konto")) {
            SettingGroup(title: "Konten") {
                SwiftlySwitcher(.list,
                                people: session.accounts.rows.map { row in
                                    SwiftlySwitcherPerson(id: row.key, name: row.userName, under: row.serverName,
                                                          image: row.imageUrl.flatMap(URL.init(string:)), active: row.active)
                                },
                                checkGlyph: Image(icon: "checkmark", size: 16), accent: Theme.accent, line: Theme.line,
                                pick: { key in if key != active?.key { session.switchTo(account: key) } })
                    .appParts()
            }
            SettingGroup(title: "Hinzufügen") {
                SwiftlyRow(.navigation, symbol: "plus", title: Text("Konto hinzufügen"), action: { adding = true })
            }
            SettingGroup(title: "") {
                SwiftlyRow(.navigation, symbol: "rectangle.portrait.and.arrow.right", title: Text("Abmelden")) { signOutSheet = true }
            }
        }
        .navigationDestination(isPresented: $adding) { AddAccountScreen(model: session.signIn) }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $signOutSheet,
                         title: String(localized: "Von \(active?.userName ?? "") abmelden?"),
                         actions: [SwiftlySheetAction(symbol: "rectangle.portrait.and.arrow.right", title: Text("Abmelden"),
                                                      cautionary: true) { if let key = active?.key { session.signOut(account: key) } }],
                         note: "Du kannst dich jederzeit wieder anmelden.")
        }
    }
}

// MARK: Server

/// "Server" (the Player's "Server und Abgleich", `SettingsView.serverCard`): the connected server; tapping the row
/// checks it and the answer replaces the line under it (Moment..., then the result).
private struct MusicServerPage: View {
    private let session = AppCore.shared.session
    @State private var checking = false
    @State private var verification: String?
    private var active: AccountRow? { session.accounts.rows.first(where: \.active) }

    var body: some View {
        MusicSubpage(title: String(localized: "Server")) {
            SettingGroup(title: "Server") {
                Button { if !checking { runCheck() } } label: {
                    SwiftlyRow(.action, symbol: "server.rack", title: Text(verbatim: active?.serverName ?? "Server"),
                               under: Text(verbatim: line), trailingSymbol: "arrow.clockwise")
                }
                .buttonStyle(Theme.PressRow())
                .accessibilityHint(Text("Verbindung prüfen"))
            }
        }
        #if DEBUG
        .task {
            guard UserDefaults.standard.string(forKey: "MusicProofSettingsAct") == "check" else { return }
            try? await Task.sleep(for: .seconds(1.5))
            runCheck()
        }
        #endif
    }

    /// "Moment…" while the check runs, then its result; before that the kind of server.
    private var line: String {
        if checking { return String(localized: "Moment…") }
        if let verification { return verification }
        return AccountRow.serverName(active)
    }

    private func runCheck() {
        checking = true
        Task {
            let result = await session.checkConnection()
            switch result {
            case .ok(let ms, _): verification = String(localized: "Verbunden · \(Int(ms)) ms")
            case .unauthorized: verification = String(localized: "Nicht angemeldet")
            case .unreachable:
                verification = session.online ? String(localized: "Der Server antwortet nicht.") : String(localized: "Kein Netz")
            case .error: verification = String(localized: "Der Server antwortet nicht.")
            }
            checking = false
        }
    }
}

// MARK: Wiedergabe

/// "Wiedergabe": quality, levelling, crossfade, equalizer, lyrics and scrobbling.
private struct MusicPlaybackPage: View {
    let bottomClearance: CGFloat
    private let session = AppCore.shared.session
    private var settings: MusicSettingsModel { session.settings }
    /// The quality list that is open (one sheet for both rows, so the card slides up every time).
    @State private var qualityList: QualityList?
    @State private var qualityOpen = false
    @State private var equalizerOpen = false

    private enum QualityList { case wifi, cellular }

    var body: some View {
        MusicSubpage(title: String(localized: "Wiedergabe")) {
            SettingGroup(title: "Qualität") {
                SwiftlyRow(.navigation, symbol: "wifi", title: Text("Im WLAN"),
                           value: MusicQuality.name(settings.part.qualityWifiKbps), action: { open(.wifi) })
                SwiftlyRow(.navigation, symbol: "cellularbars", title: Text("Mobil"),
                           value: MusicQuality.name(settings.part.qualityCellularKbps), action: { open(.cellular) })
            }
            SettingGroup(title: "Klang") {
                SwiftlyRow(.toggle, symbol: "speaker.wave.2", title: Text("Lautstärke angleichen"),
                           isOn: bind(\.loudnessLevelling, settings.setLoudnessLevelling))
                // Keys `playback.crossfade_s`, `playback.eq_preset`, `playback.eq_custom` (this device only): the core tells the player live.
                CrossfadeRow()
                SwiftlyRow(.navigation, symbol: "slider.horizontal.3", title: Text("Equalizer"),
                           value: EqualizerScreen.presetName(settings.part.eqPreset), action: { equalizerOpen = true })
            }
            SettingGroup(title: "Liedtext") {
                SwiftlyRow(.toggle, symbol: "music.mic", title: Text("Liedtext"), isOn: bind(\.lyrics, settings.setLyrics))
                // Key `playback.lyrics_online` (synced): LrcLib answers when the server has no text. Only meaningful while lyrics are on.
                SwiftlyRow(.toggle, symbol: "globe", title: Text("Songtexte aus dem Netz (LrcLib)"),
                           under: Text("Dorthin gehen Künstler, Titel, Album und Länge."),
                           isOn: bind(\.lyricsOnline, settings.setLyricsOnline))
                    .disabled(!settings.part.lyrics)
            }
            SettingGroup {
                SwiftlyRow(.toggle, symbol: "chart.bar", title: Text("Wiedergaben melden"),
                           isOn: bind(\.scrobble, settings.setScrobble))
            }
        }
        .navigationDestination(isPresented: $equalizerOpen) { EqualizerScreen(bottomClearance: bottomClearance) }
        .overlay(alignment: .topTrailing) { qualitySheet }
        #if DEBUG
        .task {
            guard UserDefaults.standard.string(forKey: "MusicProofSettings") == "eq" else { return }
            try? await Task.sleep(for: .seconds(1))
            equalizerOpen = true
        }
        #endif
    }

    private func bind(_ keyPath: KeyPath<MusicSettingsPart, Bool>, _ set: @escaping @MainActor @Sendable (Bool) -> Void) -> Binding<Bool> {
        Binding(get: { settings.part[keyPath: keyPath] }, set: set)
    }

    private func open(_ list: QualityList) {
        qualityList = list
        qualityOpen = true
    }

    /// One sheet over a common row: the identity stays, only the entries change (see `PlaybackSettingsView.sheet`).
    private var qualitySheet: some View {
        let current = qualityList == .cellular ? settings.part.qualityCellularKbps : settings.part.qualityWifiKbps
        return SwiftlySheet(
            opened: $qualityOpen,
            title: qualityList == .cellular ? "Qualität mobil" : "Qualität im WLAN",
            entries: settings.qualityLevels.map { QualityEntry(kbps: $0) },
            label: { MusicQuality.name($0.kbps) },
            isSelected: { $0.kbps == current },
            select: { entry in
                if qualityList == .cellular { settings.setQualityCellular(entry.kbps) } else { settings.setQualityWifi(entry.kbps) }
            })
    }

    private struct QualityEntry: Identifiable {
        let kbps: UInt32
        var id: UInt32 { kbps }
    }
}

// MARK: Downloads

/// "Downloads": Wi-Fi only, Smart Downloads, the space used and removing everything.
private struct MusicDownloadsPage: View {
    private let session = AppCore.shared.session
    private var settings: MusicSettingsModel { session.settings }
    private var smart: SmartDownloadsView { session.smartDownloads.view }
    @State private var smartOpen = false
    /// "Alles Geladene entfernen" asks first.
    @State private var clearAsked = false

    var body: some View {
        MusicSubpage(title: String(localized: "Downloads")) {
            SettingGroup {
                SwiftlyRow(.toggle, symbol: "wifi", title: Text("Nur über WLAN"),
                           isOn: Binding(get: { settings.part.wifiOnlyDownloads }, set: settings.setWifiOnlyDownloads))
                // The core's `SmartDownloadsVm`: budget, kinds and the state; the host loop runs in `MusicSession`.
                SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: Text("Smart Downloads"),
                           under: Text(verbatim: smart.status),
                           value: smart.budgetChoices.first(where: \.selected)?.label, action: { smartOpen = true })
            }
            SettingGroup(title: "Speicher") {
                SwiftlyRow(.value, symbol: "internaldrive", title: Text("Auf diesem iPhone"),
                           value: ByteCountFormatter.string(fromByteCount: Int64(clamping: smart.autoBytes + smart.manualBytes), countStyle: .file))
                // Through the one download host: the core decides what goes, the host runs its delete commands.
                SwiftlyRow(.destructive, symbol: "trash", title: Text("Alles Geladene entfernen"),
                           dimmed: !session.smartDownloads.canRemoveAll,
                           action: session.smartDownloads.canRemoveAll ? { clearAsked = true } : nil)
            }
        }
        .navigationDestination(isPresented: $smartOpen) { SmartDownloadsScreen() }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $clearAsked, title: String(localized: "Alles Geladene entfernen?"),
                         actions: [SwiftlySheetAction(symbol: "trash", title: Text("Entfernen"), cautionary: true) { session.smartDownloads.removeAll() }],
                         note: "Alle geladenen Alben und Playlists verschwinden von diesem iPhone. Auf dem Server bleibt alles.")
        }
        #if DEBUG
        .task {
            let defaults = UserDefaults.standard
            let clear = defaults.string(forKey: "MusicProofSettingsAct") == "clear"
            let opensSmart = defaults.string(forKey: "MusicProofSettings") == "smart"
            guard clear || opensSmart else { return }
            try? await Task.sleep(for: .seconds(1.5))
            if clear { clearAsked = true } else { smartOpen = true }
        }
        #endif
    }
}

// MARK: Aussehen

/// "Aussehen": the cover in the player, the colour from the cover, the language.
private struct MusicLookPage: View {
    private let session = AppCore.shared.session
    private var settings: MusicSettingsModel { session.settings }
    @Environment(\.openURL) private var open
    /// "Cover im Player": the choice sheet and the stored choice (device only, read by the Wiedergabe sheet).
    @State private var coverOpen = false
    @AppStorage(PlayerCover.key) private var coverStyle = PlayerCover.framedValue

    var body: some View {
        MusicSubpage(title: String(localized: "Aussehen")) {
            SettingGroup {
                // Device only (`PlayerCover.key`): the Wiedergabe sheet reads it, the core knows nothing of it.
                SwiftlyRow(.navigation, symbol: "square.on.square", title: Text("Cover im Player"),
                           value: PlayerCover.name(coverStyle), action: { coverOpen = true })
                // Key `appearance.cover_tint` (synced): `CoverTintFeeder.tint(for:)` returns nothing when off.
                SwiftlyRow(.toggle, symbol: "circle.lefthalf.filled", title: Text("Farbe aus dem Cover"),
                           isOn: Binding(get: { settings.part.coverTint }, set: settings.setCoverTint))
            }
            SettingGroup {
                // The system keeps a language per app: this row opens it, nothing is stored here.
                SwiftlyRow(.navigation, symbol: "globe", title: Text("Sprache"), value: Self.languageName, external: true,
                           action: { if let url = URL(string: UIApplication.openSettingsURLString) { open(url) } })
            }
        }
        .overlay(alignment: .topTrailing) { coverSheet }
    }

    private var coverSheet: some View {
        SwiftlySheet(
            opened: $coverOpen,
            title: "Cover im Player",
            entries: [PlayerCover.framedValue, PlayerCover.borderlessValue].map { CoverEntry(id: $0) },
            label: { PlayerCover.name($0.id) },
            isSelected: { $0.id == coverStyle },
            select: { coverStyle = $0.id })
    }

    private struct CoverEntry: Identifiable { let id: String }

    private static var languageName: String? {
        let code = Locale.current.language.languageCode?.identifier ?? "de"
        return Locale.current.localizedString(forLanguageCode: code)?.localizedCapitalized
    }
}

// MARK: Hilfe

/// "Hilfe" (the Player's `HilfeView`): "Fehler melden" as its own page, Discord.
private struct MusicHelpPage: View {
    @Environment(\.openURL) private var open
    @State private var reportOpen = false

    var body: some View {
        MusicSubpage(title: String(localized: "Hilfe")) {
            SettingGroup(title: "Problem") {
                SwiftlyRow(.navigation, symbol: "ladybug", title: Text("Fehler melden"), action: { reportOpen = true })
                SwiftlyRow(.navigation, symbol: "bubble.left.and.bubble.right", title: Text("Discord beitreten")) { open(Community.discord) }
            }
        }
        .navigationDestination(isPresented: $reportOpen) { MusicReportPage() }
        #if DEBUG
        .task {
            guard UserDefaults.standard.string(forKey: "MusicProofSettingsAct") == "share" else { return }
            try? await Task.sleep(for: .seconds(1))
            reportOpen = true
        }
        #endif
    }
}

/// "Fehler melden" (the Player's `ReportView`): the report on GitHub, or only the log file.
private struct MusicReportPage: View {
    @Environment(\.openURL) private var open
    /// "Protokoll teilen": the file the share sheet shows.
    @State private var logFile: MusicLogFile?

    var body: some View {
        MusicSubpage(title: String(localized: "Fehler melden")) {
            SettingGroup(title: "") {
                SwiftlyRow(.navigation, symbol: "ladybug", title: Text("Auf GitHub melden"), under: Text("Mit deiner App-Version")) {
                    open(MusicVersion.errorReport)
                }
                SwiftlyRow(.navigation, symbol: "doc.text", title: Text("Protokoll teilen"),
                           under: Text("Die letzte Stunde, ohne Zugangsdaten")) { logFile = MusicLogFile.write() }
            }
        }
        .sheet(item: $logFile) { file in MusicShareSheet(file: file.url).presentationDetents([.medium, .large]) }   // glass-ok: the system share sheet (UIActivityViewController) is the one system sheet we keep
        #if DEBUG
        .task {
            guard UserDefaults.standard.string(forKey: "MusicProofSettingsAct") == "share" else { return }
            try? await Task.sleep(for: .seconds(1.5))
            logFile = MusicLogFile.write()
        }
        #endif
    }
}

// MARK: Helpers

private enum MusicQuality {
    static func name(_ kbps: UInt32) -> String {
        kbps == 0 ? String(localized: "Original") : String(localized: "\(kbps) kbit/s")
    }
}

/// The commit a device build came from (to-iphone.sh passes SWIFTLY_COMMIT), else the bundle version.
enum MusicBuild {
    static func label(_ info: [String: Any]?) -> String {
        if let commit = info?["SwiftlyCommit"] as? String, !commit.isEmpty, !commit.hasPrefix("$(") { return commit }
        return "Build \(info?["CFBundleVersion"] as? String ?? "?")"
    }
}

private enum MusicVersion {
    static var line: String {
        let info = Bundle.main.infoDictionary
        return "Swiftly Music \(info?["CFBundleShortVersionString"] as? String ?? "?") (\(MusicBuild.label(info)))"
    }

    static var errorReport: URL {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return Community.errorReport(version: line, platform: "iOS \(v.majorVersion).\(v.minorVersion).\(v.patchVersion)")
    }
}

/// "Konto hinzufügen": the sign-in flow as a pushed page; when the account is added the page goes away by itself.
private struct AddAccountScreen: View {
    let model: SignInModel
    @Environment(\.dismiss) private var back

    var body: some View {
        SignInScreen(model: model)
            .overlay(alignment: .topLeading) { SwiftlyBackButton(perform: { back() }).padding(.leading, 9) }   // token-lint: allow as the album nav row
            .background(Theme.reason.ignoresSafeArea())
            .toolbar(.hidden, for: .navigationBar)
            .background(MusicSwipeBack())
            .onAppear { model.reset() }
            .onChange(of: model.view.step) { _, step in if step == .signedIn { back() } }
    }
}

private extension AccountRow {
    /// The product name of the kind of server, the same in every language.
    static func serverName(_ account: AccountRow?) -> String {
        account?.kind == .subsonic ? "Navidrome" : "Jellyfin"
    }
}
