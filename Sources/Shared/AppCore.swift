import Foundation
import JellyfinKit

#if canImport(SwiftlyCore)
import SwiftlyCore
import os

/// The core's name for a signed-in account (lets files that do not import `SwiftlyCore` name it).
typealias CoreAccount = SwiftlyCore.AccountRef

/// **The one place that creates the Rust core** and hands out its view models (`AppModel.core`).
///
/// Everything the core needs from the platform is wired here and nowhere else: the URLSession
/// HTTP client, the Keychain and UserDefaults stores, the device name and the log. Screens and models
/// never build a `SwiftlyCore.Core` themselves; they ask `AppCore` for the model of their screen
/// with the current session, so replacing one Swift logic call is a one-line change:
///
///     let model = try core.home(session: session, prefs: prefs)       // instead of HomePageLoader
///
/// The core picks the device profile itself (`DeviceProfile::vlc` in `swiftly-vm`); the app only
/// passes the device name and id. A session the core cannot serve yet (Plex, none) gives `nil` /
/// `CoreError.unsupported`, and the caller keeps its Swift path for as long as the old path exists.
///
/// Models are made per account and screen and kept by their owner (the page model), not here, so a
/// dropped screen drops its model. The factory methods are cheap.
@MainActor
final class AppCore {
    /// One core per process: runtime, HTTP client and stores are shared by every model.
    static let shared = AppCore()

    /// The raw core. Prefer the factory methods below.
    let raw: SwiftlyCore.Core

    /// The core's store (the app's UserDefaults under the old keys). Code that still reads a key the core
    /// also writes (the unsent play reports) goes through it, so it sees a write that is still on its way.
    let store = UserDefaultsKeyValueStore()

    /// Language code of the UI (`de`, `en`, `ru`), as the core's wording tables expect it.
    nonisolated static var language: String {
        Bundle.main.preferredLocalizations.first.map { String($0.prefix(2)) } ?? "en"
    }

    /// Why a model could not be made.
    enum Unavailable: Error {
        /// No session, or a server kind the core does not serve yet (Plex).
        case account
    }

    /// The core's own network. A debug build can close it for a self-test or a test (``NetworkLock``).
    private static func network() -> URLSessionConfiguration {
        let configuration = URLSessionHttpClient.defaultConfiguration()
        #if DEBUG
        configuration.protocolClasses = [NetworkLock.self] + (configuration.protocolClasses ?? [])
        #endif
        return configuration
    }

    /// The stores are the app's own: same Keychain service and UserDefaults keys as the Swift code
    ///.
    private init() {
        // The core's own texts (Seerr errors, sign-in, library names) speak the app's language, not its German keys (A21).
        _ = SwiftlyCore.setAppLanguage(tag: Self.language)
        let platform = AppPlatform(name: AppModel.deviceName)
        raw = SwiftlyCore.Core(
            platform: platform, secrets: KeychainSecretStore(service: ProofIsolation.keychainService()),
            store: store,
            // The user's own gateway headers go to the own server, like every other request of the app.
            http: URLSessionHttpClient(
                configuration: Self.network(),
                prepare: {
                    TestPublicHosts.stopBeforeRealPlex($0.url)
                    $0.ownHeadersSet()
                },
                // Pictures that failed while the server was away come back, also on a page that has all its titles.
                returned: { Task { @MainActor in ServerReturn.shared.happened() } }))
        // The core knows the own headers too: a request it is led on with to the own server's new address keeps them.
        OwnHeaders.follow { SwiftlyCore.legacyOwnHeadersLoad(panel: String(decoding: $0, as: UTF8.self)) }
        // What the core takes from the saved settings (the core's own switches: empty series, delete lock) counts from the
        // first list on: the settings page is not needed for a saved value to apply after a relaunch.
        applyStoredSettings(store: UserDefaultsSettingsStore())
        // Before the first report: the core tells the server about this device at the start of every film.
        raw.setSwiftlyConnect(on: UserDefaults.standard.object(forKey: "swiftlyConnect") as? Bool ?? true)
        // A Plex picture that is not on the device waits until the core knows where the server is asked.
        HeldPicture.settle { url in
            (try? await SwiftlyCore.settledPicture(address: url.absoluteString)).flatMap { URL(string: $0) }
        }
        // From here on every change of network reaches the core.
        CurrentNetwork.watch()
        // Track and file lines name languages in the device's language, as `TrackLabel.language` always did.
        // The server's device list shows the app's own version, as the Swift clients always sent it.
        raw.setClientVersion(version: VersionNumber.outBundle)
        raw.setLanguageNames(names: platform)
        // The guide ruler, day cuts and programme times count in the device's zone (DST included).
        raw.setTimeZone(zone: DeviceTimeZone())
        #if os(tvOS)
        // The TV's tiles are larger than a phone's: posters 600 high, wide pictures 900, what its tiles always asked for.
        raw.setTileImageSizes(posterHeight: 600, backdropWidth: 900)
        // A TV: the core's home steps show genres as their own rows, never as chips, whatever the stored choice says.
        raw.setDeviceIsTv(tv: true)
        #endif
    }

    // MARK: Account

    /// The account the core works with, or `nil` (no session, Plex).
    func account(_ session: Session?) -> SwiftlyCore.AccountRef? {
        session.flatMap { SwiftlyCore.AccountRef($0) }
    }

    private var plexRoutes: [SwiftlyCore.AccountRef: SwiftlyCore.PlexRoute] = [:]

    /// The core's way to the server of a Plex account, for what the app still asks or builds itself.
    func plexRoute(_ session: Session) -> SwiftlyCore.PlexRoute? {
        guard let account = account(session) else { return nil }
        if let known = plexRoutes[account] { return known }
        guard let made = try? raw.plexRoute(account: account) else { return nil }
        plexRoutes[account] = made
        return made
    }

    fileprivate func required(_ session: Session?) throws -> SwiftlyCore.AccountRef {
        guard let account = account(session) else { throw Unavailable.account }
        return account
    }

    // MARK: Screens (one model each; the page keeps it)

    func home(session: Session?, prefs: HomePrefs) throws -> SwiftlyCore.HomeModel {
        SwiftlyCore.HomeModel(
            vm: try raw.homeVmWith(account: try required(session), locale: Self.language, prefs: prefs))
    }

    func library(session: Session?, spec: SwiftlyCore.LibrarySpec) throws -> SwiftlyCore.LibraryModel {
        SwiftlyCore.LibraryModel(
            vm: try raw.libraryVm(account: try required(session), locale: Self.language, spec: spec))
    }

    /// The subtitle search of a title; `nil` where the server has none (Plex, signed out).
    func subtitleSearch(session: Session?, itemID: String, language: String) -> SwiftlyCore.SubtitleSearchVm? {
        guard let account = account(session), subtitleSearchOffered(account: account) else { return nil }
        return try? raw.subtitleSearchVm(account: account, locale: Self.language, itemId: itemID, subtitleLanguage: language)
    }

    /// The server management page of the signed-in Jellyfin administrator (the core refuses other servers).
    func serverAdmin(session: Session?) throws -> SwiftlyCore.ServerAdminModel {
        SwiftlyCore.ServerAdminModel(vm: try raw.serverAdminVm(account: try required(session), locale: Self.language))
    }

    /// The log files of that server.
    func serverLogs(session: Session?) throws -> SwiftlyCore.ServerLogsModel {
        SwiftlyCore.ServerLogsModel(vm: try raw.serverLogsVm(account: try required(session), locale: Self.language))
    }

    func search(session: Session?) throws -> SwiftlyCore.SearchModel {
        SwiftlyCore.SearchModel(vm: try raw.searchVm(account: try required(session), locale: Self.language))
    }

    func detail(session: Session?, tile: SwiftlyCore.Tile) throws -> SwiftlyCore.DetailModel {
        SwiftlyCore.DetailModel(
            vm: try raw.detailVm(account: try required(session), locale: Self.language, tile: tile))
    }

    func series(session: Session?, tile: SwiftlyCore.Tile, spec: SwiftlyCore.SeriesSpec) throws
        -> SwiftlyCore.SeriesModel
    {
        SwiftlyCore.SeriesModel(
            vm: try raw.seriesVm(account: try required(session), locale: Self.language, tile: tile, spec: spec))
    }

    /// Asks the series behind a pressed tile ahead (the page that opens a moment later has seasons and episodes in frame 1).
    func warmSeries(session: Session?, id: String) {
        guard let account = account(session), !id.isEmpty else { return }
        raw.warmSeries(account: account, locale: Self.language, seriesId: id)
    }

    /// The head picture address the page of this title will ask for (nil while nothing names one yet).
    func headPictureAhead(session: Session?, item: Item) -> URL? {
        guard let account = account(session) else { return nil }
        return raw.headPictureAhead(account: account, locale: Self.language, tile: SwiftlyCore.Tile(standIn: item))
            .flatMap { URL(string: $0) }
    }

    /// The person page of a cast entry; `origin` is the title the tap came from.
    func person(session: Session?, person: Person, origin: String?, seerr: SeerrPersonRef? = nil) throws
        -> SwiftlyCore.PersonController
    {
        let info = SwiftlyCore.PersonInfo(
            id: person.id, name: person.name, role: person.role, kind: person.type, imageTag: person.primaryImageTag,
            tmdb: seerr?.tmdb, imageUrl: seerr?.portrait?.absoluteString)
        return SwiftlyCore.PersonController(
            model: try raw.personModel(
                account: try required(session), locale: Self.language, person: info, origin: origin))
    }

    /// A video playlist page; `art` is the section (`Movie`/`Series`) or `nil` for everything.
    func playlist(session: Session?, playlist: Item, art: String?) throws -> SwiftlyCore.PlaylistController {
        SwiftlyCore.PlaylistController(
            model: try raw.playlistModel(
                account: try required(session), locale: Self.language,
                playlist: SwiftlyCore.Tile(standIn: playlist), art: art))
    }

    /// Saved accounts and every way to add one (sign-in, Quick Connect, extra server, switch/remove, Plex),
    /// over the same Keychain entries as `ServerBundles` (`konten`, `konten.emby`, `konten.plex`).
    func accounts() throws -> SwiftlyCore.AccountsModel {
        try raw.accountsModel(deviceId: AppModel.deviceID, locale: Self.language)
    }

    /// The report queue of the player screens for the signed-in account (`AppModel.reportStart/Progress/Stopped`).
    func playReporter(session: Session) throws -> SwiftlyCore.PlayReporter {
        try raw.playReporter(
            account: try required(session), locale: Self.language, accountKey: session.storageAccount)
    }

    /// The player of a server title over the app's own report queue (`CorePlaybackBackend`).
    func playerShared(
        session: Session, start: SwiftlyCore.PlayerStart, prefs: SwiftlyCore.PlayerPrefs,
        engine: SwiftlyCore.PlayerEngine, reporter: SwiftlyCore.PlayReporter
    ) throws -> SwiftlyCore.PlayerModel {
        SwiftlyCore.PlayerModel(
            vm: try raw.playerVmShared(
                owner: SwiftlyCore.PlayerAccount(
                    account: try required(session), key: session.storageAccount, locale: Self.language),
                start: start, prefs: prefs, engine: engine, reporter: reporter))
    }

    func player(
        session: Session?, start: SwiftlyCore.PlayerStart, prefs: SwiftlyCore.PlayerPrefs,
        engine: SwiftlyCore.PlayerEngine
    ) throws -> SwiftlyCore.PlayerModel {
        // The key the app files unsent stops under (`storageAccount`), so `pendingSubmit` finds them.
        SwiftlyCore.PlayerModel(
            vm: try raw.playerVmKeyed(
                account: try required(session), accountKey: session?.storageAccount ?? "",
                locale: Self.language, start: start, prefs: prefs, engine: engine))
    }

    /// Settings read and write the `@AppStorage` keys themselves (`UserDefaultsSettingsStore` over
    /// `UserDefaults.standard`), so the screens and the core always agree.
    func settings(facts: SwiftlyCore.SettingsFacts) -> SwiftlyCore.SettingsModel {
        SwiftlyCore.SettingsModel(
            vm: raw.settingsVmNative(store: UserDefaultsSettingsStore(), locale: Self.language, facts: facts))
    }

    func downloads(host: SwiftlyCore.DownloadHost, onlyOverWlan: Bool, nextAuto: Bool) -> SwiftlyCore.DownloadsModel {
        SwiftlyCore.DownloadsModel(
            vm: raw.downloadsVm(host: host, locale: Self.language, onlyOverWlan: onlyOverWlan, nextAuto: nextAuto))
    }
}

/// The host side the core asks for: a device name and a log.
/// The device's zone for the core: minutes the local clock is ahead of UTC at an instant.
final class DeviceTimeZone: SwiftlyCore.TimeZoneSource {
    func offsetMinutes(utcMs: Int64) -> Int32 {
        Int32(TimeZone.current.secondsFromGMT(for: Date(timeIntervalSince1970: Double(utcMs) / 1000)) / 60)
    }
}

final class AppPlatform: SwiftlyCore.Platform, SwiftlyCore.LanguageNames {
    private let logger = Logger(subsystem: "de.paulherter.swiftly", category: "rust-kern")
    private let name: String

    /// The folder for disposable files is `CorePlatform`'s (`Caches/de.paulherter.swiftly/core`).
    private let folders = SwiftlyCore.CorePlatform(deviceName: "")

    init(name: String) { self.name = name }

    func cacheDir() -> String? { folders.cacheDir() }

    func deviceName() -> String { name }
    func log(line: String) {
        logger.info("\(line, privacy: .public)")
        // Seerr timings also go to swiftly.log, which `fetch-log.sh` reads from the device.
        if line.hasPrefix("[Seerr]") { AppLog.writeOut(line) }
    }

    // MARK: Language names (`LanguageNames`)

    /// **The system's name of a language in the interface language**, what `TrackLabel.language` always asked
    /// (`Locale.localizedString(forLanguageCode:)`): an English app says "German", a German one "Deutsch".
    func languageName(code: String, language: String) -> String? {
        #if DEBUG
        Self.asked.withLock { $0 += 1 }
        #endif
        return Locale(identifier: language).localizedString(forLanguageCode: code)
    }

    /// Whether the system knows the code at all (the English probe of `TrackLabel.code(of:)`).
    func knowsLanguage(code: String) -> Bool {
        #if DEBUG
        Self.asked.withLock { $0 += 1 }
        #endif
        return Locale(identifier: "en").localizedString(forLanguageCode: code) != nil
    }

    #if DEBUG
    /// How often the core asked for a language name (the soak run of the live matrix reads it).
    static let asked = OSAllocatedUnfairLock(initialState: 0)
    #endif
}

#endif

#if canImport(SwiftlyCore)
extension AppCore {
    /// Live TV of the signed-in account: the channel list over the core's `LiveTv`. The device profile and
    /// bitrate only matter once a channel is tuned into the player.
    func liveChannels(session: Session?, favourites: [String], hidden: [String])
        throws -> (live: SwiftlyCore.LiveTv, model: SwiftlyCore.LiveChannelsModel)
    {
        let live = try raw.liveTv(
            account: try required(session), locale: Self.language,
            maxStreamingBitrate: 0)
        return (live, SwiftlyCore.LiveChannelsModel(vm: live.channelsVm(localFavourites: favourites, hidden: hidden)))
    }
}
#endif
