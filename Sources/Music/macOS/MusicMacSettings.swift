import AppKit
import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// The pages of Einstellungen on the Mac; `nil` is the root.
enum MusicMacSettingsPage: Hashable {
    case konto, wiedergabe, downloads, aussehen, hilfe, addAccount, equalizer, smartDownloads
}

/// Which page the Settings window shows. The sidebar's account circle sets `.konto` and opens the window.
@MainActor
@Observable
final class MusicMacSettingsNav {
    static let shared = MusicMacSettingsNav()
    var page: MusicMacSettingsPage?
}

/// **Einstellungen (⌘,)**, laid out like the Player Mac's settings tree (`MacSettingsTree`): a large title, groups of
/// `SwiftlyRow`s in `SettingGroup`s at the read column, a topic opens as its own page with the arrow at the top left.
/// Same topics and core settings as the phone (`MusicSettingsScreen`): Konto, Wiedergabe, Downloads, Aussehen, Hilfe.
/// Equalizer and Smart Downloads are subpages of Wiedergabe and Downloads (`MusicMacSettingsPages.swift`).
struct MusicMacSettings: View {
    let session = AppCore.shared.session
    let nav = MusicMacSettingsNav.shared
    var settings: MusicSettingsModel { session.settings }
    var smart: SmartDownloadsView { session.smartDownloads.view }
    private var active: AccountRow? { session.accounts.rows.first(where: \.active) }

    @Environment(\.openURL) private var openURL
    @AppStorage("appearance.player_cover") private var coverStyle = "frame"
    /// The choice row that is open (its entries show under it), like the Player Mac's tree.
    @State private var opened: String?
    @State private var checking = false
    @State private var verification: String?
    @State private var askSignOut: AccountRow?
    @State private var askClear = false

    var body: some View {
        Group {
            if nav.page == .addAccount {
                MusicMacSignIn(model: session.signIn, onBack: { nav.page = .konto })
                    .onAppear { session.signIn.reset() }
                    .onChange(of: session.signIn.view.step) { _, step in if step == .signedIn { nav.page = .konto } }
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        header
                        column.frame(maxWidth: 470, alignment: .topLeading)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Theme.edgeSpacing)
                    .padding(.top, Theme.contentTop)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
                }
                .scrollIndicators(.never)
            }
        }
        .environment(\.swiftlyTypeface, .app)
        .frame(width: 600, height: 640)
        .background(Theme.reason.ignoresSafeArea())
        .preferredColorScheme(.dark)
        .animation(Theme.motionReduced ? nil : Theme.tokenSelect, value: nav.page)
        .alert(String(localized: "Von \(askSignOut?.userName ?? "") abmelden?"), isPresented: Binding(get: { askSignOut != nil }, set: { if !$0 { askSignOut = nil } })) {
            // Return must not confirm by accident: the default button is "Abbrechen".
            Button(String(localized: "Abbrechen"), role: .cancel) {}.keyboardShortcut(.defaultAction)
            Button(String(localized: "Abmelden"), role: .destructive) { if let row = askSignOut { session.signOut(account: row.key) } }
        } message: { Text("Du kannst dich jederzeit wieder anmelden.") }
        .alert(String(localized: "Alles Geladene entfernen?"), isPresented: $askClear) {
            Button(String(localized: "Abbrechen"), role: .cancel) {}.keyboardShortcut(.defaultAction)
            Button(String(localized: "Entfernen"), role: .destructive) { session.smartDownloads.removeAll() }
        } message: { Text("Alle geladenen Alben und Playlists verschwinden von diesem Mac. Auf dem Server bleibt alles.") }
    }

    // MARK: Header

    private func goBack() {
        nav.page = nav.page == .equalizer ? .wiedergabe : nav.page == .smartDownloads ? .downloads : nil
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            if nav.page != nil {
                Button { goBack() } label: { Image(icon: "chevron.left", size: 18) }
                    .buttonStyle(.plain).foregroundStyle(Theme.font)
                    .frame(width: 32, height: 32)
                    .accessibilityLabel(Text("Zurück"))
                    .background {
                        // ⌘[ is a keyboard action: no slide.
                        Button("Zurück") {
                            var transaction = Transaction()
                            transaction.disablesAnimations = true
                            withTransaction(transaction) { goBack() }
                        }
                        .keyboardShortcut("[", modifiers: .command).opacity(0).allowsHitTesting(false).accessibilityHidden(true)
                    }
            }
            Text(verbatim: title).font(Theme.titleLarge).tracking(Theme.lockTitle).foregroundStyle(Theme.font)
                .accessibilityAddTraits(.isHeader)
        }
        .padding(.bottom, SwiftlyTokens.Spacing.sm)
    }

    private var title: String {
        switch nav.page {
        case nil: String(localized: "Einstellungen")
        case .konto, .addAccount: String(localized: "Konto")
        case .wiedergabe: String(localized: "Wiedergabe")
        case .downloads: String(localized: "Downloads")
        case .aussehen: String(localized: "Aussehen")
        case .hilfe: String(localized: "Hilfe")
        case .equalizer: String(localized: "Equalizer")
        case .smartDownloads: String(localized: "Smart Downloads")
        }
    }

    @ViewBuilder private var column: some View {
        switch nav.page {
        case nil: root
        case .konto, .addAccount: konto
        case .wiedergabe: wiedergabe
        case .downloads: downloads
        case .aussehen: aussehen
        case .hilfe: hilfe
        case .equalizer: equalizerPage
        case .smartDownloads: smartDownloadsPage
        }
    }

    // MARK: Root

    @ViewBuilder private var root: some View {
        group("Konto") {
            SwiftlyRow(.navigation, symbol: "person.crop.circle", title: Text(verbatim: active?.userName ?? ""),
                       value: active?.serverName, action: { nav.page = .konto })
        }
        group("Einstellungen") {
            SwiftlyRow(.navigation, symbol: "play", title: Text("Wiedergabe"),
                       value: Self.qualityName(settings.part.qualityWifiKbps), action: { nav.page = .wiedergabe })
            SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: Text("Downloads"),
                       value: ByteCountFormatter.string(fromByteCount: Int64(clamping: smart.autoBytes + smart.manualBytes), countStyle: .file),
                       action: { nav.page = .downloads })
            SwiftlyRow(.navigation, symbol: "circle.lefthalf.filled", title: Text("Aussehen"),
                       value: Self.coverName(coverStyle), action: { nav.page = .aussehen })
        }
        SettingGroup {
            SwiftlyRow(.navigation, symbol: "lifepreserver", title: Text("Hilfe"), action: { nav.page = .hilfe })
        }
        Text(verbatim: Self.versionLine).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
            .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    // MARK: Konto

    @ViewBuilder private var konto: some View {
        if let active {
            HStack(spacing: SwiftlyTokens.Spacing.lg) {
                SwiftlyLoginAvatar(name: active.userName, image: active.imageUrl, size: 64)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: active.userName).font(Theme.listTitle).foregroundStyle(Theme.font)
                    Text(verbatim: active.serverName).font(Theme.small).foregroundStyle(Theme.fontQuiet)
                }
            }
            .padding(.top, SwiftlyTokens.Spacing.md)
            .accessibilityElement(children: .combine)
        }
        group("Konten") {
            ForEach(session.accounts.rows, id: \.key) { row in
                SwiftlyRow(.choice, symbol: "externaldrive.connected.to.line.below", name: row.serverName,
                           under: Text(verbatim: row.userName),
                           value: row.active ? String(localized: "Aktiv") : nil,
                           action: { if !row.active { session.switchTo(account: row.key) } })
            }
        }
        group("Hinzufügen") {
            SwiftlyRow(.navigation, symbol: "plus", title: Text("Konto hinzufügen"),
                       under: Text("Jellyfin oder Navidrome"), action: { nav.page = .addAccount })
        }
        SettingGroup {
            // A real round trip through the core (`MusicCore.checkConnection`); the result stands under the title.
            SwiftlyRow(.action, symbol: "wifi", title: Text("Verbindung prüfen"),
                       under: verification.map { Text(verbatim: $0) },
                       value: checking ? String(localized: "Moment…") : nil,
                       action: checking ? nil : { runCheck() })
            if let active {
                SwiftlyRow(.destructive, symbol: "rectangle.portrait.and.arrow.right", title: Text("Abmelden"),
                           action: { askSignOut = active })
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.lg)
    }

    private func runCheck() {
        checking = true
        Task {
            switch await session.checkConnection() {
            case .ok(let ms, _): verification = String(localized: "Verbunden · \(Int(ms)) ms")
            case .unauthorized: verification = String(localized: "Nicht angemeldet")
            case .unreachable:
                verification = session.online ? String(localized: "Der Server antwortet nicht.") : String(localized: "Kein Netz")
            case .error: verification = String(localized: "Der Server antwortet nicht.")
            }
            checking = false
        }
    }

    // MARK: Wiedergabe

    @ViewBuilder private var wiedergabe: some View {
        group("Qualität") {
            qualityRow(key: "wifi", symbol: "wifi", title: "Im WLAN", current: settings.part.qualityWifiKbps, set: settings.setQualityWifi)
            qualityRow(key: "cellular", symbol: "cellularbars", title: "Mobil", current: settings.part.qualityCellularKbps, set: settings.setQualityCellular)
        }
        group("Klang") {
            SwiftlyRow(.toggle, symbol: "speaker.wave.2", title: Text("Lautstärke angleichen"),
                       isOn: Binding(get: { settings.part.loudnessLevelling }, set: settings.setLoudnessLevelling))
            SwiftlyRow(.navigation, symbol: "slider.horizontal.3", title: Text("Equalizer"),
                       value: MusicSettingsWords.preset(settings.part.eqPreset), action: { nav.page = .equalizer })
        }
        group("Überblenden") {
            crossfade
        }
        group("Liedtext") {
            SwiftlyRow(.toggle, symbol: "music.mic", title: Text("Liedtext"),
                       isOn: Binding(get: { settings.part.lyrics }, set: settings.setLyrics))
            SwiftlyRow(.toggle, symbol: "globe", title: Text("Songtexte aus dem Netz (LrcLib)"),
                       under: Text("Dorthin gehen Künstler, Titel, Album und Länge."),
                       isOn: Binding(get: { settings.part.lyricsOnline }, set: settings.setLyricsOnline))
                .disabled(!settings.part.lyrics)
        }
        SettingGroup {
            SwiftlyRow(.toggle, symbol: "chart.bar", title: Text("Wiedergaben melden"),
                       isOn: Binding(get: { settings.part.scrobble }, set: settings.setScrobble))
        }
        .padding(.top, SwiftlyTokens.Spacing.lg)
    }

    private func qualityRow(key: String, symbol: String, title: LocalizedStringKey, current: UInt32,
                            set: @escaping (UInt32) -> Void) -> some View {
        choiceRow(key: key, symbol: symbol, title: title, shown: Self.qualityName(current),
                  options: settings.qualityLevels.map { (Self.qualityName($0), Int($0)) }, selected: Int(current),
                  set: { set(UInt32($0)) })
    }

    /// A row that opens its entries under it, one tap picks, like the Player Mac's choice rows.
    @ViewBuilder
    func choiceRow(key: String, symbol: String, title: LocalizedStringKey, shown: String,
                           options: [(label: String, value: Int)], selected: Int, set: @escaping (Int) -> Void) -> some View {
        SwiftlyRow(.navigation, symbol: symbol, title: Text(title), value: shown,
                   action: { withAnimation(Motion.change) { opened = opened == key ? nil : key } })
        if opened == key {
            ForEach(options, id: \.value) { option in
                SwiftlyRow(.listEntry, title: Text(verbatim: option.label), selected: option.value == selected,
                           action: { set(option.value); withAnimation(Motion.change) { opened = nil } })
                    .transition(Theme.motionReduced ? .opacity : .opacity.combined(with: .offset(y: -6)))   // token-lint: allow options drop in from the row above
            }
        }
    }

    // MARK: Downloads

    @ViewBuilder private var downloads: some View {
        SettingGroup {
            SwiftlyRow(.toggle, symbol: "wifi", title: Text("Nur über WLAN"),
                       isOn: Binding(get: { settings.part.wifiOnlyDownloads }, set: settings.setWifiOnlyDownloads))
            SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: Text("Smart Downloads"),
                       value: smart.budgetChoices.first(where: \.selected)?.label ?? "", action: { nav.page = .smartDownloads })
        }
        Text(verbatim: smart.status).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
            .padding(.top, SwiftlyTokens.Spacing.sm).padding(.horizontal, SwiftlyTokens.Spacing.md)
        group("Speicher") {
            SwiftlyRow(.value, symbol: "internaldrive", title: Text("Auf diesem Mac"),
                       value: ByteCountFormatter.string(fromByteCount: Int64(clamping: smart.autoBytes + smart.manualBytes), countStyle: .file))
            SwiftlyRow(.destructive, symbol: "trash", title: Text("Alles Geladene entfernen"),
                       dimmed: !session.smartDownloads.canRemoveAll,
                       action: session.smartDownloads.canRemoveAll ? { askClear = true } : nil)
        }
    }

    // MARK: Aussehen

    @ViewBuilder private var aussehen: some View {
        SettingGroup {
            choiceRow(key: "cover", symbol: "square.on.square", title: "Cover im Player", shown: Self.coverName(coverStyle),
                      options: [(Self.coverName("frame"), 0), (Self.coverName("borderless"), 1)],
                      selected: coverStyle == "borderless" ? 1 : 0,
                      set: { coverStyle = $0 == 1 ? "borderless" : "frame" })
            SwiftlyRow(.toggle, symbol: "circle.lefthalf.filled", title: Text("Farbe aus dem Cover"),
                       isOn: Binding(get: { settings.part.coverTint }, set: settings.setCoverTint))
        }
    }

    // MARK: Hilfe

    @ViewBuilder private var hilfe: some View {
        group("Problem") {
            SwiftlyRow(.navigation, symbol: "ladybug", title: Text("Fehler melden"),
                       under: Text("Auf GitHub, mit deiner App-Version"), external: true, action: { openURL(Self.errorReport) })
            SwiftlyRow(.action, symbol: "doc.text", title: Text("Protokoll teilen"),
                       under: Text("Die letzte Stunde, ohne Zugangsdaten"), action: { MusicMacLogFile.save() })
            SwiftlyRow(.navigation, symbol: "bubble.left.and.bubble.right", title: Text("Discord beitreten"),
                       external: true, action: { openURL(Community.discord) })
        }
    }

    // MARK: Helpers

    func group<Content: View>(_ title: LocalizedStringKey, @ViewBuilder _ content: () -> Content) -> some View {
        SettingGroup(title: title, content: content)
    }

    private static func qualityName(_ kbps: UInt32) -> String {
        kbps == 0 ? String(localized: "Original") : String(localized: "\(kbps) kbit/s")
    }

    static func fadeName(_ seconds: Int) -> String {
        seconds == 0 ? String(localized: "Aus") : String(localized: "\(seconds) Sek.")
    }

    private static func coverName(_ value: String) -> String {
        value == "borderless" ? String(localized: "Randlos") : String(localized: "Rahmen")
    }

    private static var versionLine: String {
        let info = Bundle.main.infoDictionary
        return "Swiftly Music \(info?["CFBundleShortVersionString"] as? String ?? "?") (Build \(info?["CFBundleVersion"] as? String ?? "?"))"
    }

    private static var errorReport: URL {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return Community.errorReport(version: versionLine, platform: "macOS \(v.majorVersion).\(v.minorVersion).\(v.patchVersion)")
    }
}
