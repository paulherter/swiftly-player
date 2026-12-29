import Foundation
import OSLog
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif
import JellyfinKit
import enum SwiftlyCore.Trouble
import enum SwiftlyDesign.SwiftlyFaces
import func SwiftlyCore.refusalSentenceIn
import enum SwiftlyCore.PendingProgress
import enum SwiftlyCore.HomeRowOrder
import func SwiftlyCore.applyStoredSettings
import func SwiftlyCore.automaticSubtitlesDefault
import func SwiftlyCore.maxBitrate
import func SwiftlyCore.serverAuthorization
import func SwiftlyCore.settingsSyncSlotKeys
import func SwiftlyCore.settingsSyncInheritGroups
import func SwiftlyCore.settingsSyncInheritPlan
import struct SwiftlyCore.SlotAccount
import struct SwiftlyCore.HomeLibraryChoice
import class SwiftlyCore.PlayReporter
import class SwiftlyCore.UserDefaultsSettingsStore
import class SwiftlyCore.ProtectedSettings
import struct SwiftlyCore.SettingValues
import struct SwiftlyCore.LeavingAccount
import struct SwiftlyCore.SignOutTraces
import struct SwiftlyCore.StartPictures
import struct SwiftlyCore.AccountRef
import struct SwiftlyCore.SignInFrom
import struct SwiftlyCore.SignInRowInfo
import struct SwiftlyCore.EpisodeOrderEntry
import func SwiftlyCore.nextEpisodeAfter
import func SwiftlyCore.settingsSyncProfileSlots
import struct SwiftlyCore.PlayReportPlan
import struct SwiftlyCore.ServerFacts
import enum SwiftlyCore.PlayReportOutcome
import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

@MainActor
@Observable
final class AppModel {

    /// An offline page's "Server wechseln" was pressed: the app's root asks "Von … abmelden?" (one sheet for every tab, `MainView`).
    var switchServerAsked = false

    /// **One per process, not one per `RootView.init`.**
    ///
    /// `@State private var model = AppModel()` evaluates the expression every time
    /// `RootView` is created; SwiftUI keeps only the first and discards the rest.
    /// Each discarded one had already done everything: read the keychain, restored
    /// the session, sent requests to the server, created a second background session
    /// with the same identifier. And because `init` runs in the app's `body`,
    /// SwiftUI tracked its reads: if a download was still running in the system at
    /// launch, the takeover then changed `entries`, the app rebuilt its `body`,
    /// created a new `RootView` and with it a new model. Measured in the iOS
    /// simulator: about 70 models per second, endlessly while the app was open.
    static let only = AppModel()

    enum Phase: Equatable {
        case disconnected
        case connecting
        case needsLogin(serverName: String, version: String)
        case ready
    }

    var phase: Phase = .disconnected
    /// Counts the sign-outs that left nobody signed in: every sign-in after one gets a main page of its own.
    private(set) var entry = 0
    /// Whether the stored accounts could be read. While they could not, nobody is signed out: the app waits and reads again
    /// (`AccountsUnreadableGate`) instead of showing the first-start page.
    enum AccountsRead { case read, waiting, failed }
    private(set) var accountsRead: AccountsRead = .read
    @ObservationIgnored private var accountsReading: Task<Void, Never>?
    var errorMessage: String?
    /// The core's `InsecureServer` question while it waits for the answer.
    var insecureAsk: InsecureAsk?
    @ObservationIgnored private var insecureRetry: (raw: String, headers: [OwnHeader])?
    /// The same question while a server is being ADDED (`serverCheck`); its own value, so the page that
    /// is on top shows it.
    var onboardingInsecureAsk: InsecureAsk?
    @ObservationIgnored private var onboardingInsecureWaiter: CheckedContinuation<Bool, Never>?
    /// Image addresses of the public users, from the core's last list (`publicUser()`).
    @ObservationIgnored var userImages: [String: URL] = [:]
    var views: [Item] = []
    /// Where the account's library list stands: the libraries page shows a spinner, the list or an error from it.
    var viewsLoad: ViewsLoad = .loading
    enum ViewsLoad: Equatable { case loading, ready, failed }
    /// For the header in the profile menu. The real name is kept per server address (`ServerNameCache`, written in
    /// `connectionCheck`), so the next cold start names the server in its first frame instead of showing the domain first.
    var serverName: String?

    // MARK: Settings

    /// Never allow transcoding. The reason for this app, hence the default is on.
    /// **Per server.** One server may transcode, another not; the choice belongs to
    /// the server, not the device (`serverKey`).
    var alwaysDirectPlay: Bool { didSet { remember(alwaysDirectPlay, "immerDirectPlay" + serverKey) } }
    /// Upper limit in Mbit/s, 0 means unlimited. Applies only when Direct Play is
    /// not forced.
    var bitratesLimit: Int { didSet { remember(bitratesLimit, "bitratenGrenze" + serverKey) } }
    var landscapeFixed: Bool { didSet { remember(landscapeFixed, "querformatFest") } }
    var progressOnTiles: Bool { didSet { remember(progressOnTiles, "fortschritt") } }
    /// Collections as landscape tiles (synced switch "sammlungenQuer"; the core carries the same switch for its cards).
    var collectionsLandscape: Bool { didSet { remember(collectionsLandscape, "sammlungenQuer") } }
    /// **The watchlist can be switched off**: its page, its filter and the button on
    /// detail pages disappear everywhere. The favourites stay on the server, so switching
    /// it back on brings everything back.
    var watchlistShown: Bool { didSet { remember(watchlistShown, "merklisteAn") } }
    /// The tab shows: the server offers Live TV and the switch `liveAktiv` is on (the core's tab rule, `AppTabsVm`).
    var liveTvOn = false
    /// The server offers Live TV (the settings page dims its switch without it).
    var liveTvOffered = false
    /// **The letter strip beside A–Z grids** (``AlphabetIndex``), on by default.
    var alphabetShown: Bool { didSet { remember(alphabetShown, "alphabetAn") } }
    /// **Swiftly Connect**: this device shows what plays on the others, and they show it. Off, it plays for itself; what is
    /// saved (Continue Watching) goes on, and so does a running film. Written by `SettingsRowsFeed`.
    var swiftlyConnect = UserDefaults.standard.object(forKey: "swiftlyConnect") as? Bool ?? true {
        didSet {
            guard swiftlyConnect != oldValue else { return }
            AppCore.shared.raw.setSwiftlyConnect(on: swiftlyConnect)
            if !swiftlyConnect { PlayOutputs.shared.clear() }
            Task { await reportConnect() }
        }
    }

    /// Tells the server at once whether the others may see this device.
    private func reportConnect() async {
        do { try await remoteServer?.reportCapabilities(connected: swiftlyConnect) } catch {
            AppLog.writeOut("[Swiftly Connect] nicht gemeldet: \(error)")
        }
    }

    /// **"Gesehen von" on movie and series pages** (Jelly Twiggy plugin). On by default, but
    /// the setting only shows once ``watchersServers`` knows the plugin; off, nothing is asked.
    var watchersShown: Bool { didSet { remember(watchersShown, "gesehenVonAn") } }
    /// Servers (by ``serverKey``) that answered a watchers request with a list at least once.
    var watchersServers: Set<String> { didSet { remember(Array(watchersServers).sorted(), "gesehenVonServer") } }

    /// Empty means: take whatever the server specifies.
    var audioLanguage: String { didSet { remember(audioLanguage, "tonSprache") } }
    /// **Choosing a language switches "automatic" on.** On its own the language did nothing while the switch stayed off (the default), so a chosen language never showed at the start.
    var subtitleLanguage: String {
        didSet {
            remember(subtitleLanguage, "utSprache")
            if !subtitleLanguage.isEmpty, !subtitleAutomatic { subtitleAutomatic = true }
        }
    }
    /// Only enable subtitles if the audio is not in the preferred language.
    var subtitleAutomatic: Bool { didSet { remember(subtitleAutomatic, "utAuto") } }
    /// **How text subtitles look** (size, colour, outline, shadow, background,
    /// position, keep the file's own style). One value, stored as JSON and synced
    /// with the profile settings. Applies from the next video: VLC reads the
    /// options when its library is created (``VLCPlayerView``).
    /// The default look is stored as "not set" (what the core's reset leaves), so adopting a reset never writes it back.
    var subtitleLook: SubtitleLook {
        didSet {
            guard !readingProfile else { return }
            if subtitleLook.isStandard { UserDefaults.standard.removeObject(forKey: "utAussehen") }
            else { remember(subtitleLook.encoded(), "utAussehen") }
        }
    }
    /// Whether playback continues on its own at the end. Rule in `Weiterschalten`:
    /// own choice before account setting before "on".
    var nextAutomatic: Bool {
        get { Advance.applies(ownSelection: nextAutomaticSelected, account: nextAutomaticAccount) }
        set { nextAutomaticSelected = newValue }
    }
    /// Set only if someone flipped the switch in Swiftly.
    private var nextAutomaticSelected: Bool? {
        didSet { if let nextAutomaticSelected { remember(nextAutomaticSelected, "naechsteAuto") } }
    }
    /// The account's `EnableNextEpisodeAutoPlay`. Not persisted: it arrives fresh
    /// on every launch, and another account has another.
    private(set) var nextAutomaticAccount: Bool?
    /// Becomes `true` once the rating question is due after a title is finished.
    /// The root view asks and resets it.
    var ratingDue = false
    /// Same for the one-time hint about the community Discord (`Community`).
    var discordHintDue = false
    /// Whether a player is open right now. **Both prompts wait for it**: the
    /// switch to the next episode counts a title while the player keeps running, and
    /// a question over the picture would be the worst thing.
    var playerOpen = false
    /// The core's chain of automatic episodes (`PlayerVm.autoplayRun`), handed from the model of one episode to the next
    /// while `autoplayCarry` is set (a switch is under way).
    var autoplayRun: UInt8 = 0
    var autoplayCarry = false

    /// "Recently added" split into movies and series.
    ///
    /// **Default off so nothing changes for anyone.** One row with everything is the
    /// state since the first version; whoever wants them split switches. Explicitly
    /// `false` on first launch: `UserDefaults` returns `false` for an unknown key
    /// anyway, but this states the intent instead of relying on chance.
    var newAccessDisconnected: Bool { didSet { remember(newAccessDisconnected, "neuGetrennt") } }

    // MARK: Home page as desired

    /// Order of the fixed rows. Hiding one keeps its place.
    ///
    /// **Duplicates are caught here, not in the three views.** Reordering happens in
    /// three places (`PresentationView` on iOS, the same file under `macOS`,
    /// `ProfileView` on tvOS) and each writes back the whole list. A check per view
    /// would be the same line three times, and the fourth view would lack it again.
    /// The rule lives in the package (`StartRailsEpisode.clean`), the place that
    /// enforces it is here.
    ///
    /// The second assignment runs `didSet` once more; by then the list is clean and
    /// it is stored. There cannot be more than this one pass, since `clean` applied
    /// to itself is identical.
    var startRails: [StartRail] {
        didSet {
            let clean = StartRailsEpisode.clean(startRails)
            guard clean == startRails else {
                let before = startRails.map(\.rawValue).joined(separator: ",")
                let afterwards = clean.map(\.rawValue).joined(separator: ",")
                Self.log.error("Startreihen doppelt — \(before, privacy: .public) wird zu \(afterwards, privacy: .public)")
                startRails = clean
                return
            }
            remember(startRails.map(\.rawValue), "startReihen")
        }
    }
    var startOut: Set<StartRail> { didSet { remember(startOut.map(\.rawValue), "startAus") } }
    /// **Genres either as chips or as rows**, never both: on means one row of
    /// chips under the header, off means the chosen genres appear as rows of their
    /// own. Off by default and without genres, so the home page stays as it was
    /// until someone wants something.
    var genreChips: Bool { didSet { remember(genreChips, "genreChips") } }
    /// What the home actually shows: on a TV the genres are always their own rows, whatever the stored (or synced) choice says.
    /// The core makes the same call for its home steps (`setDeviceIsTv`); this is the Swift-side load that has to agree with it.
    var genreChipsShown: Bool {
        #if os(tvOS)
        false
        #else
        genreChips
        #endif
    }
    /// Whether the Rust core is the source of Home, Library, Search and the title wording for the signed-in
    /// server. No switch: it is a fact of the session and the platform.
    // Plex is a core account like the others (the address in use and the server token; the address failover
    // stays with `PlexClient` until the core owns it). Detail and Series on tvOS and the player are still
    // marked `CORE-GAP` where they read `Item` data.
    var coreServes: Bool {
        #if canImport(SwiftlyCore) && (os(iOS) || os(macOS) || os(tvOS))
        coreAccount != nil
        #else
        false
        #endif
    }
    /// What the Library and Search tiles show when the core feeds them, by title id (`RustTileLook`).
    @ObservationIgnored var rustLooks: [String: RustTileLook] = [:]
    #if canImport(SwiftlyCore)
    /// The only door to the Rust core (`AppCore`): models of the screens are asked here.
    @ObservationIgnored let core = AppCore.shared
    /// The core's account for the current session (`nil` without a session or for Plex).
    var coreAccount: CoreAccount? { core.account(session) }
    /// Asks an account's server for its facts, `nil` without an answer (the tests answer in its place).
    @ObservationIgnored var askServerFacts: @MainActor (CoreAccount) async -> SwiftlyCore.ServerFacts? = { account in
        try? await AppCore.shared.raw.probeServer(account: account)
    }
    @ObservationIgnored let rustScreens = RustScreens()
    #endif
    var startGenres: [String] { didSet { remember(startGenres, "startGenres") } }
    /// The libraries that are switched off (`bibliothekenAus`, per server; the core writes it, settings sync fills it).
    var librariesOff: [String] = []

    func refreshLibrariesOff() {
        let list = UserDefaults.standard.stringArray(forKey: "bibliothekenAus" + serverKey) ?? []
        if list != librariesOff { librariesOff = list }
    }

    /// A server sends a mixed library without a collection type at all (F-277). The core knows it as `mixed`; an empty kind
    /// is a type it does not know, and the library had no switch.
    nonisolated static func libraryKind(_ view: Item) -> String {
        guard let type = view.collectionType, !type.isEmpty else { return "mixed" }
        return type.lowercased()
    }

    private static func eligible(_ view: Item) -> Bool {
        ["movies", "tvshows", "mixed"].contains(libraryKind(view))
    }

    /// The off list that counts. The rule (an off list that covers every library reads as "all on") lives in the
    /// core (`LibraryScope::effective_off`); this only hands over the account's libraries.
    var effectiveLibrariesOff: [String] {
        guard !librariesOff.isEmpty else { return [] }
        return CoreLibraryScope.effectiveOff(views: views, off: librariesOff)
    }

    func libraryIsOn(_ id: String) -> Bool { !effectiveLibrariesOff.contains(id) }

    /// A tab whose libraries are all off is not shown; a mixed library counts for both.
    var hiddenRegions: Set<Region> {
        var hidden: Set<Region> = []
        let on = views.filter { Self.eligible($0) && libraryIsOn($0.id) }
        guard !views.isEmpty, !on.isEmpty else { return hidden }
        func has(_ art: String, in list: [Item]) -> Bool { list.contains { [art, "mixed"].contains(Self.libraryKind($0)) } }
        let known = has("movies", in: views), knownShows = has("tvshows", in: views)
        if known, !has("movies", in: on) { hidden.insert(.movies) }
        if knownShows, !has("tvshows", in: on) { hidden.insert(.seriesList) }
        return hidden
    }
    /// **Libraries and collections as home page rows of their own**, in the chosen
    /// order. The choice belongs to the server (`serverKey`), since the IDs
    /// are its own, and it stays even if a library disappears there or is not
    /// accessible to the profile: the row is just missing
    /// (`HomeLoader.libraryRails`). The computation lives in the package
    /// (`StartLibraries`).
    var startLibraries: [StartLibrary] {
        didSet {
            let clean = StartLibraries.clean(startLibraries)
            guard clean == startLibraries else { startLibraries = clean; return }
            remember(StartLibraries.data(startLibraries) ?? Data(), "startBibliotheken" + serverKey)
        }
    }
    /// **One order for the fixed rows, libraries and collections together** (`startReihenfolge`, per server,
    /// this device only, not synced). Empty: the old order. The core heals it (`HomeRowOrder`).
    var startOrder: [String] { didSet { remember(startOrder, "startReihenfolge" + serverKey) } }
    /// The effective combined order of the Home rows.
    var rowOrder: [String] {
        HomeRowOrder.effective(
            stored: startOrder, fallbackFixed: startRails.map(\.rawValue), disconnected: newAccessDisconnected,
            libraries: startLibraries.map { HomeLibraryChoice(id: $0.id, name: $0.name, collection: $0.collection) },
            seerr: seerr.connected, live: liveTvOn)
    }
    /// Whether a settings page has a name for this row: the store keeps only the ids of the chosen libraries, so one that
    /// Home has not resolved (or that is gone from the server) is not listed. The choice and its place stay stored.
    func rowNamed(_ id: String) -> Bool {
        guard let library = HomeRowOrder.library(of: id) else { return true }
        return startLibraries.contains { $0.id == library && !$0.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    }
    /// A drag in the combined list: stores the order and keeps the fixed rows' own list (`startReihen`) in step.
    /// The places are those of the rows in `shown`; a row that is not listed right now keeps its place.
    func moveRows(from source: IndexSet, to destination: Int, among shown: [String]) {
        let all = rowOrder
        let from = IndexSet(source.compactMap { shown.indices.contains($0) ? all.firstIndex(of: shown[$0]) : nil })
        let to = shown.indices.contains(destination) ? all.firstIndex(of: shown[destination])
            : shown.last.flatMap { all.firstIndex(of: $0) }.map { $0 + 1 }
        guard let to, !from.isEmpty else { return }
        storeOrder(HomeRowOrder.moved(all, from: from, to: to))
    }
    /// A drop of one row onto another in the combined list.
    func dropRow(_ row: String, onto target: String) {
        storeOrder(HomeRowOrder.moved(rowOrder, row: row, onto: target))
    }
    /// Move Up / Move Down among the rows that are shown.
    func shiftRow(_ row: String, by delta: Int, among shown: [String]) {
        storeOrder(HomeRowOrder.moved(rowOrder, row: row, by: delta, among: shown))
    }
    func storeOrder(_ moved: [String]) {
        startOrder = moved
        let fixed = moved.compactMap(StartRail.init(rawValue:))
        startRails = fixed + startRails.filter { !fixed.contains($0) }
    }
    /// How much buffer the player holds. See ``BufferLevel`` in the package.
    var bufferLevel: BufferLevel { didSet { remember(bufferLevel.rawValue, "pufferstufe") } }
    /// **Shows on Discord what is playing, and is off until enabled.**
    ///
    /// It is the only setting of this app that sends something **outside**: enabling
    /// it tells everyone in your Discord servers which movie you are watching. An
    /// "on" default would not be a convenience but a publication nobody asked for,
    /// the same consideration as with the off-by-default rule and Seerr, only with more weight.
    var discordShow: Bool { didSet {
        remember(discordShow, "discordAnzeigen")
        // Whoever turns it off wants to be gone immediately, not at the next
        // change.
        if !discordShow { DiscordIndicator.shared.tidyAway() }
    } }
    var backSeconds: Int { didSet { remember(backSeconds, "zurueckSek") } }
    var forwardSeconds: Int { didSet { remember(forwardSeconds, "vorSek") } }

    /// **off until enabled.**
    ///
    /// Without this switch there is neither the bottom tab nor the field on the
    /// detail page nor the rings in the episode list. As with Seerr: whoever does
    /// not want it sees nothing of it besides the one settings row.
    var downloadsAn: Bool {
        didSet {
            remember(downloadsAn, "downloadsAn")
            // A disabled download does not continue. What is on disk stays; the pause rule asks
            // when turning off what should happen to it, and this line only pauses.
            if downloadsAn {
                downloads.networkObserve()
            } else {
                downloads.allHalt()
                // The path observer costs nothing noteworthy, but also does not run for
                // nothing while the feature is off.
                downloads.networkNotMoreObserve()
            }
        }
    }
    /// The account's `Policy.EnableContentDownloading`, as ``DownloadPermission``. Not
    /// persisted: arrives fresh on every launch, and another account has another
    /// right.
    private(set) var downloadPermission: DownloadPermission = .unknown
    /// May the server transcode video for this account? Otherwise the player
    /// offers no bitrate limit, since it would have no effect.
    private(set) var convertAllowed = true
    /// **Whether a smaller quality is selectable when downloading** (converting
    /// picture and audio), decided in the package (`DownloadQuality.waehlbar`).
    /// Allowed without an answer, as with the player.
    private(set) var downloadQualitySelectable = true

    /// **Whether a download button appears at all**: the switch above *and* the
    /// account's right, decided in the package.
    ///
    /// Not `downloadsAn` at the button sites: the bottom tab and the settings row
    /// still depend on the switch alone, otherwise someone who loses the right today
    /// could no longer reach the files downloaded yesterday, not even to delete
    /// them.
    var downloadButtonShow: Bool {
        DownloadPermission.offer(rights: downloadPermission, functionOn: downloadsAn)
    }

    /// **H5.** On at first activation; with original files everything else is
    /// unfriendly.
    var onlyOverWLAN: Bool {
        didSet {
            remember(onlyOverWLAN, "nurUeberWLAN")
            downloads.onlyOverWLAN = onlyOverWLAN
        if downloadsAn { downloads.networkObserve() }
        }
    }


    /// Suffix for settings that apply per server (`Session.serverSuffix`: the address for
    /// Jellyfin, the machine for Plex). Empty without a session, in which case the old
    /// device-wide value applies.
    private var serverKey: String {
        session?.serverSuffix ?? ""
    }

    /// Direct Play and bitrate limit of the current server. If it has none of its
    /// own yet, the previous device-wide choice applies.
    /// The chosen home libraries and the libraries switched off belong to the signed-in profile, not to the server: the
    /// core says which values move (parked per profile, `settingsSyncProfileSlots`). Not a change of the user's.
    func scopeProfileSlots() {
        guard let session else { return }
        let store = SettingValues()
        var moved = false
        inheritProfileSlots(session, store)
        // Two groups: the device-wide profile settings (empty suffix) and the server's own.
        for suffix in (serverKey.isEmpty ? [""] : ["", serverKey]) {
            let keys = settingsSyncSlotKeys(suffix: suffix, account: session.accountKey)
            let plan = settingsSyncProfileSlots(suffix: suffix, storedOwner: store.string(forKey: keys.owner),
                                                account: session.accountKey, kept: store.object(forKey: keys.kept) != nil,
                                                begun: store.object(forKey: keys.begun) != nil)
            // Nothing changes hands while a value that has to cannot be read; the next call tries again.
            guard !store.cannotRead(plan.moves.map(\.from)) else { continue }
            for copy in plan.copies {
                if let value = store.object(forKey: copy.from) { store.set(value, forKey: copy.to) }
            }
            for move in plan.moves {
                if let value = store.object(forKey: move.from) {
                    store.set(value, forKey: move.to)
                    store.removeObject(forKey: move.from)
                } else if let value = move.otherwise.flatMap({ store.object(forKey: $0) }) {
                    store.set(value, forKey: move.to)
                } else {
                    store.removeObject(forKey: move.to)
                }
            }
            if let owner = plan.owner { store.set(owner, forKey: keys.owner) }
            for mark in plan.marks { store.set("1", forKey: mark) }
            if suffix.isEmpty, !plan.moves.isEmpty { moved = true }
        }
        if moved { readProfileValues() }
        loadCoreSwitches()
    }

    /// The switches the core keeps itself (delete lock, empty series, missing episodes, episode pictures in lists) are the ones of
    /// the profile in front. The settings page hands them over too, but only once it has been opened (F-411).
    func loadCoreSwitches() { applyStoredSettings(store: UserDefaultsSettingsStore()) }

    /// The profile settings this model holds, read again after the stored ones changed hands. They stayed those of the profile
    /// before, and one touch of a setting that is stored whole (the subtitle look, the Home rows) wrote them into the next
    /// profile's (F-405). Only read: what the profile never set stays unset.
    private func readProfileValues() {
        let store = UserDefaults.standard
        readingProfile = true
        defer { readingProfile = false }
        progressOnTiles = store.object(forKey: "fortschritt") as? Bool ?? true
        collectionsLandscape = store.object(forKey: "sammlungenQuer") as? Bool ?? false
        watchlistShown = store.object(forKey: "merklisteAn") as? Bool ?? true
        alphabetShown = store.object(forKey: "alphabetAn") as? Bool ?? true
        watchersShown = store.object(forKey: "gesehenVonAn") as? Bool ?? true
        audioLanguage = store.string(forKey: "tonSprache") ?? ""
        subtitleLanguage = store.string(forKey: "utSprache") ?? ""
        // After the language, which switches it on by itself.
        subtitleAutomatic = store.object(forKey: "utAuto") as? Bool ?? automaticSubtitlesDefault()
        subtitleLook = SubtitleLook.read(store.data(forKey: "utAussehen"))
        nextAutomaticSelected = store.object(forKey: "naechsteAuto") as? Bool
        newAccessDisconnected = store.object(forKey: "neuGetrennt") as? Bool ?? true
        startRails = StartRailsEpisode.applicable(stored: store.stringArray(forKey: "startReihen") ?? [])
        startOut = Set((store.stringArray(forKey: "startAus") ?? []).compactMap(StartRail.init(rawValue:)))
        genreChips = store.object(forKey: "genreChips") as? Bool ?? false
        startGenres = store.stringArray(forKey: "startGenres") ?? []
        backSeconds = store.object(forKey: "zurueckSek") as? Int ?? 10
        forwardSeconds = store.object(forKey: "vorSek") as? Int ?? 10
    }
    /// While stored values are only read into the model, their `didSet` writes nothing back.
    @ObservationIgnored private var readingProfile = false

    /// The first start after an update from 1.1.0 or older: every signed-in profile keeps what applied to the whole device
    /// until then (F-395). Once per group; a value a profile holds already stays, and a profile added later inherits nothing.
    private func inheritProfileSlots(_ session: Session, _ store: SettingValues) {
        let known = accounts.map { SlotAccount(key: $0.accountKey, suffix: $0.serverSuffix) }
        for group in settingsSyncInheritGroups(active: session.accountKey, accounts: known) {
            let keys = settingsSyncSlotKeys(suffix: group.suffix, account: session.accountKey)
            guard store.object(forKey: keys.kept) == nil else { continue }
            let plan = settingsSyncInheritPlan(suffix: group.suffix, storedOwner: store.string(forKey: keys.owner),
                                               accounts: group.accounts)
            for copy in plan.copies where store.object(forKey: copy.to) == nil {
                if let value = store.object(forKey: copy.from) { store.set(value, forKey: copy.to) }
            }
            if let owner = plan.owner { store.set(owner, forKey: keys.owner) }
            for mark in plan.marks { store.set("1", forKey: mark) }
        }
    }

    private func playbackLoad() {
        let store = UserDefaults.standard
        let k = serverKey
        scopeProfileSlots()
        alwaysDirectPlay = store.object(forKey: "immerDirectPlay" + k) as? Bool
            ?? store.object(forKey: "immerDirectPlay") as? Bool ?? true
        bitratesLimit = store.object(forKey: "bitratenGrenze" + k) as? Int
            ?? store.integer(forKey: "bitratenGrenze")
        readingProfile = true
        startLibraries = StartLibraries.read(store.data(forKey: "startBibliotheken" + k))
        startOrder = store.stringArray(forKey: "startReihenfolge" + k) ?? []
        readingProfile = false
        refreshLibrariesOff()
    }

    private func remember(_ value: Any, _ name: String) {
        guard !readingProfile else { return }
        UserDefaults.standard.set(value, forKey: name)
    }

    // MARK: - Several libraries of the same kind

    /// All libraries of a type, in the server's order.
    ///
    /// **A server can have several movie libraries**: one on an external disk, one
    /// local. The "Movies" tab used `views.first` and so showed only the first; the
    /// second was unreachable in the app. It was never noticed because our test
    /// server has exactly one.
    ///
    /// Search, "Continue Watching" and "Recently Added" go to the server without
    /// `ParentId` and so always saw everything; only browsing was halved.
    func libraries(art: String) -> [Item] {
        views.filter { $0.collectionType == art && libraryIsOn($0.id) }
    }

    /// **The library a start-page row asks.** With several libraries of one type and no
    /// remembered choice, `selectedLibrary` is only "the first", so "Recently added series"
    /// showed that one library (Kids on top, the rest missing). Nothing was ever chosen, so
    /// the row asks all of them, like the "All" list on the tab.
    func startLibrary(art: String) -> Item? {
        // **"All" is a choice too.** The tab stores `alle` when someone picks "All"; that is
        // not a library ID, so `selectedLibrary` fell back to the first one (Kids on top again).
        let available = libraries(art: art)
        if let remembered = UserDefaults.standard.string(forKey: Self.libraryName(art)),
           let hit = available.first(where: { $0.id == remembered }) {
            return hit
        }
        return available.count > 1 ? nil : available.first
    }

    private static func libraryName(_ art: String) -> String { "bibliothek-\(art)" }


    // MARK: - Title menu: All, Collections, Libraries

    /// The account's collections; `nil` until asked.
    private(set) var collectionDirectory: CollectionDirectory?
    /// The account's video playlists ; `nil` until asked or
    /// if the server did not answer.
    private(set) var playlistDirectory: PlaylistDirectory?
    /// Movies and series per mixed library.
    private(set) var libraryShares: [String: LibraryShare] = [:]
    /// Which account and which libraries both apply to.
    private var offeringFor: String?
    private var offeringRuns: String?

    private var offeringKey: String {
        "\(accountSwitch)|" + views.map(\.id).joined(separator: ",")
    }

    /// What the title of this section offers for selection; the rule lives in the
    /// package (``SectionOffering``).
    ///
    /// **What belongs to another account does not count.** Until the new one has
    /// loaded, only what `views` alone provides is shown.
    func sectionOffering(art: String) -> SectionOffering {
        let applies = offeringFor == offeringKey
        return SectionOffering.compose(art: art, views: views.filter { libraryIsOn($0.id) },
                                      shares: applies ? libraryShares : [:],
                                      directory: applies ? collectionDirectory : nil,
                                      playlists: applies ? playlistDirectory : nil)
    }

    /// Fetches collections and shares of mixed libraries.
    ///
    /// **Not in `loadViews`**, but after the home page: `HomeModel` triggers
    /// it once the rows are up, so the first detail or library page does not wait
    /// for it.
    ///
    /// **Not only once per account.** An earlier version remembered the result until
    /// account or libraries changed; creating a collection on the server only showed
    /// after restarting the app. Now a state is valid for a minute; opening Movies
    /// or Series again after that checks again.
    func offeringLoad() async {
        guard let client, !views.isEmpty else { return }
        let of = offeringKey
        let freshValue = offeringTime.map { Date().timeIntervalSince($0) < 60 } ?? false
        guard offeringFor != of || !freshValue, offeringRuns != of else { return }
        offeringRuns = of
        defer { if offeringRuns == of { offeringRuns = nil } }
        let state = views
        async let shares = client.libraryShares(views: state)
        async let directory: CollectionDirectory? = {
            let withHidden = (try? await client.userViews(hidden: true)) ?? state
            if CollectionDirectory.hidden(visible: state, withHidden: withHidden) {
                return .empty
            }
            return try? await client.collectionDirectory(viewList: withHidden)
        }()
        // A server without an answer shows no playlists; that must not hold back
        // collections.
        async let playlists: PlaylistDirectory? = try? await client.playlistDirectory()
        let newPlaylists = await playlists
        let newShares = await shares
        let newDirectory = await directory
        // The account changed in the meantime: the result belongs to nobody
        // anymore.
        guard of == offeringKey else { return }
        libraryShares = newShares
        playlistDirectory = newPlaylists
        // **Failed is not empty.** Without an answer the state stays invalid, and the
        // next page asks again.
        guard let newDirectory else { return }
        collectionDirectory = newDirectory
        offeringFor = of
        offeringTime = Date()
    }
    private var offeringTime: Date?

    /// The IDs of the libraries that "All" reads from, for the filter, with the
    /// same filters as the page.
    func titleFilter(_ source: ShelfSource, filter: LibraryFilter) async -> TitleFilter? {
        guard let client else { return nil }
        do {
            return try await client.titleFilter(source, filters: filter.jellyfinFilter,
                                              isWatched: filter.isWatched)
        } catch {
            Self.log.error("Titelsieb fehlgeschlagen: \(error.localizedDescription, privacy: .public)")
            return nil
        }
    }

    /// The collections a title belongs to, from the directory, only if it belongs
    /// to this account.
    func collections(with title: Item) -> [ItemCollection] {
        guard offeringFor == offeringKey else { return [] }
        return collectionDirectory?.collections(with: title) ?? []
    }

    /// The posters of the first titles per collection, fetched once and then from
    /// memory: the mosaic asks anew on every appearance, and the same query each time
    /// would be wasteful. Like Android (`MosaicCache` in `CollectionPage.kt`).
    /// Cleared on account switch, in `afterSwitch()`.
    private var collectionTitleCache: [String: [Item]] = [:]

    /// The titles of a collection for the row on the detail page.
    ///
    /// **Silent, without `errorMessage`.** The row is an extra; if it fails it is
    /// missing. An error message over the whole page would be too loud for a row
    /// nobody asked for.
    func collectionTitle(_ collection: ItemCollection, art: String) async -> [Item]? {
        await collectionTitle(collection, art: art, limit: 100)
    }

    /// **The first four posters for the mosaic** of a collection without its own
    /// image: four titles, not a hundred. If the full list is already in memory,
    /// they come from there.
    func collectionPosters(_ collection: ItemCollection, art: String) async -> [Item]? {
        if let full = collectionTitleCache[collection.id + "|" + art] {
            return Array(full.prefix(4))
        }
        return await collectionTitle(collection, art: art, limit: 4)
    }

    private func collectionTitle(_ collection: ItemCollection, art: String, limit: Int) async -> [Item]? {
        let key = collection.id + "|" + art + (limit == 100 ? "" : "|\(limit)")
        if let saved = collectionTitleCache[key] { return saved }
        guard let client else { return nil }
        let source = ShelfSource(parent: collection.id, art: art, collection: true)
        guard let found = try? await client.items(parentID: source.parent, limit: limit,
                                       sortBy: Sorting.erscheinung.inputField,
                                       sortOrder: source.bearing(.erscheinung),
                                       recursive: source.recursive,
                                       includeItemTypes: source.types).items else { return nil }
        collectionTitleCache[key] = found
        return found
    }

    /// A "Part of the collection" row: the collection and its other titles.
    typealias CollectionRailsData = (collection: ItemCollection, title: [Item])

    /// The "Part of the collection" rows for a title; empty if it is in no
    /// collection. The movie page fetches them together with extras and similar
    /// titles and fades everything in at once.
    ///
    /// **Once here, not per platform.** The same loop existed in three
    /// `Sammlungsreihe` views (iPhone, Mac, TV). The views stay separate because
    /// pointer, focus and finger need different paths to the collection page; what
    /// they show is decided only by this function.
    func collectionRails(toward title: Item) async -> [CollectionRailsData] {
        guard let art = LibraryGenre.art(toType: title.type) else { return [] }
        // **An existing directory is enough; refreshing happens on the side.** The
        // detail page waits for these rows before fading in; with `await` it hung on
        // two sequential fetches on first open (and after every minute): `UserViews`
        // with hidden ones and all collections. Measured: movie page 417-527 ms, the
        // rest after title and plan being just this wait.
        if offeringFor == offeringKey {
            Task { await offeringLoad() }
        } else {
            await offeringLoad()
        }
        var found: [CollectionRailsData] = []
        // At most two rows. If a movie is in more collections, the others are mostly
        // automatically created duplicates.
        for collection in collections(with: title).prefix(2) {
            guard let list = await collectionTitle(collection, art: art) else { continue }
            let other = ListRules.withoutDouble(list).filter { $0.id != title.id }
            if !other.isEmpty { found.append((collection, other)) }
        }
        return found
    }

    /// The remembered choice of this section, checked against the offer.
    func sectionSelection(art: String) -> SectionSelection {
        sectionOffering(art: art)
            .choice(remembered: UserDefaults.standard.string(forKey: Self.libraryName(art)))
    }

    func sectionSelect(_ choice: SectionSelection, art: String) {
        remember(choice.rememberValue, Self.libraryName(art))
    }

    /// What is reported to the server as the limit. The computation lives in the
    /// package (``Bitratengrenze``) because Linux must give the same answer and it
    /// existed there verbatim a second time.
    var profileBitrate: Int {
        // The limit on mobile data (`bitratenGrenzeMobil`, -1 = as on Wi-Fi); the choice is the core's (`max_bitrate`).
        let mobile = UserDefaults.standard.object(forKey: "bitratenGrenzeMobil" + serverKey) as? Int ?? -1
        return Int(maxBitrate(network: CurrentNetwork.kind, alwaysDirectPlay: alwaysDirectPlay,
                              wifiMegabit: Int64(bitratesLimit), mobileMegabit: Int64(mobile)))
    }
    var serverVersion: String?
    var isWorking = false

    /// **One hook, and here.**
    ///
    /// `client` is set in five places: on connect, on sign-in, on account switch, on
    /// restore and on sign-out, and downloads must follow at all five. Five calls in
    /// five places are four chances to forget one; that is exactly how the remote
    /// control got stuck on account switch. `session` is already right here: `bundle`
    /// is set before `client` on each of the five paths.
    private(set) var client: (any MediaServer)? {
        didSet {
            downloads.signIn(client: client, account: session?.storageAccount)
            DiscordIndicator.shared.server = client as? JellyfinClient
            // The group belongs to the account: on switch and sign-out it is left with
            // the old client (`SharedModel.accountSwitched`).
            if client !== oldValue { SharedModel.shared.accountSwitched(alt: oldValue) }
            // A Plex server moves between addresses with the network; the next launch should
            // start from the one that worked last, not from a stale one.
            if let plex = client as? PlexClient, client !== oldValue {
                Task { [weak self] in
                    await plex.onSessionChange { moved in
                        Task { @MainActor in self?.plexRouteMoved(moved, from: plex) }
                    }
                    // The token can run out in the middle of a session.
                    await plex.onUnauthorized {
                        Task { @MainActor in await self?.plexTokenRejected(plex) }
                    }
                }
            }
            // The same for a Jellyfin or Emby token that runs out in the middle of a session (r12-r8).
            if let jellyfin = client as? JellyfinClient, client !== oldValue {
                Task { [weak self] in
                    await jellyfin.onUnauthorized {
                        Task { @MainActor in await self?.tokenRejected(jellyfin) }
                    }
                }
            }
            // Settings follow the account (`SettingsSyncRun`); runs aside, never in the way.
            settingsSync.bind(client: client, session: session)
        }
    }
    /// **What the connected server can do.** Screens ask this where a feature exists only on
    /// some kinds of server. Without a client (offline, before the first connection) the
    /// kind of the stored session answers, so a screen does not flicker while connecting;
    /// without any session, Jellyfin's set applies.
    func can(_ capability: ServerCapability) -> Bool {
        (client?.capabilities ?? (session?.kind ?? .jellyfin).capabilities).contains(capability)
    }
    /// Whether the Seerr settings (the form and every entry to it) show at all: the server kind has Seerr and the core says
    /// requests are on. Without Seerr the app shows nothing of it.
    /// The server offers requests and the person did not switch "Anfragen" off (Funktionen on the profile).
    var showsSeerrSettings: Bool { can(.seerr) && seerr.requestsOffered && UserDefaults.standard.object(forKey: "anfragenAn") as? Bool ?? true }
    /// The client as the Jellyfin-only parts see it, `nil` if the server cannot do them.
    var remoteServer: (any RemoteSessionServer)? {
        // Emby's client is a `JellyfinClient` too, so the type alone does not say.
        can(.remoteControl) ? client as? any RemoteSessionServer : nil
    }

    /// Keeps the settings equal across devices through the account's display preferences.
    let settingsSync = SettingsSyncRun()
    /// The last answer for this account, set the moment the session is known: the tab bar shows Live TV (or Downloads)
    /// from its first frame instead of switching once the server has answered. An account that has never been asked starts
    /// without: what the account before may see is not its own.
    func recallLiveTv() {
        guard let session else { return }
        let known = UserDefaults.standard.object(forKey: Self.liveTvKey(session)) as? Bool ?? false
        liveTvOffered = known
        liveTvOn = known && (UserDefaults.standard.object(forKey: "liveAktiv") as? Bool ?? true)
    }

    /// The server's answer is kept for the account it is about and shows only while that account is still in use: a slow
    /// answer for the account before must not decide for the one after it.
    func noteLiveTv(_ offered: Bool, of asked: Session) {
        UserDefaults.standard.set(offered, forKey: Self.liveTvKey(asked))
        guard session?.accountKey == asked.accountKey else { return }
        liveTvOffered = offered
        liveTvOn = offered && (UserDefaults.standard.object(forKey: "liveAktiv") as? Bool ?? true)
    }

    static func liveTvKey(_ session: Session) -> String { liveTvKey(session.accountKey) }
    private static func liveTvKey(_ account: String) -> String { "liveTvAngeboten." + account }

    /// ``liveTvOn`` for the bar: while another account arrives, what is known of that one (`LiveTvTab`).
    var liveTvInBar: Bool {
        LiveTvTab.shows(active: liveTvOn, account: session?.accountKey, arriving: AccountSwitchTransition.shared.transition?.account) {
            UserDefaults.standard.bool(forKey: Self.liveTvKey($0)) && (UserDefaults.standard.object(forKey: "liveAktiv") as? Bool ?? true)
        }
    }

    private(set) var session: Session? {
        didSet {
            if session?.accountKey != oldValue?.accountKey {
                settingsSync.accountChanges(to: session) { playbackLoad(); recallLiveTv() }
                #if os(iOS)
                PlayerFrame.callOffWaiting()
                #endif
            } else if session?.serverURL != oldValue?.serverURL {
                playbackLoad()
                recallLiveTv()
            }
        }
    }
    #if DEBUG
    /// Neighbour snapshots (`Tests/GatesIOS`) only: a signed-in model without a sign-in round trip.
    /// With a real address (the gate seed server) the client exists too, so Filme/Serien load their lists from it.
    func seedSessionForGates(_ s: Session) {
        session = s
        if s.serverURL.host == "127.0.0.1", let seeded = Self.makeServer(session: s) { client = seeded }
    }
    #endif

    /// All accounts on this server, in the order of the strip above the profile
    /// page. Empty while nobody is signed in.
    /// The Seerr connection. **Lives here because it holds a session**: a view that
    /// owns it loses it on closing, and a second model alongside would have a second
    /// access.
    let seerr = SeerrModel()

    /// What is stored on the device. **Lives here for the same reason as
    /// `seerr`:** it holds a background session, and a view that owned it would
    /// lose it on closing, in the middle of a download.
    let downloads = DownloadManager()

    private(set) var accounts: [Session] = []

    /// Counts every account switch. Views attach to it to reload.
    ///
    /// **Why a counter and not `phase`.** On first sign-in the phase jumps from
    /// `disconnected` to `ready`, and the home page hangs on that. Switching between
    /// two accounts it stays at `ready`, so nothing happens and the screen keeps
    /// showing the previous account.
    private(set) var accountSwitch = 0

    /// **Counts every finished playback, but only once the server knows it.**
    ///
    /// Reported bug: leaving an episode after six or seven minutes, and the series
    /// page kept showing it as unwatched. Measured on the simulator against the test
    /// server: the final report arrived and the server tracked the position to the
    /// second (399 s reported, 399 s stored). Only the page underneath was wrong: it
    /// had fetched its state **before** playback and never again, since on tvOS and
    /// macOS the player lies as a layer over the page that stays put, and `.task`
    /// does not rerun.
    ///
    /// Counting happens after the final report and not when the player closes: a
    /// reload on close asks before the report arrived and gets the state of the last
    /// beat, up to ten seconds too early. Pages with progress attach their refresh
    /// here.
    private(set) var playbackEnded = 0
    /// The player's frame is sliding away (set by `PlayerFrame.close`, cleared when the dismissal has ended).
    private(set) var playerDismissing = false

    /// Counts a finished playback at once: the reload starts while the player still closes. It is not the load that must
    /// wait but the moment Start's rows change (`StartApplyGate`): never inside the slide, never under a finger.
    private func playbackEndedCount() {
        playbackEnded += 1
        AppLog.writeOut("[Melden] Seitenzähler +1")
    }

    /// `PlayerFrame` calls this when its dismissal starts (`true`) and when it has ended (`false`).
    func playerDismissal(_ running: Bool) {
        playerDismissing = running
        StartApplyGate.shared.setDismissing(running)
    }
    /// A watch state was changed by hand (episode, season, series).
    private(set) var watchStateChanged = 0
    /// **What pages with watch state listen to.** Both change what is shown there:
    /// an episode watched to the end and a manual checkmark. Previously they
    /// listened only to the first; marking a whole series showed the episodes below
    /// still open until the page was reopened.
    var pagesRefresh: Int { playbackEnded + watchStateChanged }
    /// A title was added to or removed from the watchlist.
    private(set) var watchlistChanged = 0
    /// A page's own write reached the server (the core told the page): other pages reload.
    func noteWatchStateChanged() { watchStateChanged += 1 }
    func noteWatchlistChanged() { watchlistChanged += 1 }
    /// **What lists listen to** (watchlist, movies/series, search): watch state
    /// and bookmarks. Detail pages deliberately listen only to `pagesRefresh`,
    /// since they set the bookmark themselves.
    var listenRefresh: Int { pagesRefresh + watchlistChanged }

    /// **The source of truth for who is signed in.**
    ///
    /// `session` stays alongside because half the app reads it; it is updated from
    /// here and set nowhere else. Two places allowed to claim the same thing drift
    /// apart, which is exactly what happened with `hitInfo`.
    private var bundles = ServerBundles() {
        didSet {
            accounts = bundles.kinds.flatMap { bundles.bundle(for: $0)?.accounts ?? [] }
            session = bundles.active?.activeOne
            // Seerr is tied to a server: on switching to another, its access applies.
            // Within one server nothing changes.
            seerr.userName = { [weak self] in self?.session?.userName }
            seerr.mediaUser = { [weak self] in
                guard let session = self?.session, session.kind == .jellyfin, !session.showsEngine else { return nil }
                return session.userID
            }
            seerr.mediaServer = { [weak self] in self?.client }
            seerr.mediaAddress = { [weak self] in self?.session?.serverURL.absoluteString }
            seerr.knownEngines = { [weak self] in
                EngineMark.all + (self?.accounts ?? []).filter(\.isEngine).map(\.serverURL.absoluteString)
            }
            seerr.tellMediaServer = { [weak self] hub in
                if let session = self?.session { SeerrCore.tell(hub, mediaServer: session) }
            }
            seerr.serverSuffix = { [weak self] in self?.session?.serverSuffix }
            seerr.plexToken = { [weak self] in
                guard let session = self?.session, session.kind == .plex else { return nil }
                return session.plex?.accountToken
            }
            seerr.engine = { [weak self] in
                guard let session = self?.session, session.showsEngine else { return nil }
                return (session.serverURL, session.accessToken)
            }
            seerr.isAdmin = { [weak self] in await self?.isMediaServerAdmin() ?? true }
            // What the server before said about requests is not this one's word.
            #if canImport(SwiftlyCore)
            takeRequests(factsAccount.map { core.raw.serverFacts(account: $0) })
            #endif
            seerr.serverSwitched(session?.serverIdentity, user: session?.userName)
            profileImagePrefetch()
        }
    }

    /// The bundle of the current kind of server. Writing it keeps the kind, so
    /// switching or removing an account inside one kind stays a one-line change; a
    /// new account of another kind goes through ``bundleRecord(_:)``.
    private var bundle: AccountBundle? {
        get { bundles.active }
        set { bundles.set(newValue, for: bundles.activeKind) }
    }

    #if DEBUG
    /// Records an account in the bundle of **its own kind** and makes that kind current. Only the
    /// test session (`setTestSession`) writes a bundle from Swift; real accounts are made by the core
    /// (`AccountsHost`) and read back with ``loadBundles()``.
    private func bundleRecord(_ s: Session) -> Bool {
        let kind = s.kind
        let (new, _) = AccountBundle.record(s, in: bundles.bundle(for: kind))
        let wasSignedIn = !bundles.kinds.isEmpty
        bundles.set(new, for: kind)
        bundles.switchTo(kind)
        return wasSignedIn
    }
    #endif

    /// **The images of the other accounts, before anyone asks.**
    ///
    /// The URL is available immediately: it is built from server address, ID and
    /// access, without a network trip. The **image** itself was only fetched once
    /// the profile glyph first appeared on screen, so opening the profile the first
    /// time briefly showed the letter and then the image. Feedback: "on first open
    /// the other profile images appear later."
    ///
    /// There are at most a handful of small images, and they are fixed as soon as
    /// the bundle exists. Whoever fetches them then has them when needed. Without
    /// priority: the current poster goes first.
    private func profileImagePrefetch() {
        let addresses = accounts.compactMap { userImageURL(for: $0) }
        guard !addresses.isEmpty else { return }
        Task.detached(priority: .background) {
            for address in addresses {
                _ = await ImageCache.shared.load(address, onDevice: true)
            }
        }
    }

    /// A person's picture for the design package: with the own headers of its server, which stay behind on a redirect to another.
    nonisolated static func faceData(_ url: URL) async -> Data? {
        guard let (data, answer) = try? await URLSession.shared.guardedData(for: .settled(url)),
              (answer as? HTTPURLResponse).map({ (200..<300).contains($0.statusCode) }) ?? true else { return nil }
        return data
    }

    /// The servers in the bundle, in the order of their first account.
    var server: [URL] {
        var seen = Set<String>()
        return accounts.filter { seen.insert($0.kind.rawValue + "|" + $0.serverIdentity).inserted }.map(\.serverURL)
    }
    /// The accounts on the server of that address. A Plex server is its machine, so a
    /// profile that connected through another route (home network, relay) still sits on
    /// the same card.
    /// The entry of ``server`` that the signed-in account sits on.
    var sessionServer: URL? {
        guard let s = session else { return nil }
        return server.first { accounts(on: $0).contains { $0.accountKey == s.accountKey } } ?? s.serverURL
    }
    func accounts(on server: URL) -> [Session] {
        let wanted = Session.serverIdentity(of: server)
        guard let first = accounts.first(where: { Session.serverIdentity(of: $0.serverURL) == wanted })
        else { return [] }
        return accounts.filter { $0.kind == first.kind && $0.serverIdentity == first.serverIdentity }
    }

    nonisolated private static let sessionKey = "session"
    nonisolated static let log = Logger(subsystem: "de.paulherter.swiftly", category: "start")

    /// Stable device ID. Jellyfin lists the session with it in the dashboard.
    /// **No longer `private`.** `TakeoverModel` must know its own ID, otherwise
    /// the device shows itself as "playing elsewhere", which only becomes noticeable
    /// when a single device is running.
    static var deviceID: String = {
        let key = "de.paulherter.swiftly.deviceID"
        if let existing = UserDefaults.standard.string(forKey: key) { return existing }
        let fresh = UUID().uuidString
        UserDefaults.standard.set(fresh, forKey: key)
        return fresh
    }()

    static var deviceName: String {
        #if canImport(UIKit)
        UIDevice.current.name
        #else
        "Mac"
        #endif
    }

    init() {
        CoreErrorText.install()
        let store = UserDefaults.standard
        // `object(forKey:)` distinguishes "never set" from "off"; with
        // `bool(forKey:)` the default would always be false.
        alwaysDirectPlay = store.object(forKey: "immerDirectPlay") as? Bool ?? true
        bitratesLimit = store.integer(forKey: "bitratenGrenze")
        landscapeFixed = store.object(forKey: "querformatFest") as? Bool ?? true
        progressOnTiles = store.object(forKey: "fortschritt") as? Bool ?? true
        collectionsLandscape = store.object(forKey: "sammlungenQuer") as? Bool ?? false
        watchlistShown = store.object(forKey: "merklisteAn") as? Bool ?? true
        alphabetShown = store.object(forKey: "alphabetAn") as? Bool ?? true
        watchersShown = store.object(forKey: "gesehenVonAn") as? Bool ?? true
        watchersServers = Set(store.stringArray(forKey: "gesehenVonServer") ?? [])
        audioLanguage = store.string(forKey: "tonSprache") ?? ""
        let languageStored = store.string(forKey: "utSprache") ?? ""
        subtitleLanguage = languageStored
        var automaticStored = store.object(forKey: "utAuto") as? Bool ?? automaticSubtitlesDefault()
        // **Once:** a language chosen before the language started to switch "automatic" on never took effect. Set it now.
        if !store.bool(forKey: "utAutoNachgezogen") {
            store.set(true, forKey: "utAutoNachgezogen")
            if !languageStored.isEmpty, !automaticStored {
                automaticStored = true
                store.set(true, forKey: "utAuto")
            }
        }
        subtitleAutomatic = automaticStored
        subtitleLook = SubtitleLook.read(store.data(forKey: "utAussehen"))
        // **Never set does not mean "on".** Then the Jellyfin account's setting
        // applies; whoever flipped the switch keeps it.
        nextAutomaticSelected = store.object(forKey: "naechsteAuto") as? Bool
        #if DEBUG
        // UI test only: the viewer's own choice "on", so the next-episode card is offered (the app's rule stays as it is).
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyNextAuto") { nextAutomaticSelected = true }
        // UI test only: the viewer's own choice "off", so no episode starts beneath a sheet while the test is at it.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyNextAutoOff") { nextAutomaticSelected = false }
        #endif
        // **Split is the default.** Whoever explicitly turned it off keeps that;
        // whoever never touched it gets the two rows.
        newAccessDisconnected = store.object(forKey: "neuGetrennt") as? Bool ?? true
        // **The computation lives in the package** (`StartRailsEpisode.applicable`): a
        // row that did not exist when stored is appended, and anything duplicated in
        // the stored list comes out once. A second version of the same computation used
        // to live here and knew only the first half. A device on which "neueFilme" was
        // stored twice carried the error across every launch.
        let storedRails = store.stringArray(forKey: "startReihen") ?? []
        let applicableRails = StartRailsEpisode.applicable(stored: storedRails)
        if !storedRails.isEmpty, applicableRails.map(\.rawValue) != storedRails {
            let before = storedRails.joined(separator: ",")
            let afterwards = applicableRails.map(\.rawValue).joined(separator: ",")
            Self.log.info("Startreihen glattgezogen: abgelegt \(before, privacy: .public) → \(afterwards, privacy: .public)")
        }
        startRails = applicableRails
        startOut = Set((store.stringArray(forKey: "startAus") ?? []).compactMap(StartRail.init(rawValue:)))
        genreChips = store.object(forKey: "genreChips") as? Bool ?? false
        startGenres = store.stringArray(forKey: "startGenres") ?? []
        startLibraries = StartLibraries.read(store.data(forKey: "startBibliotheken"))
        startOrder = store.stringArray(forKey: "startReihenfolge") ?? []
        bufferLevel = (store.string(forKey: "pufferstufe")
                       .flatMap(BufferLevel.init(rawValue:))) ?? .normal
        discordShow = store.object(forKey: "discordAnzeigen") as? Bool ?? false
        backSeconds = store.object(forKey: "zurueckSek") as? Int ?? 10
        forwardSeconds = store.object(forKey: "vorSek") as? Int ?? 10
        downloadsAn = store.object(forKey: "downloadsAn") as? Bool ?? false
        onlyOverWLAN = store.object(forKey: "nurUeberWLAN") as? Bool ?? true

        // `didSet` does not run during `init`; the switch must be passed through once
        // by hand, otherwise the manager downloads over cellular on first launch
        // despite the default forbidding it.
        downloads.onlyOverWLAN = onlyOverWLAN
        // Same reason for the path observer: without it the manager stayed at "Wi-Fi"
        // and "network available" after every restart, and "Wi-Fi only" only took
        // effect once someone touched a switch.
        if downloadsAn { downloads.networkObserve() }

        // **The package gets a thread to the outside.**
        //
        // `AppLog` lives here in the app because it writes to a file in the app
        // container; the package does not know it. But the quietest places in the whole
        // app are exactly there: a connection that does not come up, a response nobody
        // looks at.
        settingsSync.attach(self)
        #if canImport(SwiftlyCore)
        followRequests()
        #endif
        TrackSupport.write = { AppLog.writeOut($0) }
        JellyfinKit.StreamForwarder.log = { AppLog.writeOut($0) }
        // First launch, the App Store listener and the supporter status. Here because
        // this model exists exactly once per process, on every Apple platform.
        SupportModel.shared.start()

        // **Off the main path:** the test reads and writes only the "dauertest" entry
        // and reports to the log, nothing the sign-in needs. Previously up to four
        // keychain calls sat before the first frame.
        Task.detached(priority: .utility) { Self.keychainSelfIt() }
        // **Before the session.** Behind a gateway the very first request needs its
        // own headers, and the first posters right after.
        Self.ownHeadersLoad()
        // The faces of the sign-in and of the account lists are drawn by the design package, which knows no server.
        SwiftlyFaces.load = Self.faceData
        ProtectedSettings.shared.moveOld()
        StartPictures().removeOld()
        #if os(tvOS)
        Task.detached(priority: .utility) { Shelf.shared.replaceOld() }
        #endif
        #if DEBUG
        // `-SwiftlyLiveRevoked <emby|jellyfin|plex> <address>` (u7-5 proof): the core keeps that kind as refused, with its
        // address, so the profile shows the "sign in again" row (the proof keychain, never the user's accounts).
        AccountsHost.shared.debugMarkRevoked(arguments: ProcessInfo.processInfo.arguments)
        // `-SwiftlyLiveMemory` (a real device with real accounts): the fixture account lives in memory only and is
        // never written to the Keychain, and the stored accounts are not read.
        if LiveRun.inMemory, let live = LiveRun.session() {
            var only = ServerBundles()
            var (record, _) = AccountBundle.record(live, in: nil)
            // `-SwiftlyFixtureAccounts <n>`: n-1 more people on the same fixture server (proof of "Wechseln" and its sheet);
            // the first one stays the signed-in one.
            if let n = LiveRun.value("-SwiftlyFixtureAccounts").flatMap(Int.init), n > 1 {
                for name in ["Mara", "Jonas", "Lea", "Tim", "Nora", "Ben", "Ida", "Emil", "Eva", "Finn"].prefix(n - 1) {
                    record.record(Session(accessToken: "fixture", userID: "p-\(name.lowercased())", userName: name, serverURL: live.serverURL))
                }
                record.switchTo(toward: live.accountKey)
            }
            // `-SwiftlyFixtureSecondServer`: a second server where a person has the same name as the signed-in one (proof
            // that "Wer schaut?" tells two "demo" apart by the server's name).
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyFixtureSecondServer"), let other = URL(string: "http://zweitserver.zuhause:8096") {
                record.record(Session(accessToken: "fixture", userID: "p-zweit", userName: live.userName, serverURL: other))
                record.switchTo(toward: live.accountKey)
            }
            // `-SwiftlyStoreAccounts` (store picture of Profil → Konto only): one believable account per kind besides the
            // signed-in fixture one: a Swiftly Engine, a Plex and an Emby. Memory only, like everything under this flag.
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyStoreAccounts") {
                let engine = URL(string: "http://engine.zuhause:8096")!
                EngineMark.set(engine, engine: true)
                record.record(Session(accessToken: "store", userID: "s-engine", userName: "Lena", serverURL: engine))
                record.switchTo(toward: live.accountKey)
                for (kind, name, address) in [(ServerKind.plex, "Familie", "http://plex.zuhause:32400"),
                                              (ServerKind.emby, "Kino", "http://emby.zuhause:8096")] {
                    guard let url = URL(string: address) else { continue }
                    let plex = kind == .plex
                        ? PlexSessionDetails(machineIdentifier: "store", serverName: "Wohnzimmer", accountToken: "store", isLocal: true)
                        : nil
                    let (other, _) = AccountBundle.record(Session(accessToken: "store", userID: "s-\(kind.rawValue)", userName: name,
                                                                   serverURL: url, kind: kind, plex: plex), in: nil)
                    only.set(other, for: kind)
                }
            }
            only.set(record, for: live.kind)
            only.switchTo(live.kind)
            restoreSession(from: only)
            AppLog.writeOut("[Livelauf] Fixture-Sitzung nur im Speicher an \(live.serverURL.absoluteString)")
            liveSeerr()
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyPasswordProof") {
                Task { [self] in await PasswordProof.run(self) }
            }
            return
        }
        setTestSession()
        liveSeerr()
        #endif
        restoreSession()
        signOutTraces.finishAll()
        if accountsRead == .read { AccountsHost.shared.keepSeerrAnswersAfterLaunch() }
        // An earlier version left the launch picker's picture behind at a sign-out.
        if accountsRead == .read, accounts.isEmpty, AccountsHost.shared.signInRows().isEmpty { StartPictures().forget(signedIn: []) }
        #if DEBUG
        proofSignIn()
        engineSignIn()
        #endif
    }

    #if DEBUG
    /// `-SwiftlyEngineSignIn` with the environment `SWIFTLY_ENGINE_URL`, `SWIFTLY_ENGINE_USER`, `SWIFTLY_ENGINE_PASS` (launch
    /// them as `SIMCTL_CHILD_...`): the login form's two core calls, `check_server` then `sign_in` with the kind it found,
    /// then `adoptSignedIn`. The password never reaches the log; the check result is logged without any secret.
    private func engineSignIn() {
        let info = ProcessInfo.processInfo
        guard session == nil, info.arguments.contains("-SwiftlyEngineSignIn"),
              let raw = info.environment["SWIFTLY_ENGINE_URL"], let address = URL(string: raw),
              let user = info.environment["SWIFTLY_ENGINE_USER"], let password = info.environment["SWIFTLY_ENGINE_PASS"] else { return }
        Task { [self] in
            try? await Task.sleep(for: .seconds(3))
            do {
                let found = try await AccountsHost.shared.debugCheck(address: address)
                AppLog.writeOut("[Engine] check_server: kind=\(found.kind) requestsEnabled=\(found.requestsEnabled) features=\(found.features) name=\(found.name ?? "-") version=\(found.version ?? "-")")
                try await AccountsHost.shared.debugSignIn(address: address, kind: found.kind, user: user, password: password)
                AppLog.writeOut("[Engine] anmeldung ok, adoptSignedIn: \(adoptSignedIn())")
            } catch { AppLog.writeOut("[Engine] fehlgeschlagen: \(error)") }
        }
    }

    /// `-SwiftlyProofSignIn "<url>|<user>|<password>"` (clean install): signs in through the same core call and the same
    /// `adoptSignedIn` the form uses, so the sign-in transition runs; no input rights needed.
    private func proofSignIn() {
        let args = ProcessInfo.processInfo.arguments
        guard session == nil, let i = args.firstIndex(of: "-SwiftlyProofSignIn"), args.indices.contains(i + 1) else { return }
        let p = args[i + 1].split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        guard p.count == 3, let address = URL(string: p[0]) else { return }
        Task { [self] in
            try? await Task.sleep(for: .seconds(3))
            do {
                try await AccountsHost.shared.signIn(address: address, kind: .jellyfin, user: p[1], password: p[2])
                AppLog.writeOut("[Beleg] anmeldung ok, adoptSignedIn: \(adoptSignedIn())")
            } catch { AppLog.writeOut("[Beleg] anmeldung fehlgeschlagen: \(error)") }
        }
    }
    #endif

    /// Is the signed-in Jellyfin account an administrator (`Policy.IsAdministrator` of `/Users/Me`)? Only an admin types
    /// the Seerr address. Plex counts as yes (no admin concept here). No answer, a 401 or no policy block counts as NO (fail closed): a user
    /// who is not sure to be an admin does not get the field.
    func isMediaServerAdmin() async -> Bool {
        guard let session, session.kind != .plex else { return true }
        guard let (data, _) = try? await URLSession.shared.guardedData(for: Self.ownAccountRequest(session)),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let policy = object["Policy"] as? [String: Any] else { return false }
        return policy["IsAdministrator"] as? Bool ?? false
    }

    /// `GET /Users/Me` as the signed-in account, with the user's own headers for that server like every other call.
    static func ownAccountRequest(_ session: Session) -> URLRequest {
        var request = URLRequest.withOwnHeaders(session.serverURL.appendingPathComponent("Users/Me"))
        // The core's one header: Jellyfin 12.4 answers `X-Emby-Token` with 401.
        request.setValue(serverAuthorization(token: session.accessToken, deviceId: deviceID,
                                             deviceName: deviceName, version: VersionNumber.outBundle),
                         forHTTPHeaderField: "Authorization")
        request.timeoutInterval = 10
        return request
    }

    #if DEBUG
    /// `-SwiftlyFixtureSeerr`: the fixture server's Seerr is connected (see `LiveRun`).
    private func liveSeerr() {
        guard let access = LiveRun.seerrAccess() else { return }
        // Connected in the same turn, as a stored Keychain connection is: the Start page reserves the Seerr block
        // (skeleton) from its first frame and shows it blank while the fixture answers late.
        if let left = LiveRun.seerrLeftover { seerr.adoptFixtureLeftover(address: left) }
        seerr.adoptFixture(access, lookUp: false)
        Task { [seerr] in
            await LiveRun.seerrRole(for: access)
            await seerr.lookUp()
            // Proof for the harness (`events.jsonl`): the hub reads its state over the stored connection and the
            // library side finds the fixture's series by its TMDB id (Küstenwache, 7777) and fails on an unknown one.
            let hub = seerr.hub
            let info = try? await hub.refresh()
            let state = info.map { String(describing: $0.state) } ?? "failed"
            let library = JellyfinSeerrLibrary(server: { [weak self] in self?.client })
            let found = try? await library.find(art: "tv", tmdb: 7777)
            let absent = try? await library.find(art: "tv", tmdb: 424242)
            LiveRun.note(["kind": "seerr-hub", "state": state, "available": hub.available(),
                          "admin": info?.isAdmin ?? false,
                          "find-7777": found ?? "nil", "find-424242": absent ?? "nil"])
        }
    }
    #endif

    #if DEBUG
    /// **Self-test without a sign-in form.** Creates an account at a test address
    /// as if signed in, for launch and load tests against a replica server, without
    /// password and without interaction:
    ///
    /// xcrun simctl launch <device> <bundle-id> -testsitzung http://127.0.0.1:8899
    private func setTestSession() {
        let arguments = ProcessInfo.processInfo.arguments
        // `-SwiftlyFixture <url>`: the running-app matrix (`LiveRun`) signs in to the fixture server.
        if let live = LiveRun.session() {
            bundles = loadBundles()
            _ = bundleRecord(live)
            saveBundle()
            AppLog.writeOut("[Livelauf] Fixture-Sitzung an \(live.serverURL.absoluteString)")
            return
        }
        guard let i = arguments.firstIndex(of: "-testsitzung"), i + 1 < arguments.count,
              let address = URL(string: arguments[i + 1]) else { return }
        let s = Session(accessToken: "testmerkmal", userID: "testnutzer",
                        userName: "Test", serverURL: address)
        // `-testsitzung2`: a second account on the same test server, for the account
        // switch self-test (`AccountSwitchRun`). Added first so the first account
        // remains the signed-in one.
        bundles = loadBundles()
        if arguments.contains("-testsitzung2") {
            let second = Session(accessToken: "testmerkmal2", userID: "testnutzer2",
                                  userName: "Test 2", serverURL: address)
            _ = bundleRecord(second)
        }
        _ = bundleRecord(s)
        saveBundle()
        AppLog.writeOut("[Selbsttest] Testsitzung an \(address.absoluteString)")
    }
    #endif

    /// Re-reads what the core knows about this server (the Engine's "Anfragen" switch). A failed probe keeps the last value.
    func refreshServerFacts() async {
        requestsAsked = .now
        guard let account = factsAccount else { takeRequests(nil); return }
        let asked = session?.accountKey
        var facts = core.raw.serverFacts(account: account)
        if let fresh = await askServerFacts(account) { facts = fresh }
        // Another account is active by now: this is not about its server, and its own check asks there.
        guard session?.accountKey == asked else { return }
        takeRequests(facts)
        // Only an Engine names features; with requests on it answers the request screens itself.
        if !facts.features.isEmpty, seerr.requestsEnabled, let session {
            AppLog.writeOut("[Anfragen] Engine selbst als Anfrage-Server")
            seerr.useEngine(address: session.serverURL, token: session.accessToken)
        }
    }

    /// When the server in front was last asked about requests.
    @ObservationIgnored private var requestsAsked = ContinuousClock.Instant.now
    @ObservationIgnored private var requestsFollowing: Task<Void, Never>?
    @ObservationIgnored private var requestsFront: NSObjectProtocol?

    /// The Engine's administrator may switch requests on or off while the app is open: heard within a minute, sooner when the app comes
    /// back to the front, and after a film instead of during it.
    private func followRequests() {
        #if canImport(UIKit)
        let front = UIApplication.didBecomeActiveNotification
        #else
        let front = NSApplication.didBecomeActiveNotification
        #endif
        requestsFront = NotificationCenter.default.addObserver(forName: front, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in await self?.askRequestsAgain(after: .seconds(10)) }
        }
        requestsFollowing = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(5))
                guard let self else { return }
                #if canImport(UIKit)
                guard UIApplication.shared.applicationState == .active else { continue }
                #else
                guard NSApplication.shared.isActive else { continue }
                #endif
                await self.askRequestsAgain(after: .seconds(60))
            }
        }
    }

    /// Asks an Engine again, `after` that long at the soonest. Any other server says nothing about requests.
    func askRequestsAgain(after gap: Duration) async {
        guard !playerOpen, session?.showsEngine == true, .now - requestsAsked >= gap else { return }
        await refreshServerFacts()
        await seerr.proveOwn()
    }

    /// The account the core is asked about its server with. Stored as Jellyfin before the Engine was told apart: the core knows
    /// facts of an Engine account only.
    private var factsAccount: CoreAccount? {
        guard var account = coreAccount else { return nil }
        if session?.showsEngine == true { account.serverKind = .swiftly }
        return account
    }

    /// Whether requests work at the server in front; `nil` (no core account) reads as every server but an Engine does.
    private func takeRequests(_ facts: SwiftlyCore.ServerFacts?) {
        guard let facts else { seerr.setRequestsEnabled(true); return }
        var on = facts.requestsEnabled
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyTestRequestsOff") { on = false }
        #endif
        seerr.setRequestsEnabled(on, saidBy: facts.requestsKnown && session?.showsEngine == true ? session?.serverURL : nil)
    }

    /// Checks whether the server answers and updates name and version.
    func connectionCheck() async -> String {
        guard let client else { return String(localized: "Nicht angemeldet.") }
        do {
            let info = try await client.publicSystemInfo()
            // Switched to another server in the meantime: do not overwrite its name with
            // the one from before.
            guard self.client === client else { return String(localized: "Nicht angemeldet.") }
            serverName = info.serverName ?? serverName
            serverVersion = info.version ?? serverVersion
            // An Engine answers the public info as "Jellyfin Server 10.x": its own name and version come from the core's check.
            // An account stored as Jellyfin may be an Engine's from before the two were told apart: the same check finds out.
            if let s = session, s.isEngine || s.kind == .jellyfin, let own = await AccountsHost.shared.check(address: s.serverURL),
               self.client === client {
                if !s.isEngine { EngineMark.set(s.serverURL, engine: own.kind == .swiftly) }
                if own.kind == .swiftly {
                    serverName = own.name ?? serverName
                    serverVersion = own.version ?? serverVersion
                }
            }
            if let name = serverName, let url = session?.serverURL { ServerNameCache.store(name, for: url) }
            #if DEBUG
            // `-SwiftlyServerName <text>`: the profile header with a worst-case server name (never stored above).
            let launch = ProcessInfo.processInfo.arguments
            if let i = launch.firstIndex(of: "-SwiftlyServerName"), launch.indices.contains(i + 1) { serverName = launch[i + 1] }
            #endif
            // **Here and not in a timer of its own.** This is the one point where it is
            // proven that the server answers, and the check runs after every connect,
            // sign-in and account switch anyway. A second timer alongside would guess.
            await pendingSubmit()
            await refreshServerFacts()
            return String(localized: "Erreichbar — \(session?.serverKindName ?? ServerKind.jellyfin.displayName) \(serverVersion ?? "?")")
        } catch {
            return readable(error)
        }
    }

    /// **"Check connection" for the button**, with a deadline.
    ///
    /// The check itself can take longer than the request: after the response the
    /// queued reports are sent, and they hang on the same network. Until then
    /// "One moment..." stood next to a disabled button with no end in sight. After
    /// `deadline` there is an answer and the button is free again; the check may finish
    /// in the background.
    func connectionCheck(deadline: Duration) async -> String {
        @MainActor final class InTimes { var done = false }
        let inTimes = InTimes()
        return await withCheckedContinuation { continuation in
            Task { @MainActor in
                let answer = await self.connectionCheck()
                guard !inTimes.done else { return }
                inTimes.done = true
                continuation.resume(returning: answer)
            }
            Task { @MainActor in
                try? await Task.sleep(for: deadline)
                guard !inTimes.done else { return }
                inTimes.done = true
                continuation.resume(returning: String(localized: "Der Server hat nicht geantwortet."))
            }
        }
    }

    /// Writes and reads a test value at launch. If that fails, the session is lost
    /// too; then the reason is in the log instead of wondering why you keep having to
    /// sign in again.
    nonisolated private static func keychainSelfIt() {
        // Deliberately left in place: this makes it measurable whether entries
        // survive a reinstall, which is exactly the question.
        if let alt = Keychain.load(key: "dauertest"),
           let text = String(data: alt, encoding: .utf8) {
            Self.log.info("Keychain: Eintrag überlebt seit \(text, privacy: .public)")
        } else {
            let stamp = ISO8601DateFormatter().string(from: Date())
            do {
                try Keychain.save(Data(stamp.utf8), key: "dauertest")
                Self.log.info("Keychain: kein alter Eintrag, neu angelegt um \(stamp, privacy: .public)")
            } catch {
                Self.log.error("Keychain: Schreiben fehlgeschlagen — \(String(describing: error), privacy: .public)")
            }
        }
        Self.log.info("Keychain: Sitzung vorhanden = \(Keychain.load(key: sessionKey) != nil, privacy: .public)")
    }

    // MARK: - Verbinden

    /// Which address check is currently valid; see ``Pruefstand``.
    @ObservationIgnored private var checkState = CheckState()
    @ObservationIgnored private var checkTask: Task<Void, Never>?
    /// The check that led to `client`, when the server answered from another address; for the sign-in after it.
    @ObservationIgnored private(set) var clientFrom: SwiftlyCore.SignInFrom?

    /// **Starts the check of a typed address**, from the button as well as the
    /// keyboard's send key.
    ///
    /// If one is already running, it stays with it: the button is then disabled, the
    /// keyboard was not, and its second send started a second check alongside the
    /// first. Whoever changes the address cancels the running one via
    /// ``addressChanged(_:)`` before sending again.
    func connectStart(_ raw: String, headers: [OwnHeader] = []) {
        guard checkState.ongoing == nil else { return }
        let mark = checkState.begin(raw)
        checkTask = Task { await connect(to: raw, headers: headers, mark: mark) }
    }

    /// The address was changed during the check: cancel the check and release the
    /// form. Its response no longer arrives.
    ///
    /// If the field still shows the checked address, the check stays: "Last
    /// connected" sets the field and starts in the same step, and the field's change
    /// notification only arrives afterwards.
    func addressChanged(_ address: String) {
        guard let ongoing = checkState.ongoing, ongoing.address != address else { return }
        checkTask?.cancel()
        checkTask = nil
        checkState.discard()
        if phase == .connecting { phase = .disconnected }
        errorMessage = nil
    }

    /// `headers` come from "Advanced" on the sign-in page; empty for almost
    /// everyone, and then what is already stored for this address remains.
    ///
    /// **Every assignment after an `await` first asks the token.** A check that has
    /// been superseded touches neither phase nor message; otherwise its late error
    /// would reset the app to the address form although the next check had long led
    /// to sign-in.
    private func connect(to raw: String, headers: [OwnHeader], mark: CheckMark) async {
        defer { checkState.complete(mark) }
        errorMessage = nil
        phase = .connecting

        guard let url = Self.normalizeServerURL(raw) else {
            errorMessage = String(localized: "Die Adresse konnte nicht gelesen werden.")
            phase = .disconnected
            return
        }

        // **The core probes** (`AccountsHost.linkUp`): as guessed, then, only for an address typed
        // without a scheme and only after a failure that a second attempt can fix, the other way
        // around. What it throws is the reason of the **first** attempt.
        //
        // The own headers go down for both candidate addresses first (the HTTP client reads this table)
        // and are taken back from the one that did not answer.
        // Which addresses those are is the core's answer too (`TypedAddress`), never a guess made here.
        let candidates = TypedAddress.candidates(raw)
        let typed = CheckHeaders(headers, for: candidates)
        do {
            let found = try await AccountsHost.shared.linkUp(raw)
            let answered = URL(string: found.adresse) ?? url
            guard checkState.applies(mark) else { typed.undo(); return }
            guard let c = Self.makeServer(baseURL: answered) else { typed.undo(); phase = .disconnected; return }
            // It answers under another name: nobody has agreed to that yet, so there is no sign-in here.
            if found.moved?.ask == true {
                typed.undo()
                errorMessage = String(localized: "Unter dieser Adresse antwortet kein Server.")
                phase = .disconnected
                return
            }
            // Store only now: for an address where nothing answers, nothing is left in the keychain.
            if let keep = typed.settled(at: answered, moved: found.moved) { ownHeadersSafe(keep, for: answered) }
            let name = found.name.isEmpty ? (answered.host() ?? "Server") : found.name
            client = c
            clientFrom = typed.signInFrom(found.moved)
            serverName = name
            serverVersion = found.version.isEmpty ? nil : found.version
            phase = .needsLogin(serverName: name, version: found.version.isEmpty ? "?" : found.version)
            serverRemember(address: answered.host() ?? answered.absoluteString,
                           name: name, version: found.version.isEmpty ? "?" : found.version)
            errorMessage = nil
        } catch {
            typed.undo()
            guard checkState.applies(mark) else { return }
            if let ask = error as? InsecureAsk {
                insecureAsk = ask
                insecureRetry = (raw, headers)
                phase = .disconnected
                return
            }
            errorMessage = readable(error)
            phase = .disconnected
        }
    }

    /// The answer to the `InsecureServer` question: allow checks the address again (now over http), decline goes
    /// back to the address step with the first reason.
    func insecureAnswer(_ allow: Bool) {
        guard let ask = insecureAsk else { return }
        insecureAsk = nil
        let retry = insecureRetry
        insecureRetry = nil
        AccountsHost.shared.insecureAnswer(address: ask.adresse, allow: allow)
        if allow, let retry {
            connectStart(retry.raw, headers: retry.headers)
        } else {
            errorMessage = ask.fehler.isEmpty ? nil : ask.fehler
        }
    }

    /// **Every client is built here**, through the package's factory, so the app never names
    /// a server class. `nil` for a kind without a backend (none of them reaches this yet).
    static func makeServer(kind: ServerKind = .jellyfin, baseURL: URL) -> (any MediaServer)? {
        MediaServerFactory.make(kind: kind, baseURL: baseURL, deviceID: deviceID, deviceName: deviceName)
    }

    static func makeServer(session: Session) -> (any MediaServer)? {
        // A Plex server that moved to another address is looked up again by the core (`AccountsHost`).
        MediaServerFactory.make(
            session: session, deviceID: deviceID, deviceName: deviceName, plexResolver: AccountsHost.plexResolver,
            plexGate: AccountsHost.plexGate)
    }

    /// What happens the same way after every successful sign-in, whether by
    /// password or Quick Connect.
    ///
    /// **The core signed in and saved the account** (`AccountsHost`); `stored` is what it left in the
    /// Keychain, read back the way a launch reads it. Returns whether it was an **account switch**;
    /// then this function has already cleaned up and reloaded, and the caller must not load again.
    ///
    /// The client is built from the stored session, as at a launch. It is adopted only here, **after**
    /// the bundle, so `client.didSet` reaches downloads with the right account, and the group is
    /// still left with the previous account's identity.
    @discardableResult
    private func sessionAdopt(stored: ServerBundles) -> Bool {
        // **The rule lives in the core**: the same server means add and switch, another one means start
        // from scratch. Both versions (this one and GTK) had derived it themselves, and all cleanup
        // hangs on this answer.
        let wasSignedIn = !bundles.kinds.isEmpty
        bundles = stored
        if let s = session, let newer = Self.makeServer(session: s) { client = newer }
        phase = .ready
        // **If the app was already signed in, this is an account switch.** The client
        // is already the new account's; everything else is missing. Without cleanup,
        // libraries and home page stay on the previous account, and queried with the
        // new identity the server does not return them. That is how "Sign-in rejected"
        // came about after a second account was added.
        if wasSignedIn { afterSwitch() }
        // Name and version are otherwise only available after a fresh connection;
        // settings then showed "Server · ?".
        Task { _ = await connectionCheck() }
        return wasSignedIn
    }

    /// What the core has just saved: the stored accounts and the one in use. `nil` with the old
    /// message when the Keychain does not hold it (the write was read back, as `saveBundle` did).
    private func storedAccounts() -> (bundles: ServerBundles, session: Session)? {
        let stored: ServerBundles
        if let all = try? readBundles() { stored = all } else {
            // An older entry cannot be read, but the new account is saved, next to it or in its own kind (F-15).
            let some = Self.readableBundles()
            let isNew = some.active?.activeOne.accountKey == AccountsHost.shared.activeAccountKey
            stored = isNew ? some : ServerBundles()
        }
        #if DEBUG
        // Proof only: the first read-back fails, so the flow's "could not save" step shows (the retry then succeeds).
        let blind = Self.proofAdoptFailOnce()
        #else
        let blind = false
        #endif
        guard !blind, let s = stored.active?.activeOne,
              Self.readable(key: stored.activeKind.bundleStorageKey) != nil else {
            Self.log.error("Keychain: Sitzung geschrieben, aber nicht lesbar (Konto \(stored.active?.activeOne == nil ? "fehlt" : "da", privacy: .public), Schlüssel \(stored.activeKind.bundleStorageKey, privacy: .public))")
            errorMessage = String(localized: "Deine Anmeldung ließ sich nicht speichern. Beim nächsten Start musst du dich neu anmelden.")
            return nil
        }
        Self.log.info("Keychain: Sitzung gesichert")
        return (stored, s)
    }

    #if DEBUG
    nonisolated(unsafe) private static var adoptFailUsed = false
    /// `-SwiftlyProofAdoptFailOnce`: true for the first call only.
    private static func proofAdoptFailOnce() -> Bool {
        guard ProcessInfo.processInfo.arguments.contains("-SwiftlyProofAdoptFailOnce"), !adoptFailUsed else { return false }
        adoptFailUsed = true
        return true
    }
    #endif

    /// The core signed in at the server this client talks to (name and password): shows the sign-in
    /// transition and adopts the account. `false` when the stored account could not be read back (nothing was adopted).
    @discardableResult
    func adoptSignedIn() -> Bool {
        guard let (stored, s) = storedAccounts() else { return false }
        holdHelloOverStart()
        // **Do not load additionally if it was a switch.** Then `sessionAdopt`
        // already cleans up and triggers the reload; a second run alongside races the
        // first, and whoever loses writes something half-finished.
        signInTransition(s) { [self] in
            if !sessionAdopt(stored: stored) { Task { await loadViews() } }
        }
        return true
    }

    /// The first sign-in's hand-over: the sign-in flow's last page stays over Start while Start builds its first frame
    /// (`RootView`), so the screen never shows empty ground between them.
    private(set) var handOverHold = false
    private func holdHelloOverStart() {
        guard phase == .disconnected || phase == .connecting else { return }
        handOverHold = true
        Task {
            try? await Task.sleep(for: .milliseconds(900))
            handOverHold = false
        }
    }

    /// A new account of any kind (Emby, Plex) that the core saved: the first one starts the app,
    /// a further one switches to it.
    func accountAdded() {
        guard let (stored, s) = storedAccounts() else { return }
        let first = session == nil
        if first { holdHelloOverStart() }
        signInTransition(s) { [self] in
            if first { sessionAdopt(stored: stored) } else { serverRecord(stored: stored) }
        }
    }

    /// What must be redone after every account switch, besides the client
    /// itself.
    private func afterSwitch() {
        // **Libraries are replaced, not cleared first.**
        //
        // This used to be `views = []`. It is the same mistake that already cost the
        // thumbnails, in another place: between clearing and the server's response the
        // sidebar stands empty and then rebuilds, which looks like a twitch of the
        // library list on the desktop and a jump on the phone.
        //
        // What remains belongs to the previous account for a fraction of a second. That
        // is tolerable: library IDs are valid server-wide, and `loadViews` replaces
        // them in one step once the response is in.
        //
        // **The trigger must come from here.** `HomeModel` only fetches
        // libraries if there are none; without clearing it would never reload, and the
        // previous account's list would stay.
        Task { await loadViews() }
        errorMessage = nil
        collectionTitleCache.removeAll()
        // The replacement for the header image hangs on the next episode, which is
        // different per account.
        headerImageFallback.removeAll()
        headerImageSearches.removeAll()
        accountSwitch += 1
        #if os(tvOS)
        Shelf.shared.wipe()
        #endif
        // **The remote control belongs here, which is not obvious.** Otherwise it is
        // started only when the main view appears, but that stays put on a switch, and
        // the device would keep reporting to the server with the previous account's
        // identity.
        remoteControlNewStart()
    }

    func login(username: String, password: String) async {
        guard let current = client else { return }
        isWorking = true
        defer { isWorking = false }
        errorMessage = nil
        do {
            try await AccountsHost.shared.signIn(
                address: current.baseURL, kind: current.kind, user: username, password: password, from: clientFrom)
            // **Do not additionally load if it was a switch**, same reasoning as for
            // Quick Connect: `sessionAdopt` cleans up itself and triggers the reload,
            // and a second run alongside races with the first.
            adoptSignedIn()
        } catch {
            errorMessage = readable(error)
        }
    }

    /// Quick Connect: authorize a code shown on another device.
    // MARK: - Additional server

    /// The server being added. **The running session stays as it is**:
    /// `connect(to:)` puts the whole app on the sign-in screen, and someone adding a
    /// second server in the middle should not land there and have to find their way
    /// back after cancelling. Only when sign-in works does the server join the
    /// bundle.
    @ObservationIgnored private var onboarding: (any MediaServer)?
    @ObservationIgnored private var onboardingName: String?
    @ObservationIgnored private(set) var onboardingFrom: SwiftlyCore.SignInFrom?
    /// The server being added, for the Quick Connect wait.
    var onboardingServer: (any MediaServer)? { onboarding }

    /// Checks an address and keeps the server ready: name and version, or `nil`
    /// with the reason in `errorMessage`.
    func serverCheck(_ raw: String, headers: [OwnHeader] = []) async -> (name: String, version: String)? {
        errorMessage = nil
        // **The core probes** (`AccountsHost.onboardingConnect`), exactly like `connect(to:)`: it picks the
        // scheme, tries the other one only where that is allowed, and asks (`InsecureServer`) before anything
        // goes over plain http to a server outside the local network. Nothing is probed from here (u7-2b).
        let candidates = TypedAddress.candidates(raw)
        guard let url = candidates.first else {
            errorMessage = String(localized: "Die Adresse konnte nicht gelesen werden.")
            return nil
        }
        // The own headers go down for both candidate addresses first (the HTTP client reads this table)
        // and are taken back from the one that did not answer.
        let typed = CheckHeaders(headers, for: candidates)
        var asked = false
        while true {
            do {
                let found = try await AccountsHost.shared.onboardingConnect(raw)
                let answered = URL(string: found.adresse) ?? url
                // Under another name nobody has agreed to it yet: no sign-in there.
                guard found.moved?.ask != true, let c = Self.makeServer(baseURL: answered) else {
                    typed.undo()
                    errorMessage = String(localized: "Unter dieser Adresse antwortet kein Server.")
                    return nil
                }
                // Store only now: for an address where nothing answers, nothing is left in the keychain.
                if let keep = typed.settled(at: answered, moved: found.moved) { ownHeadersSafe(keep, for: answered) }
                onboarding = c
                onboardingFrom = typed.signInFrom(found.moved)
                let name = found.name.isEmpty ? (answered.host() ?? String(localized: "Server")) : found.name
                onboardingName = name
                return (name, found.version.isEmpty ? "?" : found.version)
            } catch let ask as InsecureAsk {
                // One question per check: after "connect anyway" the core has the answer and tries http.
                guard !asked, await onboardingInsecureAsked(ask) else {
                    typed.undo()
                    errorMessage = ask.fehler.isEmpty ? nil : ask.fehler
                    return nil
                }
                asked = true
            } catch {
                typed.undo()
                errorMessage = readable(error)
                return nil
            }
        }
    }

    /// Shows the core's `InsecureServer` question on the add-server page and waits for the answer.
    private func onboardingInsecureAsked(_ ask: InsecureAsk) async -> Bool {
        onboardingInsecureWaiter?.resume(returning: false)
        return await withCheckedContinuation { waiter in
            onboardingInsecureWaiter = waiter
            onboardingInsecureAsk = ask
        }
    }

    /// The answer on the add-server page; the core remembers "connect anyway" for that server on this device.
    func onboardingInsecureAnswer(_ allow: Bool) {
        guard let ask = onboardingInsecureAsk else { return }
        onboardingInsecureAsk = nil
        AccountsHost.shared.insecureAnswer(address: ask.adresse, allow: allow)
        onboardingInsecureWaiter?.resume(returning: allow)
        onboardingInsecureWaiter = nil
    }

    /// Signs in on the held server and adds it to the bundle. The app switches
    /// there, as when switching to another account.
    func signInAtNewServer(user: String, password: String) async -> Bool {
        guard let onboarding else { return false }
        isWorking = true
        defer { isWorking = false }
        errorMessage = nil
        do {
            try await AccountsHost.shared.signIn(
                address: onboarding.baseURL, kind: onboarding.kind, user: user, password: password, from: onboardingFrom)
            guard let (stored, _) = storedAccounts() else { return false }
            serverRecord(stored: stored)
            return true
        } catch {
            errorMessage = readable(error)
            return false
        }
    }

    // **Quick Connect on the new server**: the same flow as the first sign-in
    // (`QuickConnectModel`), but with the held server instead of the one the app is
    // currently connected to.

    func quickConnectStartAtNewServer() async throws -> LoginCode {
        guard let onboarding, onboarding is any QuickSignIn else { throw JellyfinError.notAuthenticated }
        return try await AccountsHost.shared.quickStart(address: onboarding.baseURL)
    }

    /// The core signed in when the code was approved (`quickConnectWait`): takes the account over.
    func signInWithQuickConnectAtNewServer(_ preGait: LoginCode) async -> Bool {
        guard let (stored, _) = storedAccounts() else { return false }
        errorMessage = nil
        serverRecord(stored: stored)
        return true
    }

    /// The one completion for both paths: the account is saved, switch.
    private func serverRecord(stored: ServerBundles) {
        bundles = stored
        onboarding = nil
        newConnect()
        if let onboardingName { serverName = onboardingName }
    }

    func serverOnboardingCancel() {
        onboarding = nil
        onboardingName = nil
        errorMessage = nil
    }

    func quickConnectShare(code: String) async throws {
        guard let client = client as? any QuickSignIn else { throw JellyfinError.notAuthenticated }
        try await client.quickConnectShare(code: code)
    }

    // MARK: Remote control

    /// The open socket connection over which commands arrive from the server.
    @ObservationIgnored private var far: RemoteControl?
    @ObservationIgnored private var syncPlayPump: Task<Void, Never>?
    /// **Start and stop run in sequence, never side by side.**
    ///
    /// They are triggered from several places: the main view on appearing and
    /// disappearing, `signOut`, and the account switch. Each trigger was a task of
    /// its own, and between their `await`s they could overtake each other: one start
    /// saw `far == nil`, a second also, and two connections stood; or a stop ran
    /// before the previous account's start finished, and its connection stayed open.
    /// Each step now waits for the previous.
    @ObservationIgnored private var remoteChain: Task<Void, Never>?

    /// Appends a step to the chain and returns it.
    private func remoteInRails(_ step: @escaping @MainActor () async -> Void) -> Task<Void, Never> {
        let before = remoteChain
        let task = Task { @MainActor in
            await before?.value
            await step()
        }
        remoteChain = task
        return task
    }
    /// Set by the player while it is on screen.
    @ObservationIgnored var remoteCommand: ((RemoteCommand) -> Void)?
    /// **Who is taking over right now.** Arrives as a hint shortly before the stop
    /// (``JellyfinClient/handoffHint(an:geraet:)``). The player reads it at the
    /// stop: with a fresh hint the picture leaves as a card and flies out; without,
    /// it was a stop from the dashboard, and it closes as usual. The name appears
    /// only in the log.
    @ObservationIgnored var handoffTarget: (name: String, time: Date)?

    /// **A title another client sent here** (dashboard, web client), see
    /// ``PlayRequest/received(_:model:play:)``.
    ///
    /// Observed, unlike ``remoteCommand``: no player is open when it arrives, so
    /// whoever can open one (`MainView`) has to notice it. Wrapped with an id so the
    /// same title sent twice in a row arrives twice.
    var playArrival: PlayArrival?

    struct PlayArrival: Identifiable {
        let id = UUID()
        let order: PlayOrder
    }

    /// **A library page asked for by a row heading on the home page** (``StartRail/libraryJump``).
    ///
    /// The main view switches to the area, the open library page takes the order. The order
    /// is stored right here as well: a page that was never opened reads it when it is built,
    /// and only an open page needs to hear about it. Wrapped with an id so the same heading
    /// tapped twice arrives twice.
    var libraryJump: LibraryJumpRequest?

    struct LibraryJumpRequest: Identifiable, Equatable {
        let id = UUID()
        let jump: LibraryJump
    }

    func openLibrary(_ jump: LibraryJump) {
        LibraryModel.remember(jump.sorting, for: jump.art)
        libraryJump = LibraryJumpRequest(jump: jump)
    }

    /// The tracks that are playing, for handing the title over to another device.
    var playingTracks: TrackIndices { runningTracks }

    /// The name of the taking-over device if the last hint is fresh, and only
    /// once: the hint applies to exactly this stop.
    func handoffTargetTake() -> String? {
        guard let target = handoffTarget else { return nil }
        handoffTarget = nil
        return Takeover.isHandoff(hintPre: Date().timeIntervalSince(target.time)) ? target.name : nil
    }

    /// Report capabilities and listen.
    ///
    /// Both are needed for the dashboard to control the session: without the report
    /// its buttons stay gray, without the socket the commands never arrive.
    func remoteControlStart() async {
        await remoteInRails { [weak self] in await self?.remoteStart() }.value
    }

    func remoteControlEnd() async {
        await remoteInRails { [weak self] in await self?.remoteEnd() }.value
    }

    /// After an account switch: close the previous account's connection and open
    /// the new one, as **one** step so nothing interleaves.
    private func remoteControlNewStart() {
        _ = remoteInRails { [weak self] in
            await self?.remoteEnd()
            await self?.remoteStart()
        }
    }

    private func remoteStart() async {
        guard let client = remoteServer, far == nil else { return }
        do {
            try await client.reportCapabilities(connected: swiftlyConnect)
        } catch {
            AppLog.writeOut("[Uebernahme] Faehigkeiten nicht gemeldet: \(error)")
            Self.log.warning("Fähigkeiten nicht gemeldet: \(error.localizedDescription)")
        }
        guard let controls = try? await client.remoteControl() else { return }
        // Switched or signed out in the meantime: this connection belongs to an
        // account that no longer applies.
        guard self.client === client else {
            await controls.finish()
            return
        }
        far = controls
        // Jellyfin may unicast GroupJoined to just one socket per device (#106).
        // Install the consumer before start and resolve the current controller on
        // delivery: the view and remote tasks can start in either order.
        if client.capabilities.contains(.syncPlay) {
            let events = await controls.syncPlayEvents()
            syncPlayPump = Task { @MainActor [weak self, weak controls] in
                for await event in events {
                    guard !Task.isCancelled, let controls, self?.far === controls,
                          self?.client === client else { return }
                    guard let controller = SharedModel.shared.controller else { continue }
                    switch event {
                    case .message(let text): controller.feed(text)
                    case .connectionLost: controller.linkLost()
                    case .connectionAgain: controller.linkAgain()
                    }
                }
            }
        }
        // Another device marked a title seen, a film was added: the lists that are loaded already ask again (the core's own rule
        // for all devices). For the account of this connection only, also when the message comes during a switch.
        if let account = AppCore.shared.account(session) {
            let core = AppCore.shared.raw
            await controls.libraryHear { core.cacheEvent(account: account, message: $0) }
            // After a real outage of the connection nobody can say what was missed.
            await controls.missedHear { core.cacheListsChanged(account: account) }
        }
        await controls.handoffHear { [weak self] name in
            Task { @MainActor in
                self?.handoffTarget = (name, Date())
                AppLog.writeOut("[Uebergabe] Hinweis: übernimmt \(name)")
            }
        }
        await controls.playHear { [weak self] order in
            Task { @MainActor in
                // **Not while watching together:** the group owns the player and the
                // title; a stray "Play" would pull this device out of it unnoticed.
                guard SharedModel.shared.group == nil else {
                    AppLog.writeOut("[Abspielen auf] Auftrag ignoriert: Gruppe aktiv (\(order.itemID ?? "?"))")
                    return
                }
                self?.playArrival = PlayArrival(order: order)
            }
        }
        await controls.start { [weak self] command in
            Task { @MainActor in
                // What the command triggers is reported: pause and resume via
                // `runStateReported`, seeks via `jumpReported`. A separate report after
                // 400 ms from `PlayState` used to be here; after an episode change it went to
                // the old episode with the new position.
                self?.remoteCommand?(command)
            }
        }
    }

    private func remoteEnd() async {
        syncPlayPump?.cancel()
        syncPlayPump = nil
        let old = far
        far = nil
        await old?.finish()
    }

    /// Libraries from the home page store, only while none from the server are
    /// there yet. `loadViews()` replaces them.
    func librariesPreOff(_ preOff: [Item]) {
        if views.isEmpty { views = preOff }
    }

    /// What the last failed `loadViews` put into `errorMessage`.
    @ObservationIgnored private var viewsError: String?

    func loadViews() async {
        guard let client else { return }
        // **Applies only to the account that was asked about.** The cold-start store
        // triggers loading before anyone can switch accounts; if the previous account's
        // response arrived after the new one's, its libraries and download rights stood
        // under the new account.
        let account = accountSwitch
        func applies() -> Bool { account == accountSwitch && self.client === client }
        isWorking = true
        defer { isWorking = false }
        if views.isEmpty { viewsLoad = .loading }
        // On the side and without an error message: if nothing comes, it stays as it
        // was.
        // The server page's row on Profile is complete in its first frame: the administrator answer is asked now.
        Task { [session] in await ServerAdminAccess.shared.resolve(session) }
        Task {
            let guidelines = await client.accountDefaults()
            guard applies() else { return }
            nextAutomaticAccount = guidelines?.nextEpisodeAutomatic
            // Without an answer `.unknown`, hence allowed: a network error takes
            // nothing away from anyone. The hard barrier is held by
            // `JellyfinClient.downloadURL` anyway, which remembers the last known state.
            downloadPermission = guidelines?.downloadPermission ?? .unknown
            // Without an answer: allowed, so the quality choice stays in the player.
            convertAllowed = guidelines?.convertAllowed ?? true
            downloadQualitySelectable = guidelines?.downloadQualitySelectable ?? true
            AppLog.writeOut("[Konto] Nächste Folge automatisch: \(String(describing: nextAutomaticAccount)), Downloads: \(downloadPermission.rawValue)")
        }
        do {
            let new = try await client.userViews()
            guard applies() else { return }
            views = new
            viewsLoad = .ready
            // The answer is there: what the failed try before it said no longer holds (F-367).
            if errorMessage != nil, errorMessage == viewsError { errorMessage = nil }
            viewsError = nil
        } catch {
            guard applies() else { return }
            if views.isEmpty { viewsLoad = .failed }
            // An ask the app itself broke off says nothing about the server: the raw system sentence stood over the start page (F-396).
            guard !Self.brokenOff(error) else { return }
            // A server that does not answer is what every page says itself ("Server ist abgetaucht"); on the Apple TV the same
            // thing stood beside it a second time, in other words (F-396).
            if case JellyfinError.network = error { return }
            viewsError = readable(error)
            errorMessage = viewsError
        }
    }

    /// Whether the app ended this request itself, so there is nothing to tell.
    private static func brokenOff(_ error: any Error) -> Bool {
        if error is CancellationError { return true }
        if case let JellyfinError.network(code) = error { return code == NSURLErrorCancelled }
        let ns = error as NSError
        return ns.domain == NSURLErrorDomain && ns.code == NSURLErrorCancelled
    }

    /// Fetch a title fresh, mainly for the playback position.
    func item(id: String) async -> Item? {
        guard let client else { return nil }
        return try? await client.item(id: id)
    }

    /// What "Abspielen" starts on a series' card: the next episode up, else the first one (the series page's main button
    /// resolves the same way). `nil` when the server has none.
    func episodeToPlay(series: Item) async -> Item? {
        guard let client else { return nil }
        if let next = try? await client.nextEpisodeSeries(seriesID: series.id) { return next }
        return try? await client.episodes(seriesID: series.id).first
    }

    /// Everything that can play as this title's trailer, in the order to try it
    /// (``TrailerChoice``). `canOpenWeb: false` on screens without a browser.
    func trailerCandidates(for item: Item, canOpenWeb: Bool) async -> [TrailerCandidate] {
        guard let client else { return [] }
        return await client.trailerCandidates(for: item, canOpenWeb: canOpenWeb)
    }

    /// Triggers the metadata refresh. The server continues in the background
    /// afterwards; the response only means "accepted".
    func metadataRefresh(_ item: Item) async -> String {
        guard let client else { return String(localized: "Nicht angemeldet.") }
        do {
            try await client.metadataRefresh(item.id)
            return String(localized: "Der Server liest die Metadaten neu ein.")
        } catch {
            return readable(error)
        }
    }

    /// **`nil` means disturbed, `[]` means really nothing similar.**
    ///
    /// This used to be `(try? ...) ?? []`. A cancelled fetch then looked the same as
    /// a title without related items: the series page said "Nothing similar found"
    /// although it never reached the server. It is the same lie that had been fixed
    /// for search on its own; here it is gone at the root.
    func similar(_ item: Item) async -> [Item]? {
        guard let client else { return nil }
        return try? await client.similar(itemID: item.id, toward: item)
    }

    /// **`nil` means disturbed, `[]` means no extras.** See `similar`.
    func extras(_ item: Item) async -> [Item]? {
        guard let client else { return nil }
        return try? await client.extras(itemID: item.id)
    }

    /// **`nil` means disturbed, `[]` means nothing found.**
    ///
    /// This used to be `(try? ...) ?? []`, which turned every network error into an
    /// empty result list: search then said "Nothing on your server for this" although
    /// it never reached the server. An app that claims during network problems that
    /// the collection is empty loses trust faster than polish gains it.
    func search(_ term: String) async -> [Item]? {
        guard let client, term.count >= 2 else { return [] }
        return try? await client.search(term)
    }

    // MARK: - People and genres

    /// What the server has of a person: movies and series, newest first.
    ///
    /// **The rule lives in the package** (`JellyfinClient.title(person:)`), not
    /// here. It used to sit here and so did not reach Linux and Windows, which depend
    /// only on the package. There it now has tests too.
    /// **`nil` means disturbed, `[]` means: nothing by this person is stored.**
    func title(person id: String) async -> [Item]? {
        guard let client else { return nil }
        return await client.title(person: id)
    }

    /// Titles of a genre, most recently added first. `nil` if the server did not
    /// answer; then a row stays as it was.
    /// **The rule lives in the package** (`JellyfinClient.title(genre:)`) so Linux
    /// and Windows reach it.
    func title(genre: String, limit: Int = 24) async -> [Item]? {
        guard let client else { return nil }
        // The checked call, so a failure keeps its cause for the error page (r12-r8): the plain one swallowed it.
        do {
            return try await client.titleWithNumberChecked(genre: genre, limit: limit, startIndex: 0).items
        } catch {
            lastTrouble = Trouble(error: error)
            return nil
        }
    }

    /// One page of a genre **with the server's total count**, for the count badge
    /// and paging. `nil` means the server did not answer.
    func titleWithNumber(genre: String, limit: Int = AppModel.pagesSize,
                      startIndex: Int = 0) async -> (items: [Item], total: Int)? {
        guard let client else { return nil }
        do {
            return try await client.titleWithNumberChecked(genre: genre, limit: limit, startIndex: startIndex)
        } catch {
            lastTrouble = Trouble(error: error)
            return nil
        }
    }

    /// One page of the filmography with the server's total count.
    func titleWithNumber(person id: String, limit: Int = AppModel.pagesSize,
                      startIndex: Int = 0) async -> (items: [Item], total: Int)? {
        guard let client else { return nil }
        return await client.titleWithNumber(person: id, limit: limit, startIndex: startIndex)
    }

    /// **`nil` means disturbed, `[]` means: the server knows no genres.**
    ///
    /// The genre picker in settings stood empty on every network error, as if the
    /// server had no genres rather than having been silent.
    /// What is available as a home row of its own: the account's libraries and its
    /// collections, minus what is already chosen. The picker lacks the collections
    /// until the directory is fetched; that is awaited here.
    func startSelection() async -> [Item] {
        await offeringLoad()
        let applies = offeringFor == offeringKey
        let collections = applies ? (collectionDirectory?.all.map(\.item) ?? []) : []
        return StartLibraries.pick(
            libraries: views.filter { StartLibraries.selectable($0) },
            collections: collections, selected: startLibraries)
    }

    func genres() async -> [String]? {
        guard let client else { return nil }
        return try? await client.genres()
    }

    // MARK: - Kopfbild

    /// What a page header shows when there is no backdrop: searched once, then
    /// remembered.
    private(set) var headerImageFallback: [String: URL] = [:]
    @ObservationIgnored private var headerImageSearches: Set<String> = []

    /// **Always some image for a page header.**
    ///
    /// First what is really landscape (`ImageSelection.header`). If missing, the search
    /// continues in the background: for a series the still of the episode you would
    /// watch next (the first one otherwise, since any other might spoil what you
    /// have not seen), for everything else the poster. Cropped to landscape it does
    /// not look perfect, but something is there. Previously a series without a
    /// backdrop had an empty header.
    ///
    /// Answers immediately with what is already known; if the replacement arrives
    /// later, the pages redraw by themselves, since the model is observable.
    /// The same header image at a given width (in pixels), for the download that
    /// puts it on the device at screen resolution.
    func headerImageURL(for item: Item, width: Int) -> URL? {
        guard let images else { return nil }
        return ImageSelection.header(item, addresses: images, width: width)
    }

    /// Logo URL for the `TitleMark`; `nil` if the server has none.
    func logoURL(for item: Item) -> URL? {
        guard let images else { return nil }
        return ImageSelection.logo(item, addresses: images)
    }

    func headerImageURL(for item: Item) -> URL? {
        guard let images else { return nil }
        if let url = ImageSelection.header(item, addresses: images, width: 1200) { return url }
        if let substitute = headerImageFallback[item.id] { return substitute }
        guard !headerImageSearches.contains(item.id) else { return nil }
        headerImageSearches.insert(item.id)
        let account = accountSwitch
        Task { [weak self] in
            guard let self else { return }
            let (url, disrupted) = await self.headerImageFallbackSearch(for: item)
            // The previous account's response does not belong in the new account's store
            // (which was cleared on switch).
            guard account == self.accountSwitch else { return }
            // **Release again after a network drop.** Otherwise the mark stayed set and
            // this page never searched again until restart. If the title simply has no
            // image, it stays set, otherwise every redraw would ask again.
            if disrupted { self.headerImageSearches.remove(item.id) }
            guard let url else { return }
            self.headerImageFallback[item.id] = url
        }
        return nil
    }

    /// Only what is really landscape, without the search for a replacement. For
    /// the person page, whose banner cycles through the backdrops of their titles: a
    /// poster cropped to landscape does not belong in the rotation.
    func landscapeImageReal(for item: Item) -> URL? {
        guard let images else { return nil }
        return ImageSelection.header(item, addresses: images, width: 1200)
    }

    /// `disrupted`: none of the queries got through, so another attempt is
    /// worthwhile.
    private func headerImageFallbackSearch(for item: Item) async -> (URL?, disrupted: Bool) {
        guard let images else { return (nil, false) }
        var episode: Item?
        var disrupted = false
        if item.type == "Series", let client {
            var failures = 0
            do { episode = try await client.nextEpisodeSeries(seriesID: item.id) } catch { failures += 1 }
            if episode == nil {
                do { episode = try await client.episodes(seriesID: item.id).first } catch { failures += 1 }
            }
            disrupted = failures == 2
        }
        // Which image applies is decided in the package, the same rule as on
        // Android.
        return (ImageSelection.headerWithFallback(item, episode: episode, addresses: images), disrupted)
    }

    /// The one place where image URLs are built.
    ///
    /// Previously five nearly identical blocks did that, and two of them did not
    /// attach the access token, which only worked as long as the server returns
    /// images when not signed in.
    /// External subtitle files of a plan, with full URL; the player attaches them on
    /// opening. For downloads, those that came along when downloading.
    func subtitleFiles(_ plan: PlaybackPlan) -> [SubtitleFile] {
        if plan.url.isFileURL {
            return DownloadManager.subtitle(to: plan.url, attribute: VLCPlayerView.subtitleRememberTimes)
        }
        guard let session else { return [] }
        let (server, key) = liveAddress(session)
        // **"Keep the file's style" off:** ASS and SSA come as the server's SRT so the
        // look applies (spec: subtitle look, section 3). Plex cannot do that for
        // embedded tracks, there the file's style always stays
        // (``fileStyleAdjustable``).
        if fileStyleAdjustable, !subtitleLook.keepFileStyle, let itemID = plan.itemID {
            return SubtitleFile.asPlainText(streams: plan.source?.mediaStreams ?? [],
                                            itemID: itemID, source: plan.mediaSourceID,
                                            server: server, key: key,
                                            keyName: EmbyPaths.tokenName(for: session.kind),
                                            attribute: VLCPlayerView.subtitleRememberTimes)
        }
        return SubtitleFile.from(streams: plan.source?.mediaStreams ?? [],
                                   server: server, key: key,
                                   keyName: EmbyPaths.tokenName(for: session.kind),
                                   attribute: VLCPlayerView.subtitleRememberTimes)
    }

    /// Whether the signed-in server can hand out ASS as SRT (Jellyfin, Emby). Plex
    /// cannot for tracks inside the file, so the switch is locked there.
    var fileStyleAdjustable: Bool { session?.kind != .plex }

    private var images: ImageAddress? {
        guard let session else { return nil }
        guard session.kind == .plex else {
            return ImageAddress(base: session.serverURL, token: session.accessToken, kind: session.kind)
        }
        let (server, key) = Self.address(of: inUse(session), pictures: true)
        return ImageAddress(base: server, token: key, kind: session.kind)
    }

    /// The address and token to build image and file URLs from. **A Plex client moves
    /// between addresses** (home network, relay) while the stored session keeps the one
    /// it started with, so those come from the client; for the others it is the session.
    func liveAddress(_ session: Session) -> (server: URL, token: String) {
        Self.address(of: inUse(session))
    }

    /// The kept pictures of Start for the launch picker's ground, with the sign-in of the account whose Start showed them. Without
    /// that account they stay as they are stored: what is on the device is found all the same.
    var startPictureURLs: [URL] {
        let kept = StartPictures()
        guard let account = accounts.first(where: { $0.accountKey == kept.owner }) else { return kept.addresses }
        let (server, token) = Self.address(of: account.accountKey == session?.accountKey ? inUse(account) : account, pictures: true)
        return kept.loadAddresses(on: server, token: token, kind: account.kind)
    }

    /// The account with the address its Plex client uses now.
    private func inUse(_ session: Session) -> Session {
        guard let plex = client as? PlexClient, session.kind == .plex, !plex.accessToken.isEmpty else { return session }
        return Session(accessToken: plex.accessToken, userID: session.userID, userName: session.userName,
                       serverURL: plex.baseURL, kind: .plex, plex: session.plex)
    }

    /// The address and token of an account. For Plex the core says them. While it is not decided where the server is asked, and
    /// for `pictures` on http always, the token is a stand-in: `HeldPicture` asks for the real address at the fetch, since a
    /// picture may load long after its address was built, in another network.
    static func address(of session: Session, pictures: Bool = false) -> (server: URL, token: String) {
        guard session.kind == .plex else { return (session.serverURL, session.accessToken) }
        let route = AppCore.shared.plexRoute(session)
        guard let now = pictures ? route?.pictureAddress() : route?.address(), let server = URL(string: now.uri)
        else { return (session.serverURL, "") }
        return (server, now.token)
    }

    /// A title's poster. **Without token**, since the caller does not always have
    /// one: Jellyfin returns the image anyway, and the token only serves the cache.
    /// 300 points tall: the row shows 96, and a poster that is loaded anyway should
    /// also be good enough on the iPad.
    func posterURL(itemID: String, mark: String? = nil) -> URL? {
        images?.construct(itemID: itemID, mark: mark, mass: .atMostHigh(300))
    }

    /// Portrait of a cast member.
    func personImage(_ person: Person, maxHeight: Int = 220) -> URL? {
        images?.construct(itemID: person.id, mark: person.primaryImageTag,
                      mass: .atMostHigh(maxHeight))
    }

    func setWatchlist(_ item: Item, an: Bool) async -> String? {
        guard let client else { return String(localized: "Nicht angemeldet.") }
        do {
            try await client.setWatchlist(itemID: item.id, an: an)
            watchlistChanged += 1
            return nil
        }
        catch { return readable(error) }
    }

    /// **the expendable-titles rule and the missing-title rule get their information here.**
    ///
    /// Both rules depend on something only the server knows: whether a title has been
    /// watched, and whether it still exists at all. What follows from that is in
    /// ``Downloadverwaltung/nachziehen(vorhanden:gesehen:)``.
    ///
    /// **Nothing happens without an answer, and that is the normal case.** Downloads
    /// are built for on the road; on the road no server answers. If a failure
    /// counted as an answer, every title would say "no longer on the server",
    /// exactly where the feature is needed. If a part fails, everything stays as it
    /// was.
    func downloadsCatchUp() async {
        guard let client, !downloads.entries.isEmpty else { return }
        // **Report first, then read.** Otherwise the list hears the state from before
        // the flight from the server, and the checkmark of the episode watched offline
        // would vanish until the report is through.
        await pendingSubmit()
        guard let (available, watchState) = await DownloadManager.serverAnswer(ids: downloads.entries.map(\.id), ask: { piece in
            try? await client.items(limit: piece.count, ids: piece).items
        }) else { return }
        downloads.follow(available: available, watchState: watchState)
        // What was watched offline and the server has not seen goes into the unsent stops (the core
        // decides and keeps the newer-wins rule), then out with the next pass.
        if let account = session?.storageAccount {
            let unreported = downloads.unreportedProgress(account: account, watchState: watchState)
            if let merged = PendingProgress.merged(unreportedJson: unreported,
                                                   into: core.store.get(key: "pending.reports")) {
                core.store.set(key: "pending.reports", value: merged)
                await pendingSubmit()
            }
        }
        downloads.sectionsCatchUp()
        await downloadImagesCatchUp()
    }

    /// The cover of every loaded title and of every loaded series, stored next to the files so the list has it offline.
    private func downloadImagesCatchUp() async {
        var seen = Set<String>()
        for entry in downloads.entries {
            let account = entry.account
            if let address = entry.art == .episode
                ? imageURL(for: entry.asItem, maxHeight: 220) : posterURL(itemID: entry.id),
               seen.insert(entry.id).inserted {
                await downloads.imageCatchUp(account: account, identifier: entry.id, from: address)
            }
            if let series = entry.seriesIdentifier, seen.insert(series).inserted, let address = posterURL(itemID: series) {
                await downloads.imageCatchUp(account: account, identifier: series, from: address)
            }
        }
    }

    @discardableResult
    func setWatched(_ item: Item, an: Bool) async -> String? {
        guard let client else { return String(localized: "Nicht angemeldet.") }
        do {
            try await client.setWatched(itemID: item.id, an: an)
            // **Here, not in the six views that call this.**
            //
            // The `SeriesCache` holds a series' episodes with watch state and does not
            // expire. The series page is assembled from it; the season view fetched fresh
            // and did not write back, so checking off a season and going back showed all
            // episodes open again. Having each view update individually would have meant the
            // seventh forgets it.
            //
            // For an episode and a season the series is affected, for a series itself.
            SeriesCache.shared.forget(item.seriesId ?? item.id)
            watchStateChanged += 1
            return nil
        } catch { return readable(error) }
    }

    /// Remove from "Continue Watching": position to zero, watched stays. Returns a
    /// readable reason if it fails.
    @discardableResult
    func fromContinueWatchingTake(_ item: Item) async -> String? {
        guard let client else { return String(localized: "Nicht angemeldet.") }
        do {
            try await client.pointBackSet(itemID: item.id)
            SeriesCache.shared.forget(item.seriesId ?? item.id)
            watchStateChanged += 1
            return nil
        } catch { return readable(error) }
    }

    /// **`nil` means disturbed, `[]` means: the series has no seasons.**
    ///
    /// A series without seasons really exists (freshly created, nothing scanned
    /// yet). A silent server is something else, and the series page must be able to
    /// tell them apart.
    func seasons(_ series: Item) async -> [Item]? {
        #if DEBUG
        if let stand = Self.snapshotSeries { return stand.seasons }
        #endif
        guard let client else { return nil }
        return try? await client.seasons(seriesID: series.id)
    }

    /// **`nil` means disturbed, `[]` means: the season has no episodes.**
    func episodes(series: String, season: String?) async -> [Item]? {
        #if DEBUG
        if let stand = Self.snapshotSeries { return stand.episodes }
        #endif
        guard let client else { return nil }
        return try? await client.episodes(seriesID: series, seasonID: season)
    }

    /// Where you are in this series, for the big button.
    /// **The rule lives in the package** (`JellyfinClient.stateInSeries(_:)`); it
    /// belongs to the next-episode rule and must give the same answer everywhere.
    func stateInSeries(_ series: Item) async -> Item? {
        guard let client else { return nil }
        return await client.stateInSeries(series.id)
    }

    /// Like `stateInSeries`, but a disturbance throws; `nil` means: no episodes.
    func stateInSeriesChecked(_ series: Item) async throws -> Item? {
        guard let client else { return nil }
        return try await client.stateInSeriesChecked(series.id)
    }

    /// The profile image from Jellyfin. If missing, the server answers 404 and the
    /// view falls back to the initial letter.
    /// **Always the same edge length, however large it is shown.**
    ///
    /// A size used to be an argument and callers used it: 120 in the header, 200 on
    /// the profile page, 240 in the account strip. Three sizes are **three URLs**,
    /// so three entries in the `ImageCache`, each fetched separately. That is why
    /// the profile image faded in anew every time the profile page opened, although
    /// the same face already stood in the bar above.
    ///
    /// 480 is the largest spot (240 points in the account strip, doubled for
    /// Retina). An avatar at that edge is a few kilobytes; fetched once it serves
    /// every spot, and `ImageCache` decodes it down to its own size anyway.
    static let userImageEdge = 480

    func userImageURL() -> URL? {
        guard let session else { return nil }
        // Plex keeps the picture's address from plex.tv in the session.
        if session.kind == .plex { return session.plex?.userImage }
        return images?.user(session.userID, border: Self.userImageEdge)
    }

    /// The same for a specific account, for the strip where several stand side by
    /// side and only one is active.
    /// **From the account's server, with its access**, not the currently active one.
    /// Since multiple servers exist, the app asked the wrong server for the others'
    /// images, and they vanished until you switched to them.
    /// **Who watched a title** for the "Gesehen von" row. `[]` when the switch is off, there is
    /// no plugin or nobody has watched; the first list that comes back marks the server as
    /// having the plugin, which is what makes the setting appear.
    func watchers(of item: Item) async -> [Watcher] {
        guard watchersShown, let client else { return [] }
        let key = serverKey
        guard let list = await client.watchers(itemID: item.id) else { return [] }
        if !key.isEmpty, !watchersServers.contains(key) { watchersServers.insert(key) }
        return list
    }

    /// The setting is offered only on a server where the plugin has answered.
    var watchersPluginHere: Bool { watchersServers.contains(serverKey) }

    /// A watcher's profile picture; `nil` without a picture (the row then shows the initial).
    func watcherImageURL(_ watcher: Watcher) -> URL? {
        if let ready = watcher.imageURL { return ready }
        guard watcher.imageTag != nil else { return nil }
        return images?.user(watcher.userID, mark: watcher.imageTag, border: 160)
    }

    func userImageURL(for account: Session) -> URL? {
        if account.kind == .plex { return account.plex?.userImage }
        return ImageAddress(base: account.serverURL, token: account.accessToken, kind: account.kind)
            .user(account.userID, border: Self.userImageEdge)
    }

    /// The account's picture from memory or from the device, so a list of people shows it without a server (F-436).
    func storedUserImage(for account: Session) -> Image? {
        userImageURL(for: account).flatMap { ImageCache.shared.imageOrStored($0, edge: Self.userImageEdge) }
    }

    /// Landscape image for the "Continue Watching" row.
    ///
    /// Deliberately from the parent title, not the episode: a still from the episode
    /// says little and looks arbitrary next to the other rows. The request was "a
    /// kind of cover".
    func landscapeImageURL(for item: Item, width: Int = 600) -> URL? {
        landscapeImage(for: item, width: width)?.url
    }

    /// **The chain now lives in the package**: `JellyfinKit.ImageSelection.landscape`.
    ///
    /// It used to be here, tying it to SwiftUI and making it unreachable for the
    /// Linux version. Nothing about it concerns UI or translation; the reasoning for
    /// each step lives there, including the measurement that an episode never has a
    /// backdrop of its own.
    private func landscapeImage(for item: Item, width: Int) -> (url: URL, source: String)? {
        guard let images else { return nil }
        return ImageSelection.landscape(item, addresses: images, width: width)
    }

    /// **An episode's image, landscape**, for the "Continue Here" card. `nil`
    /// without an image of its own.
    func episodeImageURL(for item: Item, width: Int = 1280) -> URL? {
        guard let mark = item.imageTags?["Primary"] else { return nil }
        return images?.construct(itemID: item.id, mark: mark, mass: .atMostWide(width))
    }

    /// The image for the lock screen and Control Center.
    ///
    /// **For episodes the episode's still, not the series poster.** The poster only
    /// says which series is playing, which is shown next to it as text anyway. The
    /// still shows *where* you are, which is the information that carries something
    /// there.
    ///
    /// Movies keep their poster: there is no still, and the poster *is* the title.
    func lockImageURL(for item: Item, height: Int = 600) -> URL? {
        if item.seriesId != nil, let mark = item.imageTags?["Primary"] {
            return images?.construct(itemID: item.id, mark: mark,
                                 mass: .atMostHigh(height))
        }
        return imageURL(for: item, maxHeight: height, portrait: true)
    }

    /// The running "Play shuffled" order, if there is one. It applies as long as the
    /// playing episode belongs to it; any other episode ends it.
    @ObservationIgnored private var shuffleRun: ShuffleRunCore?

    /// Mix all episodes of the series once and return the first one. `nil` if the
    /// series has no episodes or the server does not answer.
    func shuffleStart(_ series: Item) async -> Item? {
        guard let all = await episodes(series: series.id, season: nil), !all.isEmpty else { return nil }
        let run = ShuffleRunCore.mixed(all)
        shuffleRun = run
        return run?.first
    }

    /// Starts a playlist: the entries in their order are the run, and "next episode"
    /// in the player walks along it, movies and episodes alike. Returns the first
    /// entry; `nil` for an empty list.
    func playlistStart(_ entries: [Item]) -> Item? {
        guard let first = entries.first else { return nil }
        shuffleRun = ShuffleRunCore.ordered(entries)
        return first
    }

    /// What a section shows of a playlist: movies in "Movies", episodes in "Series";
    /// without a section (search, watchlist) everything.
    static func playlistShown(_ entries: [Item], art: String?) -> [Item] {
        VideoPlaylist.shown(entries, art: art)
    }

    /// The entries of a playlist in the playlist's order. `nil` if the server did
    /// not answer.
    func playlistEntries(_ playlist: Item) async -> [Item]? {
        guard let client else { return nil }
        return try? await client.playlistEntries(playlist.id)
    }

    /// The episode after this one.
    func episodePost(_ item: Item) async -> Item? {
        // **A shuffled run goes along its order**, to its end ("nothing after that").
        if let run = shuffleRun {
            if run.contains(item.id) { return run.next(after: item.id) }
            shuffleRun = nil
        }
        // **Without a server, the next downloaded episode** (the core rule, `CoreDownloadOrder.post`); with a
        // server as before, and the downloaded one if the server cannot be reached.
        let client = self.client
        let loaded = CoreDownloadOrder.post(after: item.id, in: downloads.entries)?.asItem
        if downloads.noNetwork { return loaded }
        do {
            guard let client, let series = item.seriesId else { return nil }
            // One rule for every shell and server: the core orders by season and number (`next_episode_after`).
            let all = try await client.episodes(seriesID: series, seasonID: nil)
            let next = nextEpisodeAfter(
                listed: all.map { EpisodeOrderEntry(id: $0.id, season: $0.parentIndexNumber.map(Int64.init), number: $0.indexNumber.map(Int64.init)) },
                current: item.id)
            return all.first { $0.id == next }
        } catch { return loaded }
    }

    /// One page from a library.
    ///
    /// Returns, besides the titles, how many there are in total; otherwise the view
    /// does not know when it may stop loading more. Previously the first two hundred
    /// were fetched blindly and the rest was unreachable through the UI.
    func items(in parentID: String,
               art: String? = nil,
               sorting: Sorting = .pageDefault,
               filter: LibraryFilter = .all,
               since startIndex: Int = 0,
               count: Int = AppModel.pagesSize) async -> (title: [Item], total: Int)? {
        await items(from: ShelfSource(parent: parentID, art: art), sorting: sorting,
                    filter: filter, since: startIndex, count: count)
    }

    /// One page from a library, from all, or from a collection; the differences
    /// are in ``ShelfSource``.
    func items(from source: ShelfSource,
               sorting: Sorting = .pageDefault,
               filter: LibraryFilter = .all,
               since startIndex: Int = 0,
               count: Int = AppModel.pagesSize) async -> (title: [Item], total: Int)? {
        guard let client else { return nil }
        // **"By name" is ordered here, not on the server** (``NaturalOrder``): the page is
        // a slice of the naturally sorted list, fetched by ID. The first page fetches the
        // list fresh, so titles added since show up.
        if sorting == .name {
            guard let list = await naturalList(from: source, filter: filter, fresh: startIndex == 0)
            else { return nil }
            do {
                let page = try await client.naturalPage(list, since: startIndex, count: count)
                return (page.items, page.totalRecordCount)
            } catch {
                Self.log.error("Bibliotheksabruf (Name) fehlgeschlagen: \(error.localizedDescription, privacy: .public)")
                return nil
            }
        }
        do {
            let answer = try await client.items(parentID: source.parent,
                                                 limit: count,
                                                 startIndex: startIndex,
                                                 sortBy: sorting.inputField,
                                                 sortOrder: source.bearing(sorting),
                                                 filters: filter.jellyfinFilter,
                                                 isWatched: filter.isWatched,
                                                 // Recursive once the type is set; otherwise the titles under the virtual
                                                 // folders stay unreachable.
                                                 recursive: source.recursive,
                                                 includeItemTypes: source.types)
            return (answer.items, answer.totalRecordCount)
        } catch {
            lastTrouble = Trouble(error: error)
            // Not into `errorMessage`: only the sign-in and server pages show that (and
            // it stayed there minutes later). The library page shows its own disturbance.
            Self.log.error("Bibliotheksabruf fehlgeschlagen: \(error.localizedDescription, privacy: .public)")
            return nil
        }
    }

    /// The naturally sorted lists (slim items), per source, filter and account. Not
    /// observed: a view never reads them, only the paging does.
    @ObservationIgnored private var naturalLists: [String: [Item]] = [:]

    /// **The whole list in "By name" order** (``NaturalOrder``), from one slim request:
    /// names only, no images. Reused for every later page, the letter strip and its jumps;
    /// `fresh` fetches it again.
    func naturalList(from source: ShelfSource, filter: LibraryFilter = .all,
                     fresh: Bool = false) async -> [Item]? {
        guard let client else { return nil }
        let key = "\(source.key)|\(filter.rawValue)|\(accountSwitch)"
        if !fresh, let cached = naturalLists[key] { return cached }
        do {
            let sorted = try await client.naturalList(parentID: source.parent,
                                                      sortOrder: source.bearing(.name),
                                                      filters: filter.jellyfinFilter,
                                                      isWatched: filter.isWatched,
                                                      recursive: source.recursive,
                                                      includeItemTypes: source.types)
            naturalLists[key] = sorted
            return sorted
        } catch {
            Self.log.error("Namensliste nicht geladen: \(error.localizedDescription, privacy: .public)")
            return nil
        }
    }

    /// **The whole list in any order, as slim as the server allows**, for the index beside
    /// the grid (``AlphabetIndex``). "By name" is the natural list; the others ask the
    /// server in the grid's own order, with year, rating and date added but no images.
    func indexList(from source: ShelfSource, sorting: Sorting,
                   filter: LibraryFilter = .all) async -> [Item]? {
        if sorting == .name { return await naturalList(from: source, filter: filter) }
        guard let client else { return nil }
        do {
            return try await client.items(parentID: source.parent, limit: 0, startIndex: 0,
                                          sortBy: sorting.inputField, sortOrder: source.bearing(sorting),
                                          filters: filter.jellyfinFilter, isWatched: filter.isWatched,
                                          recursive: source.recursive, includeItemTypes: source.types,
                                          ids: [], personIDs: [], genres: [], slim: true).items
        } catch {
            Self.log.error("Indexliste nicht geladen: \(error.localizedDescription, privacy: .public)")
            return nil
        }
    }

    /// Everything bookmarked, **across all libraries**.
    ///
    /// Hence without `parentID`: the watchlist is not a library, its boundary is the
    /// bookmark and not a folder on disk. And hence **recursive**: otherwise
    /// Jellyfin returns only what lies at the very top, which is next to nothing on
    /// a server with virtual folders.
    ///
    /// `art` here is the page's type filter: `nil` means movies **and** series.
    /// Without the enumeration, seasons, episodes and collections would come along
    /// too, anything that ever had a bookmark.
    /// Why the last page call that answered `nil` failed (r12-r8): the Merkliste and the genre page read it for their error page.
    /// Set where the error is caught, read right after the `nil`.
    private(set) var lastTrouble = Trouble.unreachable

    func remembered(art: String? = nil,
                  sorting: Sorting = .latest,
                  since startIndex: Int = 0,
                  count: Int = AppModel.pagesSize) async -> (title: [Item], total: Int)? {
        guard let client else { return nil }
        let genres = art.map { LibraryGenre.types(toward: $0) } ?? ["Movie", "Series"]
        do {
            // Once per work (``Items``): a movie from two libraries carries the bookmark
            // in both.
            let answer = try await client.rememberedItems(types: genres,
                                                         sortBy: sorting.inputField,
                                                         sortOrder: sorting.bearing,
                                                         startIndex: startIndex,
                                                         limit: count,
                                                         // The libraries are already there, which saves `UserViews` on every page.
                                                         libraries: views.isEmpty ? nil : views)
            return (answer.items, answer.totalRecordCount)
        } catch {
            // Not into `errorMessage`: only the sign-in and server pages show that (and
            // it stayed there minutes later). The library page shows its own disturbance.
            lastTrouble = Trouble(error: error)
            Self.log.error("Bibliotheksabruf fehlgeschlagen: \(error.localizedDescription, privacy: .public)")
            return nil
        }
    }

    /// Subtitle picked while a transcoded stream plays, by item: the next plan for that title names it
    /// (see ``plan(for:still:sourceID:)``).
    var subtitleWish: [String: Int64] = [:]

    /// Large enough that the first swipe does not reach the end, small enough that
    /// the first page appears quickly.
    static let pagesSize = 60

    // MARK: - Files whose index is useless





    /// **The plan for the next episode, keeping the version the viewer is watching.**
    ///
    /// If the next episode has a version with the same name as the one playing (else the
    /// same resolution), that one is used. Otherwise, or on any failure to find out,
    /// the server's automatic pick applies, as before. A copy on the device always wins.
    func plan(for episode: Item, keeping playing: MediaSource?, still: Bool = false) async -> PlaybackPlan? {
        var sourceID: String?
        if let playing, downloads.file(for: episode.id) == nil {
            // The list entry has no `MediaSources`; fetch them only when there is
            // something to keep.
            let sources: [MediaSource]?
            if let known = episode.mediaSources { sources = known } else { sources = await item(id: episode.id)?.mediaSources }
            sourceID = VersionKeeping.matching(previous: playing, in: sources)
        }
        return await plan(for: episode.id, still: still, sourceID: sourceID)
    }

    /// Whether a plan waits for the settings run first: only a title that streams (a file on the device starts at once).
    nonisolated static func waitsForSettings(still: Bool, localFile: Bool) -> Bool { !still && !localFile }

    /// Asks the server how it would deliver this title.
    ///
    /// `still`: an error lands only in the log, not as a message; for the background
    /// preparation (``EpisodePreparation``) nobody asked for.
    func plan(for itemID: String, still: Bool = false, sourceID: String? = nil) async -> PlaybackPlan? {
        #if DEBUG
        // The running-app check `switchfail` makes the next plan a screen asked for come back empty.
        if !still, LiveRun.failPlans > 0 {
            LiveRun.failPlans -= 1
            AppLog.writeOut("[Livelauf] plan for \(itemID) refused (debug hook)")
            return nil
        }
        #endif
        // A title that starts now draws its subtitles in the look the other devices saved: let a settings run that is
        // under way (launch, new account) finish first, for two seconds at most. **Not for a file on the device**: it
        // starts without the server, so it must not wait for one (on the road that was the full two seconds).
        let asked = Date()
        let local = downloads.file(for: itemID).map { _ in !downloads.playFailed.contains(itemID) } ?? false
        if Self.waitsForSettings(still: still, localFile: local) { await settingsSync.settled() }
        if !still { AppLog.writeOut("[Start] Einstellungen nach \(Int(Date().timeIntervalSince(asked) * 1000)) ms · Plan für \(itemID) angefragt") }
        defer { if !still { AppLog.writeOut("[Start] Plan da nach \(Int(Date().timeIntervalSince(asked) * 1000)) ms") } }
        // A subtitle picked on a transcoded stream (the core's `reloadForSubtitle`): this one plan names the track so
        // the server burns it in (or drops it). Taken once; a download plays without the server anyway.
        let subtitle = subtitleWish.removeValue(forKey: itemID)
        // **if the file is here, the server is not needed.**
        //
        // Before the `guard`: without network `client` exists, but `playbackPlan` would
        // run into its deadline and return nothing. That is what downloading is for; a
        // loading screen that waits twenty seconds for a server that does not exist on
        // a plane would be the feature canceling itself out.
        //
        // The user notices nothing: no second button, no choice.
        if let file = downloads.file(for: itemID), !downloads.playFailed.contains(itemID) {
            // The core's one offline spec (`legacy_offline_spec`): the plan of the stored file, the same for every shell.
            return CoreDownloadOrder.offlineSpec(for: downloads.entries(for: itemID), file: file, in: downloads.entries)?.plan
        }
        guard let client else { return nil }
        // Jellyfin and Emby: the core's plan (one request, the same version choice, address and error words).
        // Plex keeps asking its own client.
        if let session, session.kind != .plex, let account = core.account(session) {
            switch await PlanFromCore.plan(core: core.raw, account: account, itemID: itemID, sourceID: sourceID,
                                           maxBitrate: profileBitrate, locale: AppCore.language, subtitle: subtitle) {
            case .plan(let plan):
                return plan
            case .noSource:
                Self.log.error("Kein Plan für \(itemID, privacy: .public) — Server nannte keine MediaSource")
                return nil
            case .failed(let error):
                Self.log.error("PlaybackInfo fehlgeschlagen für \(itemID, privacy: .public): \(error.localizedDescription, privacy: .public)")
                if !still { errorMessage = readable(error) }
                return nil
            }
        }
        do {
            // Plex burns the chosen track itself (`subtitles=burn`); the Jellyfin client here is the fallback without
            // a core account and keeps the old request.
            let plan = try await client.playbackPlan(for: itemID,
                                                       profile: .vlc(maxBitrate: profileBitrate),
                                                       subtitleStreamIndex: session?.kind == .plex ? subtitle.map(Int.init) : nil,
                                                       mediaSourceID: sourceID)
            if plan == nil {
                // Occurs with series and seasons: they have no media file, only their
                // episodes do.
                Self.log.error("Kein Plan für \(itemID, privacy: .public) — Server nannte keine MediaSource")
            }
            return plan
        } catch {
            Self.log.error("PlaybackInfo fehlgeschlagen für \(itemID, privacy: .public): \(error.localizedDescription, privacy: .public)")
            if !still { errorMessage = readable(error) }
            return nil
        }
    }

    /// A collection tile's own landscape picture (its Backdrop, else its Thumb), like the core's `collection_landscape`.
    /// `nil` when the server has neither; the caller then crops the poster.
    func collectionLandscapeURL(for item: Item, width: Int = 640) -> URL? {
        guard let images else { return nil }
        return ImageSelection.collectionLandscape(item, addresses: images, width: width)
    }

    /// Poster URL. Built here instead of in the client so views do not have to
    /// wait for the actor.
    func imageURL(for item: Item, maxHeight: Int = 480, portrait: Bool = false) -> URL? {
        #if DEBUG
        if let stand = Self.snapshotImageURL { return stand(item, portrait) }
        #endif
        guard let images else { return nil }
        // Portrait means, for an episode, the series poster. Why is in
        // `ImageSelection.portrait`; the same rule used to stand here a second time.
        if portrait {
            // No tag in the item: the core's rule finds the named fallback or the untagged poster.
            return ImageSelection.portrait(item, addresses: images, maxHeight: maxHeight)
                ?? corePoster(item, maxHeight: maxHeight)
        }
        guard let mark = item.imageTags?["Primary"] else { return nil }
        return images.construct(itemID: item.id, mark: mark,
                            mass: .atMostHigh(maxHeight))
    }

    /// The poster the core picks for an item without a picture tag (`PosterFallback`); `nil` for Plex, whose paths need a tag.
    private func corePoster(_ item: Item, maxHeight: Int) -> URL? {
        guard let session, session.kind != .plex else { return nil }
        // The stand-in of a core tile has no picture mark, but the core named the tile's picture with it. Only an address with
        // the mark is kept on the device (`ImageStoreKey`), so that one is used when it is large enough (F-436).
        if let named = rustLooks[item.id]?.image, Self.maxHeight(of: named) >= maxHeight { return named }
        let (server, key) = liveAddress(session)
        return PosterFallback.address(for: item, base: server, token: key, kind: session.kind, maxHeight: maxHeight)
    }

    /// How tall a picture address asks for its picture; 0 when it does not say.
    private static func maxHeight(of address: URL) -> Int {
        URLComponents(url: address, resolvingAgainstBaseURL: false)?.queryItems?
            .first { $0.name == "maxHeight" }?.value.flatMap { Int($0) } ?? 0
    }

    /// A grid tile's picture, found the way the tile finds it: the core's own address first, else the poster.
    /// The page glow reads the first tile's picture through this, so it never looks where the tile does not.
    func gridTileImageURL(_ item: Item) -> URL? {
        (coreServes ? rustLooks[item.id]?.image : nil) ?? imageURL(for: item, maxHeight: 500, portrait: true)
    }

    #if DEBUG
    /// Snapshot tests only (`Tests/SwiftUIParity`): stands in for the server's image addresses; the test fills
    /// `ImageCache` under the same addresses. Does not exist in release builds.
    static var snapshotImageURL: ((Item, Bool) -> URL?)?
    /// Snapshot tests only: the seasons and episodes a series page shows without a server.
    static var snapshotSeries: (seasons: [Item], episodes: [Item])?
    /// Snapshot tests only: the sign-in page behaves as if the server offered Quick Connect (the usual Jellyfin case).
    static var snapshotQuickConnect = false
    #endif

    /// Intro, recap and credits of an episode.
    ///
    /// Empty means the server knows nothing about them: no plugin, no analysis, or an
    /// older version. Then everything stays as before.
    func sections(for itemID: String) async -> [JellyfinKit.Segment] {
        // Those stored at download first; without network there are no others
        // (`DownloadRules.sections`).
        let client = self.client
        let account = playAccount()
        return await DownloadRules.sections(stored: downloads.entries(for: itemID)?.sections) {
            // Jellyfin and Emby ask the core; Plex its own client.
            if let account { return await PlayExtras.sections(core: AppCore.shared.raw, account: account, itemID: itemID, locale: AppCore.language) }
            return await client?.sections(for: itemID) ?? []
        }
    }

    /// The account the core serves for the play extras (sections, trickplay, chapters, plan): any signed-in
    /// Jellyfin or Emby account while a server connection exists. Plex keeps its own client.
    private func playAccount() -> AccountRef? {
        guard client != nil, let session, session.kind != .plex else { return nil }
        return core.account(session)
    }

    /// Thumbnails while scrubbing; `nil` without trickplay on the server.
    func trickplay(for itemID: String, source: String?) async -> Trickplay? {
        guard let client else { return nil }
        if let account = playAccount() {
            return await PlayExtras.trickplay(core: core.raw, account: account, itemID: itemID, source: source,
                                              locale: AppCore.language)
        }
        return await client.trickplay(itemID: itemID, mediaSourceID: source)
    }

    /// The chapters of the running version; empty if the file has none or the
    /// server does not answer. Then the bar stays a single piece.
    func chapter(for itemID: String, source: String?) async -> [Chapter] {
        guard let client else { return [] }
        if let account = playAccount() {
            return await PlayExtras.chapters(core: core.raw, account: account, itemID: itemID, source: source,
                                             locale: AppCore.language)
        }
        return await client.chapter(itemID: itemID, mediaSourceID: source)
    }

    func trickplaySheet(_ itemID: String, source: String?, width: Int, sheet: Int) async -> Data? {
        guard let client else { return nil }
        return await client.trickplaySheet(itemID: itemID, mediaSourceID: source,
                                           width: width, sheet: sheet)
    }

    // MARK: - Reporting playback
    //
    // If a report fails, that is no reason to disturb playback; so the error is only
    // noted here, not shown.

    /// **The report queue lives in the core** (`PlayReporter`): order, coalescing, a deadline per report,
    /// the stop lock per PlaySession, the awaited stop, the capabilities before every start, and the
    /// stops that did not get through (`nachmeldungen`). Here only what the screens call stays. One
    /// queue per signed-in account; it is rebuilt when the session changes, and a report already
    /// queued keeps going out through the queue it was queued on (it belongs to whoever watched).
    @ObservationIgnored private var reporterHeld: (key: String, reporter: PlayReporter)?

    /// `nil` without a server connection: the old queue then failed every report at once (`noServer`),
    /// so nothing is sent and a stop goes into the late report.
    /// The queue the core's player reports through, shared with the app's own stop (`CorePlaybackBackend`).
    /// Also without a server connection (a download plays offline): the core's reports then fail like the old ones
    /// did, and the stop is kept by the app (`reportStopped`).
    func reporterForCore() -> PlayReporter? { playReporter(needsConnection: false) }

    /// Titles (`StopLock` key) the core reports start and progress for; the app does not send those a second time.
    @ObservationIgnored private var coreOwned: Set<String> = []
    func coreOwns(_ key: String) { coreOwned.insert(key) }
    func coreReleased(_ key: String) { coreOwned.remove(key) }
    private func coreOwns(_ item: Item, _ plan: PlaybackPlan) -> Bool {
        coreOwned.contains(StopLock.key(itemID: item.id, playSessionID: plan.playSessionID))
    }

    private func playReporter(needsConnection: Bool = true) -> PlayReporter? {
        guard !needsConnection || client != nil, let session else { return nil }
        let key = [session.storageAccount, session.serverURL.absoluteString, session.accessToken]
            .joined(separator: "|")
        if let held = reporterHeld, held.key == key { return held.reporter }
        guard let made = try? core.playReporter(session: session) else { return nil }
        reporterHeld = (key, made)
        return made
    }

    private func reportPlan(_ plan: PlaybackPlan) -> PlayReportPlan {
        PlayReportPlan(
            playSessionId: plan.playSessionID, mediaSourceId: plan.mediaSourceID,
            method: plan.method == .directPlay ? .directPlay : plan.method == .directStream ? .directStream : .transcode,
            runtimeMs: plan.source?.runTimeTicks.map { $0 / 10_000 })
    }

    /// The tracks the player last reported, as Jellyfin index. They go out with
    /// start and progress; the player resets them on every open and anew after every
    /// choice.
    @ObservationIgnored private var runningTracks = TrackIndices()

    func tracksSelected(_ tracks: TrackIndices) {
        runningTracks = tracks
    }

    /// Returns immediately; sending happens in the queue.
    func reportStart(item: Item, plan: PlaybackPlan, seconds: Double) {
        // Also without a server: a title from disk plays again, and its next end
        // should be allowed to be reported; the queue releases the lock on enqueueing.
        runningTitle = (item, plan)
        reportedPaused = false
        StartMeasurement.shared.mark("Start an den Server")
        if ReportRoute.appSends(.start, coreOwns: coreOwns(item, plan)) {
            playReporter()?.start(itemId: item.id, plan: reportPlan(plan), seconds: seconds,
                                  audio: runningTracks.audio.map(Int64.init),
                                  subtitle: runningTracks.subtitle.map(Int64.init))
        }
        AppLog.writeOut("[Melden] Start \(Int(seconds)) s \(item.id) session \(plan.playSessionID ?? "nil")"
            + " Spuren \(runningTracks.audio.map(String.init) ?? "—")/\(runningTracks.subtitle.map(String.init) ?? "—")")
    }

    /// What is playing right now, remembered so a remote command, a pause or a seek
    /// can be reported immediately without asking the player.
    ///
    /// **Follows the playback lifecycle:** set on start, cleared on stop. It used to
    /// be set only by progress and never reset, so a remote command shortly after a
    /// switch or close reported the new position to the old episode.
    @ObservationIgnored private var runningTitle: (item: Item, plan: PlaybackPlan)?
    /// What the server was last told as run state, so VLC's report goes out only
    /// once per change.
    @ObservationIgnored private var reportedPaused = false

    /// Returns immediately; sending happens in the queue. Discarded after this
    /// session's stop.
    func reportProgress(item: Item, plan: PlaybackPlan, seconds: Double, paused: Bool) {
        // Without a connection the old queue took the report and failed it; nothing to send, the rest runs on.
        let accepted: Bool
        if ReportRoute.appSends(.progress, coreOwns: coreOwns(item, plan)) {
            accepted = playReporter()?.progress(
                itemId: item.id, plan: reportPlan(plan), seconds: seconds, paused: paused,
                audio: runningTracks.audio.map(Int64.init), subtitle: runningTracks.subtitle.map(Int64.init)) ?? true
        } else {
            // The core sends it; only the stop lock is asked, so nothing is counted after the end.
            accepted = playReporter()?.progressAllowed(itemId: item.id, playSessionId: plan.playSessionID) ?? true
        }
        guard accepted else {
            AppLog.writeOut("[Melden] Fortschritt nach Stopp verworfen \(item.id)")
            return
        }
        AppLog.writeOut("[Melden] Progress \(Int(seconds)) s pausiert \(paused) \(item.id)"
            + " Spuren \(runningTracks.audio.map(String.init) ?? "—")/\(runningTracks.subtitle.map(String.init) ?? "—")")
        runningTitle = (item, plan)
        reportedPaused = paused
        // Watch time for "Support Swiftly": counted where progress is reported anyway,
        // local only, never sent. A paused player counts nothing.
        SupportModel.shared.playbackProgress(isPlaying: !paused)
    }

    /// **VLC paused or resumed: report immediately.**
    ///
    /// Hangs on `VLCPlayerView.runsReported`, not on the tap: the button waits for
    /// VLC, and reporting in the tap read the state from before (iOS reported pause
    /// as "playing"). Once here for all versions; before start and after stop there
    /// is no running title.
    func runStateReported(running: Bool, seconds: Double) {
        guard let runningTitle, reportedPaused == running else { return }
        AppLog.writeOut("[Melden] sofort: \(running ? "weiter" : "Pause") bei \(Int(seconds)) s")
        reportProgress(item: runningTitle.item, plan: runningTitle.plan,
                       seconds: seconds, paused: !running)
    }

    /// **Seeked: report immediately**, with the target position. Hangs on
    /// `VLCPlayerView.jumpReported` so no seek path forgets it.
    func jumpReported(target: Double) {
        guard let runningTitle else { return }
        reportProgress(item: runningTitle.item, plan: runningTitle.plan,
                       seconds: max(0, target), paused: reportedPaused)
    }

    /// **The app goes to the background:** report the state now, not at the next
    /// beat, which would never come while frozen.
    ///
    /// `beginBackgroundTask` keeps the app awake until the report is through or its
    /// deadline has passed.
    func backgroundReport(item: Item, plan: PlaybackPlan, seconds: Double, paused: Bool) {
        let reporter = playReporter()
        guard reporter?.progressAllowed(itemId: item.id, playSessionId: plan.playSessionID) ?? true else { return }
        AppLog.writeOut("[Melden] Hintergrund: \(Int(seconds)) s pausiert \(paused)")
        let sent = reportPlan(plan)
        let audio = runningTracks.audio.map(Int64.init), subtitle = runningTracks.subtitle.map(Int64.init)
        #if os(iOS) || os(tvOS)
        let task = UIApplication.shared.beginBackgroundTask(withName: "Wiedergabe melden")
        Task {
            if let reporter {
                let result = (try? await reporter.progressAndWait(
                    itemId: item.id, plan: sent, seconds: seconds, paused: paused, audio: audio, subtitle: subtitle)) ?? .failed
                AppLog.writeOut("[Melden] Hintergrund: \(result)")
            }
            UIApplication.shared.endBackgroundTask(task)
        }
        #else
        _ = reporter?.progress(itemId: item.id, plan: sent, seconds: seconds, paused: paused,
                               audio: audio, subtitle: subtitle)
        #endif
        runningTitle = (item, plan)
        reportedPaused = paused
    }

    /// Counts a finished title and reports whether the rating prompt or the hint
    /// about the Discord is due next, at most one of them (``Gemeinschaft/anstoss``).
    func doneWatch(position: Double, duration: Double) {
        guard RatingQuestion.countsAsReady(position: position, duration: duration) else { return }
        let store = UserDefaults.standard
        let done = store.integer(forKey: "bewertungFertig") + 1
        store.set(done, forKey: "bewertungFertig")
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        #if os(tvOS)
        // tvOS has no review prompt; `requestReview` does not exist there.
        let ratingPossible = false
        #else
        let ratingPossible = !DirectMac.on
        #endif
        switch Community.kickoff(done: done,
                                    ratingLast: store.string(forKey: "bewertungFassung"),
                                    version: version,
                                    discordShown: store.bool(forKey: "discordHinweisGezeigt"),
                                    ratingPossible: ratingPossible) {
        case .rating:
            store.set(version, forKey: "bewertungFassung")
            ratingDue = true
        case .discord:
            // Mark as shown right away: if the app crashes or is closed before, the hint
            // would rather never come than twice.
            store.set(true, forKey: "discordHinweisGezeigt")
            discordHintDue = true
        case nil:
            break
        }
    }

    /// The end, **awaited**, because the pages reload afterwards. The queue sends
    /// it behind a start that is still running; it does not arrive twice (stop lock in
    /// the queue).
    func reportStopped(item: Item, plan: PlaybackPlan, seconds: Double) async {
        let ticks = JellyfinClient.ticks(fromSeconds: seconds)
        // The current account, not the one after waiting: if it switches in between,
        // the position still belongs to whoever watched.
        let account = session?.storageAccount
        // The remembered series state is stale from now on; see
        // `SeriesCache.stateForget`.
        if let series = item.seriesId { SeriesCache.shared.stateForget(series) }
        // With and without network: the download knows its own state.
        downloads.playbackRemember(item.id, ticks: ticks)
        // Also after a deferred report: the page should then at least show the state
        // of the last beat, not the one from before playing.
        //
        // **Only when the player is closed.** When switching to the next episode the old
        // one stops while the player stays open; if that counted, home page, movies,
        // series and detail pages behind the player reloaded. Closing then reports the
        // last episode.
        defer { if !playerOpen { playbackEndedCount() } }
        SupportModel.shared.playbackStopped()
        // Immediately, not after the response: a remote command in the meantime no
        // longer belongs to any title.
        if let runningTitle,
           StopLock.key(itemID: runningTitle.item.id, playSessionID: runningTitle.plan.playSessionID)
            == StopLock.key(itemID: item.id, playSessionID: plan.playSessionID) {
            self.runningTitle = nil
        }
        let reporter = playReporter()
        let result = (try? await reporter?.stop(itemId: item.id, plan: reportPlan(plan), seconds: seconds)) ?? .failed
        switch result {
        case .sent:
            // The core also dropped an older position of this title from the plane.
            Self.log.info("Wiedergabe gemeldet: Ende bei \(Int(seconds)) s")
            AppLog.writeOut("[Melden] Stopped \(Int(seconds)) s \(item.id) session \(plan.playSessionID ?? "nil")")
        case .discarded:
            AppLog.writeOut("[Melden] Stopped doppelt verworfen \(item.id) session \(plan.playSessionID ?? "nil")")
        case .failed, .timedOut:
            // **This is where the information downloads exist for is created.**
            //
            // Whoever watches a title on a plane produces exactly one piece of information
            // nobody else has: where they stopped. If it were lost here, the server would
            // have the state from the start of the flight, and at home the episode would
            // start from the beginning. The offline rule, second half. The core keeps it
            // (`pending.reports`); without a connection no reporter exists and it is kept here.
            Self.log.error("Ende-Meldung nicht durch (\(String(describing: result), privacy: .public)), wird nachgemeldet")
            AppLog.writeOut("[Melden] Stopped \(result) → Nachmeldung \(item.id)")
            if reporter == nil { reportLater(item.id, ticks, account: account) }
        }
    }

    // MARK: what the server does not know yet

    /// The unsent stops (`nachmeldungen`), read and written through the core's store: the core adds
    /// to the list when a stop does not get through and removes from it when one does.
    private var pending: [PendingReport] {
        get {
            guard let raw = core.store.get(key: "pending.reports")
            else { return [] }
            return (try? JSONDecoder().decode([PendingReport].self, from: raw)) ?? []
        }
        set {
            guard let raw = try? JSONEncoder().encode(newValue) else { return }
            core.store.set(key: "pending.reports", value: raw)
        }
    }

    #if DEBUG
    /// For the self-test (`OfflineRun`).
    var pendingReportsRun: [PendingReport] { pending }
    /// Slip in a report from earlier; checks "the newer state wins".
    func pendingReportUnderPush(_ itemID: String, ticks: Int64, moment: Date) {
        guard let account = session?.storageAccount else { return }
        pending = PostReportRules.record(
            PendingReport(itemID: itemID, account: account, ticks: ticks, moment: moment), in: pending)
    }
    var runningTitleId: String? { runningTitle?.item.id }
    #endif

    private func reportLater(_ itemID: String, _ ticks: Int64, account: String?) {
        guard let account else { return }
        pending = PostReportRules.record(
            PendingReport(itemID: itemID, account: account, ticks: ticks),
            in: pending)
    }

    /// Send everything left over. Runs after every successful connection check,
    /// i.e. exactly when the server is demonstrably back, instead of guessing in a
    /// timer of its own, and before the downloads are brought up to date.
    ///
    /// **The package decides what applies** (`JellyfinClient.reportLater`): oldest
    /// first, a newer state on the server wins, on the first error the rest stays.
    /// **Never twice at once:** the check runs after connect, sign-in and account
    /// switch, and two passes side by side sent the same position twice.
    func pendingSubmit() async {
        guard !reportLaterRuns, let client, let account = session?.storageAccount else { return }
        let opened = PostReportRules.due(pending, account: account)
        guard !opened.isEmpty else { return }
        reportLaterRuns = true
        defer { reportLaterRuns = false }
        let completed = await client.reportLater(opened) { AppLog.writeOut($0) }
        guard !completed.isEmpty else { return }
        pending = PostReportRules.completed(completed, in: pending)
        Self.log.info("\(completed.count) Stellen nachgemeldet")
    }

    @ObservationIgnored private var reportLaterRuns = false

    /// Switch to another account on the same server.
    ///
    /// **No new password.** Both tokens are in the keychain; the switch only changes
    /// which one applies. What must be rebuilt afterwards is in ``newConnect()``;
    /// it is more than you would think.
    func switchAccount(toward identifier: String) {
        // By account key: the same user ID can exist on two servers. A bare ID from
        // before still works.
        // The account may sit in another kind's bundle (a Jellyfin and a Plex account in
        // one strip), so look in all of them.
        guard let current = session,
              let kind = bundles.kinds.first(where: { bundles.bundle(for: $0)?.account(identifier) != nil }),
              let target = bundles.bundle(for: kind)?.account(identifier),
              target.accountKey != current.accountKey else { return }
        if let problem = AccountsHost.shared.switchTo(key: target.accountKey) {
            // Nothing changed: the account before stays in use, and the short message of the tiles says so.
            TileRequest.shared.message = problem
            return
        }
        bundles = loadBundles()
        newConnect()
    }

    /// Rebuilds everything that hangs on the signed-in account.
    ///
    /// **The remote control belongs here, which is not obvious.** Otherwise it is
    /// started only when the main view appears, but that stays put on an account
    /// switch, and the device would keep reporting to the server with the previous
    /// account's identity. On the iPhone the wrong playback would then have been
    /// offered for takeover.
    private func newConnect() {
        guard let s = session else { return }
        // Another server: until its response arrives, its last known name (else the address) is shown, not the previous
        // server's name. The known name means no domain-to-name swap on a cold start.
        if client?.baseURL.absoluteString.lowercased() != s.serverURL.absoluteString.lowercased() {
            serverName = ServerNameCache.name(for: s.serverURL) ?? s.serverURL.host()
            serverVersion = nil
        }
        // **Switching does not sign out.** `signOff()` sends `Sessions/Logout` to the
        // server and withdraws the token: right when signing out, disastrous when
        // switching, since the account being left would then be unusable and the way
        // back ends in "Sign-in rejected". The old client is simply dropped; the token
        // stays valid and sits in the keychain.
        guard let newer = Self.makeServer(session: s) else { return }
        client = newer
        phase = .ready
        afterSwitch()
        Task { _ = await connectionCheck() }
    }

    /// `false` when it could not be saved: then the account is still signed in, here and at the server, and the user has read
    /// so. Otherwise it would be back after the next launch without anyone knowing (F-142).
    ///
    /// `refused`: the server no longer accepts the account. Then the own headers and Seerr stay, "sign in again" needs them.
    /// Otherwise what is left of it on this device goes too (``SwiftlyCore/SignOutTraces``).
    @discardableResult
    func signOut(refused: Bool = false) -> Bool {
        let leaving = refused ? nil : session.map(LeavingAccount.init)
        var isLast = false
        if let key = session?.accountKey {
            // The single session of the time before multiple accounts would be adopted again once the last Jellyfin account
            // is gone; its account is in the bundle by now.
            // (Asking for the active account puts it there.)
            _ = AccountsHost.shared.activeAccountKey
            let last = session?.kind == .jellyfin && bundles.bundle(for: .jellyfin)?.removed(key) == nil
            isLast = leaving != nil && AccountsHost.shared.isLastOfServer(key: key)
            if isLast, let leaving { signOutTraces.begin(leaving) }
            // The last one of its server is signed out at the server further down, where its answer is waited for.
            let problem = last && !Keychain.delete(key: Self.sessionKey)
                ? String(localized: "Das hat nicht geklappt.")
                : isLast ? AccountsHost.shared.remove(key: key) : AccountsHost.shared.removeAndSignOff(key: key)
            if let problem {
                if isLast, let leaving { signOutTraces.end(leaving) }
                TileRequest.shared.message = problem
                return false
            }
        }
        // The socket ends with the sign-in. The remote control rebuilds itself after a
        // drop, so it is stopped here explicitly.
        let older = client
        // Enqueued immediately, not inside the task: otherwise the restart for the
        // next account (`newConnect` below) could end up in the chain before this
        // stop.
        let ended = remoteInRails { [weak self] in await self?.remoteEnd() }
        let key = session?.accountKey
        // **The core dropped the account above and tells the server afterwards** (`POST
        // Sessions/Logout`, not waited for). Without a saved account key the old client still does it.
        if key == nil {
            Task {
                await ended.value
                await older?.signOff()
            }
        }
        // **Signing out affects only the active account.** If others remain, the app
        // switches to the next instead of falling back to the server sign-in; whoever
        // wants to leave the server entirely signs out each account individually. One
        // button, one meaning.
        // The stored account password for Seerr goes with the account. Not with a refused one: a sign-in by code brings none.
        if !refused, let server = session?.serverIdentity, let user = session?.userName {
            KeychainSeerrPassword(server: server, user: user).forget()
        }
        if let account = key {
            HomeModel.storeDelete(account)
        }
        // Before the bundles change: the picture's address is made of the session.
        let picture = session.flatMap { account in userImageURL(for: account).flatMap { OwnHeaders.lies($0, under: account.serverURL) ? $0 : nil } }
        reloadBundles(without: key)
        if let leaving {
            signOutTraces.clearSeerr(leaving, last: isLast)
            AccountsHost.shared.keepSeerrAnswers()
            signOutTraces.clearStart(signedIn: accounts)
            if isLast { finishSignOut(leaving, at: older, picture: picture, after: ended) }
        }
        // Another account is left, of the same kind or another one: switch to it.
        if session != nil {
            newConnect()
            return true
        }

        // Otherwise the Top Shelf keeps showing the previous account's titles.
        //
        // **Only on TV, hence wrapped in a condition.** A Top Shelf exists nowhere else:
        // `ShelfPreview.swift` lives in the tvOS app and its extension, in no other
        // target. Without the condition macOS fails at this line: there the shared files
        // are listed individually, while iOS takes `Sources/Shared` as a whole folder
        // and gets the file by accident. So a build on iOS proves nothing here.
        #if os(tvOS)
        Shelf.shared.wipe()
        #endif
        client = nil
        views = []; viewsLoad = .loading
        errorMessage = nil
        // The main page may stay in memory until the next one stands, so it does not stop this itself.
        SharedModel.shared.finish()
        entry += 1
        phase = .disconnected
        return true
    }

    /// The last account of a server: tells the server, and only then forgets the own headers (the sign-out needs them to get
    /// through). Whatever the server answers, or when it does not: nobody needs them after that.
    private func finishSignOut(_ leaving: LeavingAccount, at server: (any MediaServer)?, picture: URL?, after ended: Task<Void, Never>) {
        let headersSeen = OwnHeaders.changes
        Task {
            await ended.value
            await server?.signOff()
            signOutTraces.finish(leaving, headersSeen: headersSeen)
        }
        Task.detached(priority: .utility) { DevicesStore.remove(from: leaving.server, own: picture) }
    }

    /// Of the rows in `before` those are gone now whose person did not come back: somebody else signed in there, or at another
    /// server through that row. Nobody can sign in again with what was kept for them, so it goes as at a sign-out: their Seerr
    /// access, and with nobody left on that server also its headers, Seerr's address and pictures. Plex has no Seerr password
    /// and its row does not name the server.
    ///
    /// Who came back is asked of the stored accounts: the list in memory follows only at the end of the switch to the new account
    /// (`signInTransition`). Can they not be read, everything stays, and the next launch decides.
    func signInsEnded(_ before: [SignInRowInfo]) {
        let waiting = AccountsHost.shared.signInRows()
        let stored = storedStaying()
        for row in before where row.kind != .plex && !waiting.contains(where: { $0.serverUrl == row.serverUrl && $0.userName == row.userName }) {
            guard !row.userName.isEmpty, let server = URL(string: row.serverUrl) else { continue }
            let gone = LeavingAccount(Session(accessToken: "", userID: row.userName, userName: row.userName, serverURL: server,
                                              kind: row.kind == .emby ? .emby : .jellyfin))
            let back = stored?.accounts.contains { $0.serverIdentity == gone.identity && $0.userName.lowercased() == gone.user.lowercased() }
            guard back != true else { continue }
            signOutTraces.begin(gone)
            guard back == false else { continue }
            signOutTraces.clearSeerr(gone, last: false)
            signOutTraces.clearStart(signedIn: accounts)
            signOutTraces.finish(gone, headersSeen: OwnHeaders.changes)
            AccountsHost.shared.keepSeerrAnswers()
        }
        startPicturesEnded(before, waiting: waiting)
    }

    /// The kept pictures of Start go with the row of the account they were shown to, also with one of Plex or without a name. Not
    /// while that account is signed in or its row still waits, and not when the stored accounts cannot be read.
    private func startPicturesEnded(_ before: [SignInRowInfo], waiting: [SignInRowInfo]) {
        guard let owner = StartPictures().owner, before.contains(where: { Self.row($0, mayBeOf: owner) }),
              !waiting.contains(where: { Self.row($0, mayBeOf: owner) }), let stored = try? readBundles() else { return }
        let signedIn = stored.kinds.flatMap { stored.bundle(for: $0)?.accounts ?? [] }
        guard !signedIn.contains(where: { $0.accountKey == owner }) else { return }
        signOutTraces.clearStart(signedIn: signedIn)
    }

    /// Whether a waiting row can be the one of the account `key` (`Session.accountKey`): the same kind and server. A Plex row
    /// does not name the machine, and a row without an address says only the kind.
    private static func row(_ row: SignInRowInfo, mayBeOf key: String) -> Bool {
        let kind: ServerKind = row.kind == .plex ? .plex : row.kind == .emby ? .emby : .jellyfin
        let owner: ServerKind = key.hasPrefix(ServerKind.plex.accountKeyPrefix) ? .plex
            : key.hasPrefix(ServerKind.emby.accountKeyPrefix) ? .emby : .jellyfin
        guard kind == owner else { return false }
        guard kind != .plex, let server = URL(string: row.serverUrl) else { return true }
        return key.hasPrefix(Session(accessToken: "", userID: "", userName: "", serverURL: server, kind: kind).accountKey)
    }

    /// Who is signed in by the stored accounts, and who waits. `nil` when that is not certain: an entry that cannot be read, or one
    /// that is there and cannot be decoded.
    private func storedStaying() -> SignOutTraces.Staying? {
        guard accountsRead == .read,
              let entries = try? JellyfinKit.ServerKind.allCases.compactMap({ try Keychain.find(key: $0.bundleStorageKey) }),
              let bundles = try? entries.map({ try JSONDecoder().decode(AccountBundle.self, from: $0) }) else { return nil }
        return .init(accounts: bundles.flatMap(\.accounts), refused: AccountsHost.shared.signInRows().map(\.serverUrl))
    }

    private var signOutTraces: SignOutTraces {
        SignOutTraces(
            staying: { [weak self] in self?.storedStaying() },
            forgetHeaders: Self.ownHeadersForget,
            forgetPictures: { server, others in
                ImageCache.shared.forget(from: server)
                Task.detached(priority: .utility) {
                    DevicesStore.remove(from: server, own: nil)
                    ImageStore.keep(of: others)
                }
            })
    }

    // MARK: - Saving the session

    /// Keeps the address a Plex client moved to. Only for the account that is signed in
    /// with that client; anything else is a late call of a client that is gone.
    private func plexRouteMoved(_ moved: Session, from plex: PlexClient) {
        guard client === plex, session?.accountKey == moved.accountKey,
              bundles.bundle(for: .plex) != nil else { return }
        #if DEBUG
        // A test account that lives in memory only is in no store: read back from there, nobody was signed in any more and
        // the page showed "?" for the name.
        if LiveRun.inMemory {
            var kept = bundles.bundle(for: .plex)
            kept?.record(moved)
            bundles.set(kept, for: .plex)
            return
        }
        #endif
        AccountsHost.shared.plexMoved(
            key: moved.accountKey, address: moved.serverURL, token: moved.accessToken,
            local: moved.plex?.isLocal ?? false, relay: moved.plex?.isRelay ?? false)
        bundles = loadBundles()
    }

    /// The core changed the saved accounts (remove): read them back. Nobody left means every stored trace
    /// is gone; the single session of the time before multiple accounts goes with the Jellyfin bundle,
    /// otherwise `loadBundles` would adopt it again.
    private func reloadBundles(without key: String?) {
        guard let left = try? ServerBundles.load(read: { try Keychain.find(key: $0) }) else {
            // Not readable right now: nothing is deleted, only the account that signed out leaves the list in memory.
            guard let key, let kind = bundles.kinds.first(where: { bundles.bundle(for: $0)?.account(key) != nil }) else { return }
            bundles.set(bundles.bundle(for: kind)?.removed(key), for: kind)
            return
        }
        if left.bundle(for: .jellyfin) == nil { Keychain.delete(key: Self.sessionKey) }
        bundles = loadBundles()
    }

    #if DEBUG
    /// The test session writes its bundle from Swift (see ``bundleRecord(_:)``).
    private func saveBundle() {
        try? bundles.save { key, data in
            if let data { try Keychain.save(data, key: key) } else { Keychain.delete(key: key) }
        }
    }
    #endif

    /// Reads the bundles of all kinds and adopts a single session from the time before.
    ///
    /// **The adoption lives here and not in the package**, because only the state
    /// holder knows where something is stored. The old entry is not deleted: whoever
    /// starts an older version again should not suddenly be signed out.
    private func readBundles() throws -> ServerBundles {
        // **Only the state holder knows where the data lives; what it means is
        // defined in the package.** The Jellyfin bundle is still `konten`, byte for
        // byte, and the single session from before is adopted only into it.
        AccountsHost.shared.adoptWaiting()
        let read = try ServerBundles.stored(singleSession: Self.sessionKey) { try Keychain.find(key: $0) }.bundles
        StoredAccountsNote.remember(read)
        return read
    }

    /// What can be read of the stored accounts right now; for an entry that cannot, the accounts signed in meanwhile.
    private static func readableBundles() -> ServerBundles { ServerBundles.load { readable(key: $0) } }

    private static func readable(key: String) -> Data? { Keychain.load(key: key) ?? AccountsHost.waiting(key: key) }

    /// The stored accounts; when they cannot be read right now, the ones this app already holds.
    private func loadBundles() -> ServerBundles { (try? readBundles()) ?? bundles }

    /// The accounts could not be read at the launch (iOS may start an app before the first unlock after a restart): read again,
    /// soon at first, then every five seconds. The page with the two buttons comes after four tries.
    private func accountsAwait() {
        accountsRead = .waiting
        accountsReading?.cancel()
        accountsReading = Task { [weak self] in
            var tries = 0
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(min(0.3 * pow(2, Double(tries)), 5)))
                guard !Task.isCancelled, let self else { return }
                if self.accountsRetry() { return }
                tries += 1
                guard tries >= 4 else { continue }
                // One damaged entry must not keep the readable accounts away.
                let some = Self.readableBundles()
                if some.active != nil { self.accountsFound(some); return }
                self.accountsRead = .failed
            }
        }
    }

    /// Reads the stored accounts once more ("Erneut versuchen"); `true` when they could be read.
    @discardableResult
    func accountsRetry() -> Bool {
        guard accountsRead != .read, let anew = try? readBundles() else { return false }
        accountsFound(anew)
        return true
    }

    /// "Neu anmelden" on the same page: on to the sign-in; what is stored stays.
    func accountsGiveUp() {
        accountsReading?.cancel()
        accountsRead = .read
    }

    private func accountsFound(_ anew: ServerBundles) {
        accountsReading?.cancel()
        // Read at the launch from the same keychain, before the session as there.
        Self.ownHeadersLoad()
        accountsRead = .read
        restoreSession(from: anew)
        signOutTraces.finishAll()
        AccountsHost.shared.keepSeerrAnswersAfterLaunch()
    }

    private func restoreSession(from preloaded: ServerBundles? = nil) {
        let anew: ServerBundles
        if let preloaded { anew = preloaded } else {
            do { anew = try readBundles() } catch {
                Self.log.error("Keychain: Konten nicht lesbar (\(String(describing: error), privacy: .public)), neuer Versuch folgt")
                accountsAwait()
                return
            }
        }
        guard let s = anew.active?.activeOne else { return }
        bundles = anew
        guard let newer = Self.makeServer(session: s) else { return }
        client = newer
        phase = .ready
        AccountsHost.shared.clearStraySeerrPasswords()
        Task {
            // Name and version are otherwise only available after a fresh connection;
            // settings then showed "Server · ?".
            //
            // **Both checks side by side.** `connectionCheck` waits for the queued
            // reports (deadline per request up to 20 s); a revoked token thus only led to
            // sign-out after that, and until then the home page showed "Server unreachable"
            // although the server answered.
            async let applies = newer.sessionAppliesStill()
            _ = await connectionCheck()

            // And check whether the token is still valid at all.
            //
            // Previously a keychain entry was enough to set `ready`. A revoked token then
            // led not to the sign-in screen but to "No contact with the server", and from
            // there the only way back is the profile menu.
            guard await applies else {
                signOutRevoked(of: newer)
                return
            }
        }
    }

    /// Signs out the account whose token the server no longer accepts.
    ///
    /// **Only if this account is still the active one.** The check can be slow; someone
    /// who switched to another account in the meantime would otherwise be signed out by
    /// its result: the new account instead of the revoked one. `client` is created anew
    /// on every switch; if it is no longer this one, the answer applies to nobody.
    private func signOutRevoked(of checked: any MediaServer) {
        guard client === checked else { return }
        let name = session?.userName
        let revokedKind = session?.kind
        let revokedAddress = session?.serverURL.absoluteString
        // Not saved: the account stays, and the next answer of the server asks again.
        guard signOut(refused: true) else { return }
        // The core lists the server as "needs sign-in" with its address (the same call as the page's "Neu anmelden"), also
        // while another account takes over (F-52). With nobody left the app opens the accounts page instead of the first-run page.
        if let revokedKind, let revokedAddress {
            AccountsHost.shared.noteRefused(kind: revokedKind, address: revokedAddress, userName: name ?? "")
        }
        // **After signing out an account can still be there.** Since there are several,
        // `signOut` switches to the next instead of falling back to the server sign-in,
        // and then "please sign in again" would simply be wrong: the user is signed in,
        // just with another account.
        if let proceed = session?.userName {
            errorMessage = String(localized: "Die Anmeldung von \(name ?? "?") gilt nicht mehr. Jetzt angemeldet als \(proceed).")
        } else {
            errorMessage = String(localized: "Die Anmeldung gilt nicht mehr.")
        }
    }

    /// "Neu anmelden" on the error page of a refused token (r12-r8): signs the account out without asking the server again
    /// (it may still accept the token while plex.tv refuses it) and lists the server as needing a new sign-in with the address it
    /// had, so the sign-in opens filled in (u7-5).
    func signInAgainFromPage() {
        guard let session else { return }
        let kind = session.kind
        let address = session.serverURL.absoluteString
        let name = session.userName
        guard signOut(refused: true) else { return }
        AccountsHost.shared.noteRefused(kind: kind, address: address, userName: name)
        #if DEBUG
        // Proof hook (r12-r8): `-SwiftlyLiveTapRowMs 3000` taps the first "needs sign-in" row of the first page after that long
        // (the closure a real tap runs), for platforms where a scripted tap is not possible (tvOS).
        let args = ProcessInfo.processInfo.arguments
        if let at = args.firstIndex(of: "-SwiftlyLiveTapRowMs"), at + 1 < args.count, let ms = Int(args[at + 1]) {
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(ms))
                NotificationCenter.default.post(name: .proofTapFirstRow, object: nil)
            }
        }
        #endif
    }

    /// The core's Live TV got a `401` (it classifies the answer; the shell only passes it on): the same single check as
    /// for any other `401` of the session, so a token that still works is kept and a revoked one signs out.
    func liveSessionRejected() {
        guard let current = client else { return }
        Task { @MainActor in
            if let jellyfin = current as? JellyfinClient { await tokenRejected(jellyfin) }
            else if let plex = current as? PlexClient { await plexTokenRejected(plex) }
        }
    }

    /// A Jellyfin or Emby server answered `401` in the middle of the session: the same single check as for Plex.
    private func tokenRejected(_ jellyfin: JellyfinClient) async {
        guard client === jellyfin else { return }
        if await jellyfin.sessionAppliesStill() {
            await jellyfin.unauthorizedHandled()
            return
        }
        signOutRevoked(of: jellyfin)
    }

    /// A Plex server answered `401` in the middle of the session. Ask once whether the
    /// token is really gone (a single title can say `401` too); if so, sign in again
    /// instead of showing empty pages.
    private func plexTokenRejected(_ plex: PlexClient) async {
        guard client === plex else { return }
        if await plex.sessionAppliesStill() {
            await plex.unauthorizedHandled()
            return
        }
        signOutRevoked(of: plex)
    }

    /// Lives in JellyfinKit so it is testable without a simulator.
    static func normalizeServerURL(_ raw: String) -> URL? {
        TypedAddress.first(raw)
    }
}

extension AppModel {
    static var episodeNotLoaded: String {
        String(localized: "Die Folge konnte nicht geladen werden.")
    }
}

/// The fixed home page rows: can be turned on and off and reordered.
///
/// **New movies and new series are rows of their own** so they can be moved
/// individually: someone who wants series on top and movies at the bottom should
/// be able to. `newArrivals` is the shared row when "Split new additions" is
/// off.
// `StartRail` lives in the package (`StartRails.swift`): which row applies
// when is not a display question, and here it did not reach Linux and Windows.

/// Name and symbol of a row, **here and not in a view.**
///
/// They used to be in `PresentationView`, which exists only on iOS. The Mac
/// version needs the same words for the same rows; a second list would be
/// exactly the kind of copied function to avoid.
extension StartRail {
    var name: LocalizedStringKey {
        switch self {
        case .continueWatching: "Weiterschauen"
        case .nextEpisode: "Nächste Folge"
        case .newMovies:     "Neue Filme"
        case .newSeries:    "Neue Serien"
        case .newArrivals:   "Neu hinzugefügt"
        }
    }

    var symbol: String {
        switch self {
        case .continueWatching: "play.circle"
        case .nextEpisode: "forward.end"
        case .newMovies:     "film"
        case .newSeries:    "tv"
        case .newArrivals:   "sparkles"
        }
    }
}

extension Trouble {
    /// From the error a client call threw (the Swift clients: Watchlist, genre).
    init(error: any Error) {
        switch FailureTopic(error) {
        case .network: self = .unreachable
        case .auth: self = .denied
        case .forbidden(let body): self = .forbidden(body.flatMap { refusalSentenceIn(body: $0) })
        case .server: self = .server
        case .decode: self = .unreadable
        }
    }
}

#if DEBUG
extension Notification.Name {
    /// Proof hook: the first page taps its first "needs sign-in" row (see `AppModel.signInAgainFromPage`).
    static let proofTapFirstRow = Notification.Name("swiftly.proof.tapFirstRow")
    /// Proof hook: the Startseite page asks its "reset" question (what a click on that row does).
    static let proofResetAsk = Notification.Name("swiftly.proof.resetAsk")
}
#endif
