import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// App settings.
///
/// Same structure as the profile page: flat rows with hairlines, groups
/// separated only by whitespace and a small spaced-out title.
///
/// This covers what concerns the app. Everything about playback (quality,
/// language, behavior) lives on its own page; otherwise the same thing would
/// appear in two places.
struct SettingsView: View {
    let model: AppModel
    /// R5 splits the old Allgemein page: Downloads (the offline switches) and Server und Abgleich.
    /// There is no combined "Allgemein" page any more (nothing in the real app opened it; the Profil split lists these two).
    enum Page { case downloads, server }
    let page: Page

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @Environment(\.settingsWindow) private var settingsWindow
    /// The server's answer time for the "Verbindung" row, measured once when the page opens; `nil` until then.
    @State private var connectionMs: Int?

    var body: some View {
        ZStack(alignment: .top) {
            // The same background as every other page. It was briefly its own
            // (`gruppengrund`), because pure black under a card was the whole jump at once;
            // since the background is #101010 the jump is a fifth of that and needs no
            // exception.
            PageGround()
            VStack(spacing: 0) {
                // **The title sits next to the arrow, not below it.**
                //
                // It used to be its own line under a floating arrow: two lines for one piece
                // of information, and the arrow belonged to nothing. `SubpageHeader` puts
                // both in one line, the same one that the watchlist and downloaded series
                // already use.
                ScrollView { content.modifier(FirstGroupTrim()) }
                    .scrollIndicators(.hidden)
            }
            .fadingUnderSubpageHeader(title: page == .downloads ? String(localized: "Downloads")
                                                                                            : String(localized: "Server und Abgleich")) { back() }
        }
        .overlay(alignment: .topTrailing) {
            // **turning it off deletes nothing unasked.** Silently deleting forty
            // gigabytes someone downloaded over a week would be the worst variant. Kept
            // files reappear as soon as the switch is flipped again.
            SwiftlySheet(opened: Binding(get: { feed.asksAboutDownloads },
                                        set: { if !$0 { feed.dismissQuestion() } }),
                        title: disableTitle, actions: [
                TitleAction(symbol: "tray.and.arrow.down", text: "Behalten") {
                    feed.answerDisable(delete: false)
                },
                TitleAction(symbol: "trash", text: "Alles entfernen", cautionary: true) {
                    feed.answerDisable(delete: true)
                },
            ])
        }
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
    }

    /// The rows, their texts, dimming and the question come from the Rust core; the symbols and the
    /// layout stay here.
    private let feed = SettingsRowsFeed.shared

    private var disableTitle: String {
        let b = DownloadRules.allocation(model.downloads.entries)
        return String(localized: "\(b.count) Titel bleiben auf dem Gerät")
            + " · " + DownloadRules.size(b.bytes)
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            // One column on every width, like "Server und Abgleich": the old side-by-side split left half the page empty
            // as soon as a group had no rows (Mac, downloads off).
            SettingsExtra(place: .head)
            if page == .downloads {
                offline
            } else {
                serverCard
                syncCard
                advanced
            }
            SettingsExtra(place: .foot)

            // **Not typed.** This used to say "Swiftly 1.0", a number that became wrong
            // long ago and that nobody updates. The Mac already read it from the bundle;
            // this was the last copy. Use the component, not a third copy: degree, color
            // and scaling live in `Footer`.
            // In the Mac's settings the line stands once, under "Hilfe".
            if !settingsWindow {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Footer(Text(verbatim: Version.row))
                    SupporterMark()
                }
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.pageWide)
            }
        }
        .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
    }

    // MARK: Gruppen

    // **Appearance is no longer here**, but its own page in the profile next to
    // "Playback", together with the home page, without a submenu inside a submenu.

    /// **A group of its own, placed before integration.**
    ///
    /// Not under *Appearance*: downloads are not a matter of taste but a function
    /// that occupies space on the device. Not under *Integration*: that is for
    /// third-party services. And before *Server*, because it concerns this device,
    /// not that one.
    ///
    /// **** off by default, and then exactly one row appears here.
    /// No rows from the core (the feed is still loading, or the platform has none): no group, so
    /// the page never shows a lone "Offline" heading.
    @ViewBuilder private var offline: some View {
        if let rows = feed.section("Offline")?.rows, !rows.isEmpty {
            SettingGroup(title: "Offline") {
                ForEach(Array(rows.enumerated()), id: \.element.key) { index, row in
                    coreRow(row)
                }
            }
        }
    }

    /// A switch or info row of the core, in the look of the old rows. **The number is in the row,
    /// not behind it** (storage): anyone who wants to know how much is used should not have to tap.
    @ViewBuilder private func coreRow(_ row: SwiftlyCore.SettingsRow) -> some View {
        switch row.control {
        case .switch:
            SwiftlyRow(.toggle, symbol: SettingsRowsFeed.symbol(row.key), title: row.titleText,
                      under: row.underText, isOn: feed.binding(row.key))
                .disabled(!row.enabled)
        default:
            SwiftlyRow(.value, symbol: SettingsRowsFeed.symbol(row.key), title: row.titleText,
                     under: row.underText, value: feed.shown(row.key), dimmed: !row.enabled)
        }
    }

    /// One public info request; its time is the row's value. A failure leaves the row at "…" (the check below says why).
    private func measureConnection() async {
        guard let client = model.client else { return }
        let start = ContinuousClock.now
        guard (try? await client.checkReachability()) != nil else { return }
        let took = ContinuousClock.now - start
        connectionMs = Int(took.components.seconds * 1000 + took.components.attoseconds / 1_000_000_000_000_000)
    }

    private var server: some View {
        let trigger: (() -> Void)? = (feed.row("verbindungPruefen")?.enabled ?? true) ? { feed.checkServer(model) } : nil

        return SettingGroup(title: "Server und Dienste") {
            SwiftlyRow(.value, symbol: "externaldrive.connected.to.line.below",
                      title: Text(verbatim: model.serverName ?? "Server"),
                      value: model.serverVersion ?? "?")
            SwiftlyRow(.action, symbol: "wifi", title: feed.title("verbindungPruefen"),
                      under: feed.row("verbindungPruefen")?.under.map { Text(verbatim: $0) },
                      value: checkValue,
                      action: trigger)
            // **Custom headers, issue #4.** Only for servers behind a service like
            // Cloudflare Access; everyone else never enters.
            NavigationLink {
                OwnHeadersPage(model: model)
            } label: {
                linkRow("eigeneHeader")
            }
            .buttonStyle(Theme.PressRow())
            // Seerr signs in with the media server's user name and password; not every kind
            // has that (`ServerCapability.seerr`).
            if feed.row("seerr") != nil {
                PlacePushLink(value: SeerrRoute()) {
                    linkRow("seerr")
                }
                .buttonStyle(Theme.PressRow())
            }
            // The core's switch (only where Seerr exists): every "Vom Server löschen" entry asks it.
            if let row = feed.row("loeschenSperren") {
                coreRow(row)
            }
        }
    }

    @ViewBuilder private func linkRow(_ key: String) -> some View {
        if let row = feed.row(key) {
            SwiftlyRow(.navigation, symbol: SettingsRowsFeed.symbol(key), title: row.titleText, under: row.underText,
                     value: feed.shown(key))
        }
    }

    /// **Settings follow the account to every device** (`SettingsSyncRun`). On by default.
    @ViewBuilder private var sync: some View {
        // Only servers that keep display preferences (`ServerCapability.settingsSync`); the core
        // leaves the section out otherwise.
        if let rows = feed.section("Synchronisierung")?.rows {
            SettingGroup(title: "Synchronisierung") {
                ForEach(rows, id: \.key) { coreRow($0) }
            }
        }
    }

    // MARK: Server und Abgleich (R5)

    /// "Server": the connected server with its version; tapping the row checks it and the answer
    /// replaces the version line (Moment... then reachable or the error). Seerr follows with its state.
    private var serverCard: some View {
        SettingGroup(title: "Server") {
            if settingsWindow {
                // The check is a button of its own there; its answer stands before it.
                SwiftlyRow(.action, title: Text(verbatim: model.serverName ?? "Server"), value: checkLine, action: check)
                    .inWindow(.button(Text("Prüfen")))
            } else {
                PlaceButton { check() } label: {
                    SwiftlyRow(.action, symbol: "server.rack", title: Text(verbatim: model.serverName ?? "Server"),
                               under: Text(verbatim: checkLine), trailingSymbol: "arrow.clockwise")
                }
                .buttonStyle(Theme.PressRow())
                .accessibilityHint(feed.title("verbindungPruefen"))
            }
            // "Verbindung: 38 ms · Swiftly/Jellyfin", plainly, without a comparison.
            SwiftlyRow(.value, symbol: "speedometer", title: Text("Verbindung"),
                      value: connectionMs.map { "\($0) ms · \(model.session?.serverKindName ?? "")" } ?? "…")
                .task { await measureConnection() }
            if feed.row("seerr") != nil {
                PlacePushLink(value: SeerrRoute()) { linkRow("seerr") }
                    .buttonStyle(Theme.PressRow())
            }
        }
    }

    private func check() { if feed.row("verbindungPruefen")?.enabled ?? true { feed.checkServer(model) } }

    /// The core's check state: "Moment…", then its result text; before that the kind and version.
    private var checkValue: String? {
        feed.shown("verbindungPruefen")
    }

    private var checkLine: String {
        let row = feed.row("verbindungPruefen")
        if let value = feed.shown("verbindungPruefen") { return value }
        return row?.under ?? "\(model.session?.serverKindName ?? ServerKind.jellyfin.displayName) \(model.serverVersion ?? "?")"
    }

    @ViewBuilder private var syncCard: some View {
        if let rows = feed.section("Synchronisierung")?.rows {
            SettingGroup(title: "Abgleich") {
                // The design's switch row has no second line: the footer under the card says where it lives.
                ForEach(rows, id: \.key) { row in
                    SwiftlyRow(.toggle, symbol: SettingsRowsFeed.symbol(row.key), title: row.titleText, under: nil, isOn: feed.binding(row.key))
                        .disabled(!row.enabled)
                }
            }
            if let line = feed.syncFooter(model) {
                Footer(Text(verbatim: line))
                    .footerSides().padding(.top, SwiftlyTokens.Spacing.sm)
            }
        }
    }

    #if DEBUG
    /// Proof hook: `-SwiftlyLiveAdvanced` shows the fold open (the Mac, where a script cannot click).
    @State private var advancedOpen = ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveAdvanced")
    #else
    @State private var advancedOpen = false
    #endif

    /// "Erweitert": what hardly anyone needs, folded away (own headers, delete lock).
    private var advanced: some View {
        CardView {
            PlaceButton { withAnimation(Theme.reveal) { advancedOpen.toggle() } } label: {
                SwiftlyRow(.action, symbol: "slider.horizontal.3", title: Text("Erweitert"),
                           trailingSymbol: advancedOpen ? "chevron.up" : "chevron.down")
            }
            .buttonStyle(Theme.PressRow())
            .accessibilityAddTraits(.isButton)
            if advancedOpen {
                SwiftlySheetLine()
                NavigationLink { OwnHeadersPage(model: model) } label: { linkRow("eigeneHeader") }
                    .buttonStyle(Theme.PressRow())
                if let row = feed.row("loeschenSperren") {
                    SwiftlySheetLine()
                    coreRow(row)
                }
            }
        }
        .padding(.top, Theme.cardGap)
    }

    // MARK: Kleinkram

    @Environment(\.openURL) private var open
}
