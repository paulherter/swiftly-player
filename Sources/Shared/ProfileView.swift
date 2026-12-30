import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// Profile, Quick Connect, settings, sign out.
///
/// A page of its own instead of a dropdown menu. The menu was the only one of
/// its kind in the app and looked foreign; it also hung on a 34 pt target in the
/// corner although everything in it leads on anyway.
///
/// Layout combines three references: the centered image block of Netflix and
/// Disney+, flat rows with hairlines, and groups separated only by whitespace
/// as in Disney+ and Prime Video. Cards would be pure Netflix and look foreign
/// next to our flat surfaces.
struct ProfileView: View {

    let model: AppModel
    /// The gate opens the page scrolled to its end (help row and version).
    var scrollsToFoot = false
    /// The gate opens the switch sheet at once (a state cell, no touch).
    var opensSwitch = false
    /// Display only, for ``FirstOpenPrewarm``: the whole page is built, but nothing loads, applies, completes or asks.
    var prewarm = false

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @HotReload private var hotReload

    /// Sign out asks first: a stray tap would otherwise cost the login.
    @State private var signOutSheet = false
    /// "Wechseln" on the account card: the list of people in the family's sheet.
    @State private var accountPick = false
    /// **Server onboarding as a pushed page.**
    ///
    /// The destination lives here and not with the others in `MainView` because it
    /// carries an address and is triggered from two places on this page: once
    /// without (new server), once with (another account on a known server).
    @State private var serverTarget: ServerRoute?
    @State private var log: LogFile?
    /// The Seerr rows (Meine Anfragen, Meine Meldungen, Verwaltung): the core lists what the account may open.
    /// The server page row (Verwaltung), for an administrator of a Jellyfin server.
    @State private var management = ManagementEntryFlow()
    /// Someone tapped "Add server"; see there. Another account on a server we are
    /// not currently connected to, from the plus on its card.

    @Environment(\.openURL) private var open
    private let feed = SettingsRowsFeed.shared

    var body: some View {
        // iPad (element-18): two columns, the list (340) and the chosen page beside it, "Konto" first.
        Group {
            if wide { PadProfile(model: model, prewarm: prewarm, server: $serverTarget) { page } } else { page }
        }
        .environment(\.seasonSnowAllowed, false)
    }

    private var page: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()

            TabPage(Text("Profil"), model: model, bottom: 0,
                    pushed: PushedTitle(title: String(localized: "Profil"), back: { back() }, opensPlace: true)) {
            ScrollView {
                VStack(spacing: 0) {
                    newOrder
                }
                .padding(.bottom, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg))
                // Limited width: across the full iPad width the arrow would sit half a meter
                // from its label.
                //
                // **Leading-aligned, not centered.** Centered was right while the image block
                // stood in the middle; as a card it hangs on the left edge like everything else.
                // And the reference is the sidebar: what hangs from it starts at its edge,
                // otherwise the page sits next to its own navigation.
                .frame(maxWidth: wide ? Theme.readWidth : .infinity,
                       alignment: .leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .swiftlyNoScrollBars()
            .defaultScrollAnchor(scrollsToFoot ? .bottom : .top)
            // The frame's header brings 12 below its title row; together with these 6 the first card sits 18 under it.
            .contentMargins(.top, 6, for: .scrollContent)
            }

        }
        #if os(iOS)
        // **If the page opens in the middle of an account switch** (experiment
        // `experiment-glas`), it finishes immediately: new account active, profile
        // picture in place. See `AccountSwitchTransition.complete`.
        // Reads which saved accounts need a new sign-in; the section itself is nothing while it has no rows.
        .task { if !prewarm { UnreadableAccounts.shared.refresh() } }
        .task {
            guard !prewarm else { return }
            // After the first frame: the page opens first, then the accounts load.
            await Task.yield()
            await management.load(model)
            await management.follow(model)
        }
        .onChange(of: feed.facts(model), initial: true) { _, new in if !prewarm { feed.apply(new, model) } }
        #if DEBUG
        .task {
            guard !prewarm, let route = LiveRun.resignInRoute else { return }
            try? await Task.sleep(for: .seconds(1.5))
            serverTarget = route
        }
        #endif
        .onAppear {
            guard !prewarm else { return }
            if opensSwitch { accountPick = true }
            #if DEBUG
            // Proof hook: `-SwiftlyOpenSwitch` opens the "Konto wechseln" sheet after the page stood still for a moment.
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyOpenSwitch") {
                Task { try? await Task.sleep(for: .seconds(2)); accountPick = true }
            }
            // Proof hook: `-SwiftlyOpenAddServer` (with `-SwiftlyOpenProfile`) opens "Server hinzufügen" from this page.
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyOpenAddServer") {
                Task { try? await Task.sleep(for: .seconds(2)); serverTarget = ServerRoute() }
            }
            #endif
            AccountSwitchTransition.shared.complete()
            AccountSwitchTransition.note("profil offen: angemeldet \(model.session?.userName ?? "-")")
        }
        #endif
        .mountOnOpen(feed.asksAboutDownloads) {
            // Turning Downloads off deletes nothing unasked: Behalten or Alles entfernen (same sheet as on the Downloads page).
            SwiftlySheet(opened: Binding(get: { feed.asksAboutDownloads },
                                        set: { if !$0 { feed.dismissQuestion() } }),
                        title: disableTitle, actions: [
                TitleAction(symbol: "tray.and.arrow.down", text: "Behalten") { feed.answerDisable(delete: false) },
                TitleAction(symbol: "trash", text: "Alles entfernen", cautionary: true) { feed.answerDisable(delete: true) },
            ])
        }
        // "Wechseln" is the same list sheet on the iPad as on the phone: "Wer schaut?" full screen only at launch (FIX-8),
        // and the sheet is the calm one (FIX-11).
        .mountOnOpen(accountPick) {
            AccountSwitchSheet(model: model, opened: $accountPick)
        }
        .mountOnOpen(signOutSheet) {
            SwiftlySheet(opened: $signOutSheet,
                           title: String(localized: "Von \(model.session?.userName ?? "") abmelden?"),
                           actions: [
                TitleAction(symbol: "rectangle.portrait.and.arrow.right",
                              text: "Abmelden", cautionary: true) { model.signOut() },
            ], note: "Du kannst dich jederzeit wieder anmelden.")
        }
        // flush-ok: the system's own share sheet, not ours to make flush.
        // On the Mac the share list is a popover at the click, not a bare modal (Funde-2 row 17).
        // lint-components: allow the system's share sheet, not one of ours
        .sheet(item: Binding(get: { ProcessInfo.processInfo.isMacCatalystApp ? nil : log }, set: { log = $0 })) { file in
            ShareSheet(file: file.url)
                .presentationDetents([.medium, .large])   // flush-ok: the system's own share sheet, see above
        }
        .onChange(of: log?.url) { _, new in
            if let new, ProcessInfo.processInfo.isMacCatalystApp { MacShare.present(new); log = nil }
        }
        // **Pushed, like every other subpage.** The reasoning is at `ServerRoute`. On the iPad and the Mac this list stands in no
        // stack: there the column beside it opens the page (`PadProfile.showServer`).
        .modifier(ServerPush(model: model, target: $serverTarget, pushes: !wide))
    }

    // MARK: The page

    #if os(iOS)
    /// Element 10 (STRUKTUR §2): account card, look card, Funktionen, Einstellungen, one "Hilfe" row, version. The account
    /// actions live on "Konto", the help on "Hilfe"; group titles are the package's `SettingGroup`.
    @ViewBuilder private var newOrder: some View {
        UnreadableAccountsSection { serverTarget = UnreadableAccounts.route(for: $0) }
        AccountPane(model: model, compact: true, insert: {}, picking: $accountPick)
        ProfileDownloadsEntry(model: model)
        ProfileLookEntry()
        // Funktionen, Einstellungen, Verwaltung, Hilfe: the one list the iPad and the Mac share (`ProfileGroups`).
        ProfileGroups(model: model) { managementBlock }
        ProfileVersionLine()
    }

    #endif

    // MARK: Blocks of the page, in the order the body composes them

    @ViewBuilder private var managementBlock: some View {
    // **One entry for requests, reports and the server**: the core decides which one (or none).
    Group {
        if let entry = management.shown(model.session) {
            Color.clear.frame(height: Theme.cardGap)
            CardView { ManagementEntry(entry: entry) }
        }
    }
    .transition(.opacity)
    .animation(Theme.reveal, value: management.shown(model.session))
    }

    private var disableTitle: String {
        let b = DownloadRules.allocation(model.downloads.entries)
        return String(localized: "\(b.count) Titel bleiben auf dem Gerät")
            + " · " + DownloadRules.size(b.bytes)
    }

    /// A group is a card; see ``CardView``.
    ///
    /// `@escaping` because `CardView` keeps the closure instead of evaluating it
    /// immediately.
    private func group<ContentBody: View>(
        @ViewBuilder _ content: @escaping () -> ContentBody) -> some View {
        CardView(content: content)
    }
}

#if os(iOS)
// MARK: - Parts the profile's list and the Mac's settings share

/// **Downloads, one row of its own under the account card** (the „1“ on the profile picture led nowhere, the page
/// was only reachable with Live TV off). The value is what the badge counts while something loads, else what is stored. It opens
/// the same page as the tab (`DownloadsView`), pushed like every settings page.
struct ProfileDownloadsEntry: View {
    let model: AppModel
    @Environment(\.wide) private var wide

    var body: some View {
        // On the phone only with Live TV: then the narrow bar has no Downloads tab (`Region.visibleOnes`); without it the tab is
        // there. On the iPad and the Mac always: the sidebar's row is gone for an account that may not load, what it has loaded is not.
        if model.downloadsAn, model.liveTvOn || wide {
            let entries = model.downloads.entries
            let running = entries.filter { $0.state == .loads || $0.state == .waits }.count
            SettingGroup {
                ProfileLink(value: DownloadsListRoute()) {
                    SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: Text("Downloads"),
                               value: running > 0 ? String(localized: "\(running) laden gerade")
                                   : entries.isEmpty ? nil : DownloadRules.size(DownloadRules.allocation(entries).bytes))
                }
                .buttonStyle(Theme.PressRow())
            }
        }
    }
}

/// The compact look card: "Dein Look" with the look's name, or "Swiftly unterstützen" without support.
// On the iPad the list is a phone-wide column (`PadProfile`, 340): the card keeps the phone's inner margin there
// (`Theme.margin(wide: false)`), so "unterstützen" is not broken inside the word.
struct ProfileLookEntry: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.settingsWindow) private var settingsWindow

    private func open(_ supporter: Bool) { if supporter { GiftFlow.shared.openLooksOnHome() } else { SupportModel.shared.open() } }

    var body: some View {
        if !SupportModel.sells, !SupportModel.pairs, !SupportModel.shared.isSupporter {
            EmptyView()
        } else if settingsWindow, SupportModel.shared.isSupporter {
            SettingGroup {
                SwiftlyRow(.action, title: Text("Dein Look"), value: LookStore.shared.palette.look.name, action: { open(true) })
                    .inWindow(.button(Text("Ändern")))
                #if SWIFTLY_SHARE
                devicesRow
                #endif
            }
        } else {
            card
        }
    }

    private var card: some View {
        let supporter = SupportModel.shared.isSupporter
        let look = LookStore.shared.palette.look
        return CardView {
            PlaceButton { open(supporter) } label: {
                if supporter {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        // At accessibility text sizes the look stands above the words, so they get the card's full width
                        // instead of breaking inside a word.
                        let layout = typeSize.isAccessibilitySize
                            ? AnyLayout(VStackLayout(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm))
                            : AnyLayout(HStackLayout(spacing: SwiftlyTokens.Spacing.md))
                        // One line per word when it fits with the looks beside it; in a narrow column (iPad mini) the looks give way.
                        ViewThatFits(in: .horizontal) {
                            layout { SwiftlyLookCard(look: look, size: 44); lookWords(look.name, lines: 1) }
                            layout { lookWords(look.name, lines: 1) }
                            layout { lookWords(look.name, lines: 3) }
                        }
                        Spacer(minLength: 0)
                        Image(icon: "chevron.right", size: Theme.chevronSize)
                            .font(.app(size: Theme.chevronSize, weight: .semibold))
                            .foregroundStyle(Theme.font)
                            .accessibilityHidden(true)
                    }
                    .padding(.horizontal, Theme.margin(wide: false))
                    .padding(.vertical, Theme.rowPadV)
                    .frame(minHeight: Theme.rowHeight)
                    .contentShape(Rectangle())
                } else {
                    // The same row in every app: the centred fan, two lines, the way on.
                    SwiftlySupportRow(title: Text("Swiftly unterstützen"), text: Text("Looks als Dankeschön"), icons: SupportLooks.fan,
                                      chevron: Image(icon: "chevron.right", size: Theme.chevronSize))
                        .appParts()
                }
            }
            .buttonStyle(Theme.PressRow())
            #if SWIFTLY_SHARE
            devicesRow
            #endif
        }
        .padding(.top, Theme.cardGap)
    }

    #if SWIFTLY_SHARE
    /// The devices that have the support from here, under "Dein Look": both are what the support gives. Only for someone who
    /// bought a plan: tips connect nothing, family sharing neither.
    @ViewBuilder private var devicesRow: some View {
        if SupportModel.shared.connectsDevices {
            ProfileLink(value: ConnectedDevicesRoute()) {
                SwiftlyRow(.navigation, symbol: "laptopcomputer", title: Text(verbatim: ShareWords.devices))
            }
            .buttonStyle(Theme.PressRow())
            .swiftlyRowsBelow()
        }
    }
    #endif

    private func lookWords(_ name: String, lines: Int) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            // Grows with the system text size like the rows below; one line at the default size, as in the design.
            Text("Dein Look")
                .growing(12)
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(lines).minimumScaleFactor(0.85)
            Text(verbatim: name)
                .growing(17, .semibold)
                .foregroundStyle(Theme.font)
                .lineLimit(lines).minimumScaleFactor(0.85)
        }
    }
}

/// The app's version at the end of the profile's list.
struct ProfileVersionLine: View {
    var body: some View {
    // Same component as in settings and under the row list. **These stay fixed on
    // this page:** the account-strip tiles, the profile symbol and the Quick Connect
    // code, which sit in a grid of point measures that larger type would break.
    // Supporters see a heart and "Supporter" next to the version.
    HStack(spacing: SwiftlyTokens.Spacing.sm) {
        Footer(Text(verbatim: Version.row))
        SupporterMark()
    }
        .frame(maxWidth: .infinity, alignment: .leading)
        .footerSides()
        .padding(.top, SwiftlyTokens.Spacing.pageWide)
    }
}
#endif

/// Quick Connect: authorize a code shown on another device.
///
/// A page of its own with the same layout as the profile page: arrow top left,
/// content below. Before, it was a sheet in the middle of the screen that brought
/// its own shape.
struct QuickConnectView: View {
    @Environment(\.wide) private var wide
    let model: AppModel

    @Environment(\.dismiss) private var back
    @FocusState private var inField: Bool

    @State private var code = ""
    @State private var running = false
    @State private var message: String?
    @State private var succeeded = false

    var body: some View {
        // The frame: our back button, the title on top, no system bar, swipe from the edge, the button in the dock.
        Subpage(form: String(localized: "Quick Connect"), back: { back() }, leavesBySwipe: true) {
            VStack(alignment: .leading, spacing: 0) {
                Text("Auf dem anderen Gerät steht ein sechsstelliger Code. Gib ihn hier ein, dann meldet es sich mit deinem Konto an.")
                    .growing(15)
                    .lineSpacing(3)
                    .foregroundStyle(Theme.fontQuiet)
                    // lint-components: allow gap under the lead text; the general scale has no 10
                    .padding(.top, SwiftlyTokens.Spacing.railTitle)
                    .frame(maxWidth: .infinity, alignment: .leading)

                // **The placeholder was unreadable.** White at 22 percent gives 2.02:1 on the
                // field surface (calculated, not estimated); for text the limit is 4.5.
                // `schriftSehrLeise` gives 5.1:1 there and is still clearly quieter than the
                // typed code above.
                //
                // **28, not 34.** 34 existed in no scale. 28 is the largest there is, and a
                // six-digit code is the main thing on this page, so it may carry it. No
                // tracking, because the digits should line up tabularly.
                // lint-components: allow code entry field, not a search field
                TextField("", text: $code, prompt: Text("000000")
                    .foregroundColor(Theme.fontVeryQuiet))
                    .font(Theme.titleLarge.monospacedDigit())
                    .multilineTextAlignment(.center)
                    .textContentType(.oneTimeCode)
                    .keyboardType(.numberPad)
                    .foregroundStyle(Theme.font)
                    .focused($inField)
                    .padding(.vertical, SwiftlyTokens.Spacing.lg)
                    .frame(maxWidth: .infinity)
                    // A field is a surface you can touch and carries the same tone as any other:
                    // `area`. The one *filled* surface on this page stays the button below, which
                    // carries the accent, not this tone. `eckeFeld`, not `corner`: this is an input
                    // field, not a tile. 10 was a raw value for the same role that has 12.
                    .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
                    .padding(.top, SwiftlyTokens.Spacing.xl)

                if let message {
                    Text(message)
                        // 13 Medium: the same level as the text under a poster. 13 Regular existed in
                        // no scale.
                        .font(Theme.tile)
                        // Success carries the accent, failure `error`. `warning` used to stand for
                        // both failures, but it means "waiting", not "went wrong".
                        .foregroundStyle(succeeded ? Theme.accent : Theme.error)
                        .padding(.top, SwiftlyTokens.Spacing.md)
                }
            }
        } dock: {
            Button(running ? "Moment…" : "Freigeben") { share() }
                .buttonStyle(.primary())
                .disabled(running || code.count < 4)
        }
        .task {
            // Only after the transition: grabbing focus immediately makes the rising
            // keyboard push the page mid-animation, causing one jolt.
            try? await Task.sleep(for: .milliseconds(420))
            inField = true
        }
    }

    private func share() {
        running = true
        message = nil
        Task {
            defer { running = false }
            do {
                try await model.quickConnectShare(code: code)
                succeeded = true
                message = String(localized: "Freigegeben. Das andere Gerät ist gleich angemeldet.")
                Theme.jerk(.medium)
                #if os(iOS)
                AccessibilityNotification.Announcement(message ?? "").post()
                #endif
                try? await Task.sleep(for: .seconds(2))
                back()
            } catch {
                succeeded = false
                // **`lesbar` and not `localizedDescription`.** Since
                // `JellyfinError.errorDescription` itself goes through `readableError`, both
                // show the same, but `lesbar` also covers errors that do not come from the
                // package.
                // No password was typed here: a 401 is a sign-in that ended.
                if case .http(401, _)? = error as? JellyfinError {
                    message = String(localized: "Die Anmeldung gilt nicht mehr.")
                } else {
                    message = model.readable(error)
                }
            }
        }
    }
}

// MARK: - Account strip

/// **The account card: two axes, two gestures, two different meanings.**
///
/// **Tapping** an account in the row switches the user on the same server;
/// **swiping** the card switches the server. A second account is a housemate:
/// same library, different progress. A second server is a different place.
///
/// **The second axis is designed but not built.** An account bundle in the package
/// belongs to exactly one server; the card is already built to carry several so
/// nobody designs it a second time later. While there is one, there are no dots
/// and nothing to swipe, so nothing hints at something that does not exist.
///

/// **Edge to edge like every other card, no peek.** A neighboring card peeking
/// in would invite swiping and be a peek without a neighbor with one server. The
/// dots say what else exists.
private struct AccountPane: View {
    let model: AppModel
    /// An account on a server other than the connected one.
    var insertOn: (URL) -> Void = { _ in }
    /// Element 10: only the header line (name, server) and "Wechseln" when there is more than one person; the account
    /// actions are on "Konto".
    var compact = false
    let insert: () -> Void
    /// "Wechseln" was pressed: the page (not this card) shows the list in its sheet.
    @Binding var picking: Bool

    @Environment(\.wide) private var wide
    /// Which server is currently visible; for paging, not for switching.
    @State private var page = ""
    /// Measured height of each card; the page surface takes the largest.
    @State private var heights: [String: CGFloat] = [:]
    /// Where the profile pictures are, globally (experiment `experiment-glas`): the
    /// account switch lifts the selected one from there. In a plain class so scrolling
    /// and paging do not rebuild with every image.
    @State private var circles = CircleStore()
    private final class CircleStore {
        var frameRect: [String: CGRect] = [:]
    }

    /// A switch is running: everything except the selected image steps back.
    private var switches: Bool { AccountSwitchTransition.shared.transition != nil }

    /// **Switch, with motion**; see ``AccountSwitchTransition``.
    private func switchTo(toward account: Session) {
        Theme.jerk(.medium)
        let from = circles.frameRect[account.accountKey] ?? .zero
        let address = model.userImageURL(for: account)
        // If no image is in memory the card shows the letter, and exactly that flies
        // along, as one unit with its circle.
        let withoutImage = address.map { ImageCache.shared.image($0) == nil } ?? true
        AccountSwitchTransition.shared.start(
            account: account.accountKey,
            // Drawn as large as it gets at most while in flight.
            image: ProfileCharacter(name: account.userName, image: address,
                                size: max(from.width, 1) * 1.06, withoutImage: withoutImage),
            from: from, area: Theme.area, address: address) {
            model.switchAccount(toward: account.accountKey)
        }
    }

    /// The frame of a profile picture, without rebuilding the view.
    private func remember(_ key: String) -> some ViewModifier {
        FrameReporter { circles.frameRect[key] = $0 }
    }

    /// **One card per server**. Within a server the row of accounts,
    /// between servers the cards: tap an account and swipe the card to reach another
    /// server. With one server, the normal case, it is a card without dots; nothing
    /// hints at something that does not exist.
    var body: some View {
        Group { if compact { compactCard } else { content } }
        #if DEBUG
            .task {
                guard AccountSwitchRun.an, !AccountSwitchRun.wasTapped else { return }
                AccountSwitchRun.wasTapped = true
                try? await Task.sleep(for: .milliseconds(1500))
                guard let s = model.session,
                      let target = model.accounts(on: s.serverURL)
                          .first(where: { $0.accountKey != s.accountKey }) else { return }
                AccountSwitchTransition.note("selbsttest: tipp auf \(target.userName)")
                switchTo(toward: target)
                // A second tap mid-switch must go nowhere.
                try? await Task.sleep(for: .milliseconds(200))
                AccountSwitchTransition.note("selbsttest: zweiter tipp")
                switchTo(toward: target)
            }
        #endif
    }

    /// The card of element 10: tapping it opens "Konto"; "Wechseln" opens the list of people.
    private var compactCard: some View {
        CardView {
            HStack(spacing: 0) {
                ProfileLink(value: KontoRoute()) {
                    HStack(spacing: 0) {
                        headerLine(model.session, active: true, server: model.sessionServer)
                        // One account: the card leads to "Konto" like every other row, so it carries the same chevron.
                        // The Mac window shows the accounts on the right anyway: no "Wechseln", the card takes the whole width.
                        if ProcessInfo.processInfo.isMacCatalystApp { Spacer(minLength: 0) }
                        if model.accounts.count <= 1, !ProcessInfo.processInfo.isMacCatalystApp {
                            Spacer(minLength: 0)
                            Image(icon: "chevron.right", size: Theme.chevronSize)
                                .font(.app(size: Theme.chevronSize, weight: .semibold))
                                .foregroundStyle(Theme.font)
                                .padding(.trailing, Theme.margin(wide: wide))
                                .accessibilityHidden(true)
                        }
                    }
                }
                .buttonStyle(Theme.PressRow())
                if model.accounts.count > 1, !ProcessInfo.processInfo.isMacCatalystApp {
                    // The family's button (grey surface, its own press), not a row-sized hit area of our own.
                    // The word alone: with the arrows the server version beside it was cut to "Jelly…10.0".
                    SwiftlyButton("Wechseln", style: .secondary(stretches: false, size: .compact)) { picking = true }
                        // The button is as wide as its word; the name and server on the left give way, not the word.
                        .fixedSize()
                        .layoutPriority(1)
                        // On the iPad the card stands in a column narrower than a phone (`PadProfile`): the line on the left
                        // brings its own space, and the phone's margin is enough at the edge. With the wide one on both sides
                        // name and server stood letter under letter (F-412).
                        .padding(.leading, wide ? 0 : Theme.margin(wide: false))
                        .padding(.trailing, Theme.margin(wide: false))
                }
            }
        }
    }

    @ViewBuilder private var content: some View {
        let server = model.server
        if server.count <= 1 {
            card(model.sessionServer)
        } else {
            // lint-components: allow gap above the page dots; the general scale has no 10
            VStack(spacing: SwiftlyTokens.Spacing.railTitle) {
                TabView(selection: $page) {
                    ForEach(server, id: \.absoluteString) { url in
                        card(url)
                            // **The left screen edge belongs to "back".** The pager between the
                            // servers swallowed the edge swipe, so the profile could not be left
                            // by swiping. It now waits until the back gesture has failed.
                            .overlay(alignment: .topLeading) {
                                EdgeGesturePreRank().frame(width: 0, height: 0)
                            }
                            .fixedSize(horizontal: false, vertical: true)
                            // **The largest, not the most recently measured.** Otherwise the lower card
                            // won and the taller one was cut off top and bottom.
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { new in
                                if new > 0 { heights[url.absoluteString] = new }
                            }
                            .frame(maxHeight: .infinity, alignment: .top)
                            .tag(url.absoluteString)
                    }
                }
                .tabViewStyle(.page(indexDisplayMode: .never))
                .frame(height: heights.values.max() ?? 170)
                points(server)
            }
            .onAppear { page = model.sessionServer?.absoluteString ?? "" }
            .onChange(of: model.sessionServer) { _, new in
                if let new { withAnimation(Theme.sectionSwitch) { page = new.absoluteString } }
            }
        }
    }

    /// The dots below are the only thing that says swiping is possible here, and
    /// they appear only from the second server.
    private func points(_ server: [URL]) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            ForEach(server, id: \.absoluteString) { url in
                // A dot is a button too: with a mouse nobody can swipe (Funde-2 row 12).
                Button { withAnimation(Theme.sectionSwitch) { page = url.absoluteString } } label: {
                    Circle()
                        .fill(url.absoluteString == page ? Theme.font : Theme.fontVeryQuiet)
                        .frame(width: 6, height: 6)
                        .padding(SwiftlyTokens.Spacing.sm - 1)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity)
        .pagerDotsAccessibility(ids: server.map(\.absoluteString), page: $page)
    }

    private func isActive(_ server: URL?) -> Bool {
        server?.absoluteString.lowercased() == model.sessionServer?.absoluteString.lowercased()
    }

    @ViewBuilder
    private func card(_ server: URL?) -> some View {
        let all = server.map { model.accounts(on: $0) } ?? model.accounts
        let active = isActive(server)
        // On the active server the signed-in account comes first; on another, the first
        // account there. A tap switches to it.
        let front = active ? model.session : all.first
        let other = all.filter { $0.accountKey != front?.accountKey }
        CardView {
            headerLine(front, active: active, server: server)
            // `.padding(.leading, 0)` stood here and did nothing: `SeparatorLine` brings its
            // own inset, and a zero before it does not remove it.
            SeparatorLine()
            if other.isEmpty {
                addRow(active: active, server: server)
            } else {
                rail(other, active: active, server: server)
            }
        }
    }

    @ViewBuilder
    private func headerLine(_ account: Session?, active: Bool, server: URL?) -> some View {
        let key = account?.accountKey ?? ""
        let flying = AccountSwitchTransition.shared.transition?.account == key
        // lint-components: allow gap of the account row; the general scale has no 14
        let content = HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
            ProfileCharacter(name: account?.userName ?? "?",
                          image: account.flatMap { model.userImageURL(for: $0) },
                          size: 56,
                          highlighted: active && model.server.count > 1)
                // The supporter heart belongs to who is signed in on this device.
                .modifier(SupporterAvatarBadge(size: 56, shown: active))
                .modifier(FrameReporter { circles.frameRect[key] = $0 })
                // The signed-in image makes room for the new one; a lifting one is in flight
                // and no longer shown here.
                .opacity(switches ? 0 : 1)
                .scaleEffect(switches && !flying && !Theme.motionReduced ? 0.8 : 1)
                .animation(flying ? nil : AccountSwitchTransition.lift, value: switches)
            VStack(alignment: .leading, spacing: 0) {
                // **17, not 19.** There is no level between 15 and 20; 17 Semibold is the sheet
                // heading, and its tracking is -0.008 em, so -0.14 at 17 points.
                // Grows with the system text size like the two lines under it (it was fixed and ended up the smallest).
                Text(verbatim: account?.userName ?? String(localized: "Angemeldet"))
                    .growing(17, .semibold)
                    .tracking(Theme.lockCategory)
                    .foregroundStyle(Theme.font)
                    // Beside "Wechseln" in the iPad's narrow column a long name shrinks and ends in "…", never inside a word.
                    .lineLimit(compact && wide ? 1 : nil)
                    .minimumScaleFactor(compact && wide ? 0.8 : 1)
                // Name and version are only known from the server we are connected to; for the
                // others the address is shown. The server name is a detail: 12 in
                // `schriftSehrLeise`, as on the library page. 13 Regular does not exist.
                Text(verbatim: active ? (model.serverName ?? server?.host() ?? "")
                                     : (server?.host() ?? ""))
                    .growing(12)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    // "Swift….engine" was cut in the middle. The whole name or nothing is lost at the end: it
                    // takes the full width, shrinks a little, wraps (up to three lines), and only then ends in "…".
                    .lineLimit(3)
                    .minimumScaleFactor(0.8)
                    .truncationMode(.tail)
                    .fixedSize(horizontal: false, vertical: true)
                // **The line is always there, even without a version.** The version only comes
                // with the server's response, so late after a cold start or server switch. If
                // the line was only drawn then, the text block grew and name and address jumped
                // up (same bug as on Android).
                if active {
                    Text(verbatim: "\(account?.serverKindShownName ?? ServerKind.jellyfin.shownName) \(model.serverVersion ?? "")")
                        .growing(12)
                        .foregroundStyle(Theme.fontVeryQuiet)
                        // Two lines at the largest text sizes instead of a cut in the middle ("Jellyfi…0.10.0").
                        .lineLimit(2)
                        .minimumScaleFactor(0.8)
                        .fixedSize(horizontal: false, vertical: true)
                        .opacity(model.serverVersion == nil ? 0 : 1)
                        .accessibilityHidden(model.serverVersion == nil)
                } else {
                    Text("Antippen zum Wechseln")
                        .growing(12)
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .lineLimit(1)
                }
            }
            // Name and server of the old account step back too.
            .opacity(switches ? 0 : 1)
            Spacer(minLength: 0)
        }
        .padding(SwiftlyTokens.Spacing.lg)
        .contentShape(Rectangle())
        .animation(AccountSwitchTransition.lift, value: switches)
        if !active, let account {
            PlaceButton { switchTo(toward: account) } label: { content }
                .buttonStyle(Theme.PressRow())
        } else {
            content
        }
    }

    /// Alone on its server: the plus says what it does, as a row like the ones below.
    private func addRow(active: Bool, server: URL?) -> some View {
        PlaceButton {
            if active { insert() } else if let server { insertOn(server) }
        } label: {
            // lint-components: allow same gap as the settings rows; the general scale has no 14
            HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                Image(icon: "plus", size: Theme.rowSymbolSize)
                    .font(.app(size: Theme.rowSymbolSize))
                    .foregroundStyle(Theme.accent)
                    .frame(width: Theme.rowIconWidth)
                Text("Konto hinzufügen")
                    .font(.app(size: Theme.rowTitleSize, weight: .medium))
                    .foregroundStyle(Theme.font)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
            .padding(.vertical, Theme.rowPadV)
            .frame(minHeight: Theme.rowHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .accessibilityLabel(Text("Weiteres Konto hinzufügen"))
        .opacity(switches ? 0 : 1)
        .animation(AccountSwitchTransition.lift, value: switches)
    }

    private func rail(_ other: [Session], active: Bool, server: URL?) -> some View {
        ScrollView(.horizontal) {
            // lint-components: allow same gap as the settings rows; the general scale has no 14
            HStack(spacing: SwiftlyTokens.Spacing.rowPadV) {
                // The row keeps its height even when empty, otherwise the card of a server with
                // only one account is shorter than the others.
                Color.clear.frame(width: 0, height: 40)
                    // The row of accounts yields to the back swipe as well.
                    .overlay(alignment: .topLeading) {
                        EdgeGesturePreRank().frame(width: 0, height: 0)
                    }
                ForEach(other, id: \.accountKey) { account in
                    let flying = AccountSwitchTransition.shared.transition?.account == account.accountKey
                    PlaceButton { switchTo(toward: account) } label: {
                        ProfileCharacter(name: account.userName,
                                      image: model.userImageURL(for: account),
                                      size: 40)
                            .modifier(remember(account.accountKey))
                            // The selected one lifts off (now floating at root level), the others shrink
                            // away.
                            .opacity(switches ? 0 : 1)
                            .scaleEffect(switches && !flying && !Theme.motionReduced ? 0.8 : 1)
                            // The selected one is gone immediately, otherwise it would briefly appear
                            // twice.
                            .animation(flying ? nil : AccountSwitchTransition.lift, value: switches)
                    }
                    .buttonStyle(Theme.PressButton())
                    .accessibilityLabel(Text(verbatim: account.userName))
                }
                // **The plus is on every card** and adds an account on *this* server. On the
                // connected one the usual sign-in with "Who is watching?", on another the same as
                // when adding a server, only with the address already filled in.
                do {
                    PlaceButton {
                        if active { insert() } else if let server { insertOn(server) }
                    } label: {
                        // **A field on `area`, not a dashed circle**, as on the Mac (a
                        // button without a label is square). From the token, not a custom number: the
                        // same level as a list row title.
                        Image(icon: "plus", size: 15)
                            .font(Theme.listTitle)
                            .foregroundStyle(Theme.font)
                            // **The field stays 40, the target becomes 44**, Apple's minimum size for a
                            // hit area.
                            .frame(width: 40, height: 40)
                            .background(Theme.area,
                                        in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
                            .frame(width: 44, height: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(Theme.PressButton())
                    .accessibilityLabel(Text("Weiteres Konto hinzufügen"))
                    .opacity(switches ? 0 : 1)
                    .animation(AccountSwitchTransition.lift, value: switches)
                }
            }
            .padding(SwiftlyTokens.Spacing.lg)
        }
        .swiftlyNoScrollBars()
    }
}

// `FrameReporter` lives in `AccountTransition.swift` since the Mac port.

#if os(iOS)
/// The frame of the three pages under the profile: arrow, title, rows in groups.
private struct ProfileSubpage<Content: View>: View {
    let model: AppModel
    let title: String
    @ViewBuilder var content: () -> Content
    @Environment(\.dismiss) private var back

    var body: some View {
        // The page frame `Subpage` (arrow at the left, title in the middle, X at the right, like Wiedergabe, Aussehen and Server) with
        // the first group trimmed like theirs. Konto, Hilfe and Fehler melden sat on a `TabPage` with the arrow above a big title
        // and, on the iPad, their first group 14 pt lower.
        Subpage(title: title, back: { back() }) {
            ZStack(alignment: .top) {
                PageGround()
                ScrollView {
                    VStack(spacing: 0) {
                        SettingsExtra(place: .head)
                        content()
                        SettingsExtra(place: .foot)
                    }
                        .padding(.bottom, Theme.cardGap * 2)
                        .modifier(FirstGroupTrim())
                }
                .swiftlyNoScrollBars()
            }
        }
    }
}

/// "Konto": the people of this device, add an account or a server, Quick Connect, sign out.
struct KontoView: View {
    let model: AppModel
    @Environment(\.settingsWindow) private var settingsWindow
    @State private var serverTarget: ServerRoute?
    @State private var signOutSheet = false
    private let feed = SettingsRowsFeed.shared
    /// The one "ask who watches at start" value (UserDefaults, unset means on), same as the tvOS picker.
    @AppStorage(AskAtLaunchSetting.key) private var askAtLaunch = true

    var body: some View {
        ProfileSubpage(model: model, title: String(localized: "Konto")) {
            SettingGroup(title: "Konten") {
                AccountSwitchList(model: model)
                if model.accounts.count > 1 {
                    SwiftlyRow(.toggle, symbol: "person.2", title: Text("Beim Start fragen, wer schaut"),
                              isOn: $askAtLaunch)
                }
            }
            if settingsWindow { windowActions } else {
            SettingGroup(title: "Hinzufügen") {
                SwiftlyRow(.navigation, symbol: "plus", title: Text("Konto hinzufügen"), action: {
                    // The shared sign-in frame for every server kind, opened on the server already in use (`addAccount`).
                    serverTarget = ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)
                })
                SwiftlyRow(.navigation, symbol: "externaldrive.connected.to.line.below", title: Text("Server hinzufügen"),
                         action: { serverTarget = ServerRoute() })
                if model.can(.quickConnect) {
                    PlacePushLink(value: QuickConnectRoute()) {
                        SwiftlyRow(.navigation, symbol: "rectangle.and.text.magnifyingglass", title: Text("Quick Connect"))
                    }
                    .buttonStyle(Theme.PressRow())
                }
            }
            SettingGroup(title: "") {
                SwiftlyRow(.navigation, symbol: "rectangle.portrait.and.arrow.right", title: Text("Abmelden")) { signOutSheet = true }
            }
            }
        }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $signOutSheet,
                        title: String(localized: "Von \(model.session?.userName ?? "") abmelden?"),
                        actions: [TitleAction(symbol: "rectangle.portrait.and.arrow.right", text: "Abmelden",
                                              cautionary: true) { model.signOut() }],
                        note: "Du kannst dich jederzeit wieder anmelden.")
        }
        #if DEBUG
        // Proof hook: `-SwiftlyProofSignOutAsk` opens the sign-out question 3 s after the profile stands (no click on the screen).
        .task {
            guard ProcessInfo.processInfo.arguments.contains("-SwiftlyProofSignOutAsk") else { return }
            try? await Task.sleep(for: .seconds(3))
            signOutSheet = true
        }
        #endif
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        .navigationDestination(item: $serverTarget) { AddServerFlow(model: model, route: $0) }
    }

    /// The same four actions in the Mac's settings window: buttons, not rows with an arrow.
    private var windowActions: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingGroup(title: "Hinzufügen") {
                SwiftlyRowButtons {
                    AddButton(title: "Konto hinzufügen") {
                        serverTarget = ServerRoute(preset: model.session?.serverURL, kind: model.session?.kind)
                    }
                    AddButton(title: "Server hinzufügen") { serverTarget = ServerRoute() }
                    if model.can(.quickConnect) {
                        NavigationLink(value: QuickConnectRoute()) {
                            SwiftlyRowButtonLabel(Text("Quick Connect"), icon: Image(icon: "plus", size: SwiftlyWindowMetric.buttonGlyph), look: AppRow.look)
                        }
                        .buttonStyle(SwiftlyWindowButtonStyle())
                    }
                }
            }
            SwiftlyRowButton(Text("Abmelden"), look: AppRow.look) { signOutSheet = true }
                .padding(.horizontal, SwiftlyWindowMetric.page)
                .padding(.top, SwiftlyWindowMetric.groupTop)
        }
    }
}

/// "Hilfe": two groups, five rows. "Protokoll teilen" lives inside "Fehler melden".
struct HilfeView: View {
    let model: AppModel
    @Environment(\.openURL) private var open
    @State private var news = false
    private let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""

    var body: some View {
        ProfileSubpage(model: model, title: String(localized: "Hilfe")) {
            SettingGroup(title: "Problem") {
                PlacePushLink(value: FehlerRoute()) {
                    SwiftlyRow(.navigation, symbol: "ladybug", title: Text("Fehler melden"))
                }
                .buttonStyle(Theme.PressRow())
                SwiftlyRow(.navigation, symbol: "bubble.left.and.bubble.right", title: Text("Discord beitreten")) { open(Community.discord) }
                    .inWindow(.button(Text("Beitreten")))
            }
            SettingGroup(title: "Swiftly") {
                SwiftlyRow(.navigation, symbol: "sparkles", title: Text("Was ist neu"), value: version,
                         action: { if WhatsNewPage.bundled(for: version) != nil { news = true; GiftFlow.shared.noteBigAsk() } })
                    .inWindow(.button(Text("Anzeigen")))
                if !DirectMac.on {
                    SwiftlyRow(.navigation, symbol: "star", title: Text("Swiftly bewerten")) { open(Community.appStoreRating) }
                        .inWindow(.button(Text("Bewerten")))
                }
                PlacePushLink(value: LicensesRoute()) {
                    SwiftlyRow(.navigation, symbol: "text.book.closed", title: Text("Open-Source-Lizenzen"))
                }
                .buttonStyle(Theme.PressRow())
                if DirectMac.on { DirectUpdateRow() }
            }
        }
        .whatsNewOverPage(opened: $news, version: version)
    }
}

/// "Fehler melden": the report on GitHub, or only the log file.
struct ReportView: View {
    let model: AppModel
    @Environment(\.openURL) private var open
    @State private var log: LogFile?

    var body: some View {
        ProfileSubpage(model: model, title: String(localized: "Fehler melden")) {
            SettingGroup(title: "") {
                SwiftlyRow(.navigation, symbol: "ladybug", title: Text("Auf GitHub melden"), under: Text("Mit deiner App-Version")) {
                    open(Version.errorReport)
                }
                .inWindow(.button(Text("Melden")))
                SwiftlyRow(.navigation, symbol: "doc.text", title: Text("Protokoll teilen"),
                         under: Text("Die letzte Stunde, ohne Zugangsdaten")) { log = LogFile.write() }
                    .inWindow(.button(Text("Teilen")))
            }
        }
        // flush-ok: the system's own share sheet.
        // lint-components: allow the system's share sheet, not one of ours
        .sheet(item: $log) { ShareSheet(file: $0.url).presentationDetents([.medium, .large]) }
    }
}
#endif


// MARK: - iPad: the profile in two columns


/// **Which page the profile's right column shows for a row's route.** Every route a profile row opens needs its own case
/// here: a route without one is `nil`, and the column then shows "Konto" (the "Downloads" row did, on iPad and Mac).
/// `ProfileColumnTests` reads the rows from the source and asks for each of them.
enum ProfileColumnPage: Equatable {
    case account, start, tiles, playback, downloads, downloadSettings, server, help
    case hub(ManagementHubRoute)
    #if SWIFTLY_SHARE
    case devices
    #endif

    init?(_ route: Any) {
        switch route {
        case is KontoRoute: self = .account
        case is PresentationRoute: self = .start
        case is TilesRoute: self = .tiles
        case is PlaybackRoute: self = .playback
        case is DownloadsListRoute: self = .downloads
        case is DownloadSettingsRoute: self = .downloadSettings
        case is ServerSyncRoute: self = .server
        case is HilfeRoute: self = .help
        #if SWIFTLY_SHARE
        case is ConnectedDevicesRoute: self = .devices
        #endif
        case let hub as ManagementHubRoute: self = .hub(hub)
        default: return nil
        }
    }

    /// Its row is gone while downloads are off, so the column must leave it.
    var needsDownloads: Bool { self == .downloads || self == .downloadSettings }
}

/// The phone's push of the sign-in from the profile list; `pushes` is false where the list stands in no stack.
private struct ServerPush: ViewModifier {
    let model: AppModel
    @Binding var target: ServerRoute?
    let pushes: Bool

    func body(content: Content) -> some View {
        if pushes {
            content.navigationDestination(item: $target) { AddServerFlow(model: model, route: $0) }
        } else {
            content
        }
    }
}

/// **The iPad's profile (element-18):** the list at 340 pt, a hairline, and the chosen page at its right, "Konto" at first.
///
/// **The column's stack is the only one** (F-344): `PlaceStack` puts none around this page. SwiftUI ignores a stack inside a
/// stack and pushes everything onto the outer one, so a page opened in the column covered the whole window, the list gone.
/// Everything opens in the column therefore, also what the list itself opens (a sign-in, a scanned link).
struct PadProfile<List: View>: View {
    let model: AppModel
    /// Built ahead and never on screen (``FirstOpenPrewarm``): it takes no scanned link.
    let prewarm: Bool
    /// A sign-in the list asked for; taken over by the column at once.
    @Binding var server: ServerRoute?
    private let list: () -> List

    init(model: AppModel, prewarm: Bool = false, server: Binding<ServerRoute?>, @ViewBuilder list: @escaping () -> List) {
        self.model = model
        self.prewarm = prewarm
        _server = server
        self.list = list
    }

    @State private var shown: AnyHashable = Self.firstShown
    /// The pages the column starts with over the one of the chosen row: none, but for a scanned link or a sign-in.
    @State private var columnStart = Self.firstStart
    /// Builds the column anew, whatever was open there.
    @State private var columnVisit = 0
    @Environment(\.placeClose) private var placeClose

    /// "Konto"; the proof hook `-SwiftlyOpenSettings playback` starts on "Wiedergabe".
    private static var firstShown: AnyHashable {
        #if DEBUG
        switch UserDefaults.standard.string(forKey: "SwiftlyOpenSettings") {
        case "playback", "subtitles": return AnyHashable(PlaybackRoute())
        case "presentation": return AnyHashable(PresentationRoute())
        case "tiles": return AnyHashable(TilesRoute())
        case "downloads": return AnyHashable(DownloadSettingsRoute())
        case "profiledownloads": return AnyHashable(DownloadsListRoute())
        case "server": return AnyHashable(ServerSyncRoute())
        default: break
        }
        #endif
        return AnyHashable(KontoRoute())
    }

    /// The proof hook `-SwiftlyOpenSettings subtitles` opens "Untertitel-Aussehen" over "Wiedergabe".
    private static var firstStart: NavigationPath {
        #if DEBUG
        if UserDefaults.standard.string(forKey: "SwiftlyOpenSettings") == "subtitles" { return NavigationPath([SubtitleLookRoute()]) }
        #endif
        return NavigationPath()
    }

    private func show<R: Hashable>(_ route: R) {
        columnStart = NavigationPath()
        // The marked row again: back from a deeper page to the row's own, as the second tap on a tab.
        if shown == AnyHashable(route) { columnVisit += 1 }
        shown = AnyHashable(route)
    }

    /// The sign-in the list opened, over "Konto".
    private func showServer() {
        guard !prewarm, let route = server else { return }
        server = nil
        columnVisit += 1
        shown = AnyHashable(KontoRoute())
        columnStart = NavigationPath([route])
    }

    #if SWIFTLY_SHARE && os(iOS)
    /// "Gerät verbinden" with the scanned code over "Verbundene Geräte", both in the column.
    private func showScannedCode() {
        guard !prewarm, let route = ScannedCode.shared.inColumn else { return }
        ScannedCode.shared.inColumn = nil
        columnVisit += 1
        shown = AnyHashable(ConnectedDevicesRoute())
        columnStart = NavigationPath([route])
    }
    #endif

    var body: some View {
        // The profile is a place beside the sidebar, not a page with a way back (element-18 „Profil“): the sidebar is
        // the way out. The frame hides the system bar, whose back arrow the pushed page showed otherwise.
        Subpage(place: { columns })
    }

    private var columns: some View {
        GeometryReader { geo in columnsRow(listWidth: min(Theme.profileListWidth, max(340, geo.size.width * 0.45))) }
    }

    /// The list column takes 45 % of the width upright (never less than 340), so the page beside it keeps room
    /// for its values (Funde-2: „Automati…“, „10 / 1…“ at 744 pt wide).
    private func columnsRow(listWidth: CGFloat) -> some View {
        HStack(spacing: 0) {
            list()
                .environment(\.profileDrive) { show($0) }
                .environment(\.profileShown, shown)
                .environment(\.padColumnRoot, true)
                .environment(\.placeClose, nil)
                .frame(width: listWidth)
            Rectangle().fill(SwiftlyTokens.Colors.borderHairline.color).frame(width: SwiftlyPartsTheme.tabHairline).ignoresSafeArea()
            column
                .environment(\.placeClose, nil)
                .environment(\.closeOverColumn, placeClose != nil)
                .id(shown)
                .id(columnVisit)
                .frame(maxWidth: .infinity)
        }
        // The two Downloads pages have no row in the list while the feature is off. Switching it off beside the open page (or
        // opening the page by a hook while it is off) left the right column empty but for the version line (iPad
        // prüfer, 14.12.): the column falls back to "Konto", the page the profile opens on.
        .onChange(of: model.downloadsAn, initial: true) { _, on in
            if !on, ProfileColumnPage(shown.base)?.needsDownloads == true { shown = AnyHashable(KontoRoute()) }
        }
        #if SWIFTLY_SHARE
        // The same for the connected devices: the support ended, or the purchase turned out to be the family's.
        .onChange(of: SupportModel.shared.connectsDevices) { _, on in
            if !on, ProfileColumnPage(shown.base) == .devices { shown = AnyHashable(KontoRoute()) }
        }
        #endif
        #if SWIFTLY_SHARE && os(iOS)
        .onChange(of: ScannedCode.shared.inColumn, initial: true) { showScannedCode() }
        #endif
        .onChange(of: server, initial: true) { showServer() }
        // Risen from below over the whole screen: one X at the top right closes it, on the line of the column titles.
        .overlay(alignment: .topTrailing) {
            if let placeClose {
                placeClose.button
                    .padding(.trailing, Theme.margin(wide: true))
                    .padding(.top, Theme.placeHeaderTop(columns: true))
            }
        }
    }

    /// The page of the chosen row: the same views the phone pushes for these routes (`targetPlace`).
    ///
    /// A deeper page (Aussehen > Bibliotheken, Wiedergabe > Untertitel-Aussehen) opens in the column's stack, beside the list, with
    /// the normal back arrow; only the root page of the column is the "no way back" page (`padColumnRoot`).
    private var column: some View {
        ProfileColumnStack(start: columnStart) {
            columnRoot
                .environment(\.padColumnRoot, true)
                .targetPlace(model: model)
                .navigationDestination(for: ServerRoute.self) { AddServerFlow(model: model, route: $0) }
        }
    }

    @ViewBuilder private var columnRoot: some View {
        switch ProfileColumnPage(shown.base) ?? .account {
        case .start: PresentationView(model: model, page: .start)
        case .tiles: PresentationView(model: model, page: .tiles)
        case .playback: PlaybackSettingsView(model: model)
        case .downloads: DownloadsView(model: model, subpage: true)
        case .downloadSettings: SettingsView(model: model, page: .downloads)
        case .server: SettingsView(model: model, page: .server)
        #if SWIFTLY_SHARE
        case .devices: ConnectedDevicesView()
        #endif
        case .hub(let hub): ManagementHubView(model: model, route: hub)
        case .help:
            #if os(iOS)
            HilfeView(model: model)
            #else
            KontoView(model: model)
            #endif
        case .account: KontoView(model: model)
        }
    }
}

/// The column's navigation stack. `start` counts when the column is built; after that the stack goes its own way.
struct ProfileColumnStack<Root: View>: View {
    @State private var path: NavigationPath
    private let root: Root

    init(start: NavigationPath, @ViewBuilder root: () -> Root) {
        _path = State(initialValue: start)
        self.root = root()
    }

    var body: some View {
        // The lift after a long press is not a tap (`SwiftlyPressGate`), as in the tab stacks.
        NavigationStack(path: Binding(get: { path }, set: { new in
            #if os(iOS)
            if new.count > path.count && SwiftlyPressGate.swallowsTap { return }
            #endif
            path = new
        })) { root }
    }
}

private struct MountOnOpen<Sheet: View>: ViewModifier {
    let opened: Bool
    @ViewBuilder let sheet: () -> Sheet
    /// Stays once set, so the sheet's own exit animation still runs when it closes.
    @State private var mounted = false

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .topTrailing) { if mounted || opened { sheet() } }
            .onChange(of: opened) { _, now in if now { mounted = true } }
    }
}

private extension View {
    /// A sheet is built only from its first opening on: opening the profile does not build its three sheets.
    func mountOnOpen<Sheet: View>(_ opened: Bool, @ViewBuilder _ sheet: @escaping () -> Sheet) -> some View {
        modifier(MountOnOpen(opened: opened, sheet: sheet))
    }
}
