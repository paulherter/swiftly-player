import Foundation
import JellyfinKit
import Observation
import StoreKit
import func SwiftUI.withAnimation
#if SWIFTLY_MUSIC
import class SwiftlyMusicCore.SupportController
import enum SwiftlyMusicCore.SupportPlatformKind
import struct SwiftlyMusicCore.SupportStatusInfo
#else
import class SwiftlyCore.SupportController
import enum SwiftlyCore.SupportPlatformKind
import struct SwiftlyCore.SupportStatusInfo
#endif
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

// **"Support Swiftly" in the store builds: state, watch time and the asks.**
//
// The rules (when the card and the sheet may appear, how watch time is counted)
// live in the package (`SupportPrompt`, `WatchTimeCounter`), so every platform asks
// the same way. This file only connects them to the app: the stored records, the
// player's progress, the App Store. Each platform draws its own views on top.
//
// Included in all three Apple targets, and in Swiftly Music (`SWIFTLY_MUSIC`): it sells the same plans under its own IDs.

/// `SupportStore` over `UserDefaults.standard`. The keys come from the package
/// (`SupportStorageKey`) and must never change: a renamed key loses what devices
/// have stored.
struct UserDefaultsSupportStorage: SupportStorage {
    func data(forKey key: String) -> Data? {
        UserDefaults.standard.data(forKey: key)
    }

    func setData(_ data: Data?, forKey key: String) {
        if let data {
            UserDefaults.standard.set(data, forKey: key)
        } else {
            UserDefaults.standard.removeObject(forKey: key)
        }
    }
}

/// What can be chosen on the sheet.
enum SupportChoice: Hashable {
    case monthly
    case yearly
    case lifetime
    case tip(SupportTip)

    var plan: SupportPlan {
        switch self {
        case .monthly: .monthly
        case .yearly: .yearly
        case .lifetime: .lifetime
        case .tip: .tip
        }
    }

    var productID: String {
        switch self {
        case .monthly: SupportProductID.monthly
        case .yearly: SupportProductID.yearly
        case .lifetime: SupportProductID.lifetime
        case let .tip(tip): tip.productID
        }
    }
}

/// Links the sheet shows.
enum SupportLinks {
    static let termsURL = URL(string: "https://www.apple.com/legal/internet-services/itunes/dev/stdeula/")!
    static let privacyURL = URL(string: "https://swiftlyplayer.com/privacy.html")!
}

/// What the support sheet tells the person after a purchase attempt. Never an
/// error code: what happened and what they can do.
enum SupportNotice: Equatable, Sendable {
    /// Ask to Buy or a payment that needs another step.
    case pending
    /// Closed the App Store dialog. Nothing happened, which is fine.
    case cancelled
    /// The purchase itself failed.
    case failed
    /// No connection to the App Store, or the products are not there.
    case unavailable
    /// "Restore Purchases" found nothing.
    case nothingToRestore

    var text: String {
        switch self {
        case .pending:
            String(localized: "Der Kauf wartet noch auf eine Freigabe. Sobald sie da ist, bist du dabei.")
        case .cancelled:
            String(localized: "Kein Problem, es wurde nichts gekauft.")
        case .failed:
            String(localized: "Der Kauf ist nicht durchgegangen. Versuch es gleich noch mal.")
        case .unavailable:
            String(localized: "Der App Store ist gerade nicht erreichbar. Versuch es später noch mal.")
        case .nothingToRestore:
            String(localized: "Auf diesem Apple Account haben wir keinen Kauf gefunden.")
        }
    }
}

extension SupportCopy {
    /// The text in the app's language, from the app catalog. The German sentence is
    /// the key, as for every other label.
    var localized: String {
        Bundle.main.localizedString(forKey: key, value: nil, table: nil)
    }
}

/// **StoreKit 2 for the supporter plans and the tips.** No state of its own: it answers
/// what the App Store knows, and `SupportModel` keeps the result.
///
/// The monthly plan is an auto-renewable subscription, "Forever" a non-consumable, the tips
/// are consumables. With `SKIncludeConsumableInAppPurchaseHistory` in the Info.plist,
/// `Transaction.all` also returns finished consumables, so the supporter status comes back
/// on a new device or after a reinstall without any server of our own. What the history
/// means is decided in the package (`SupportStandingResolver`), where it is tested.
enum SupportStoreKit {
    static func products() async throws -> [String: Product] {
        let found = try await Product.products(for: SupportProductID.all)
        return Dictionary(found.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    }

    /// The App Store's history of our products, reduced to what the standing needs.
    static func records() async -> [SupportPurchaseRecord] {
        var current = Set<UInt64>()
        for await entry in Transaction.currentEntitlements {
            if case let .verified(transaction) = entry { current.insert(transaction.id) }
        }
        var result: [SupportPurchaseRecord] = []
        for await entry in Transaction.all {
            guard case let .verified(transaction) = entry,
                  SupportProductID.plan(for: transaction.productID) != nil else { continue }
            result.append(record(transaction, current: current.contains(transaction.id)))
        }
        return result
    }

    static func record(_ transaction: Transaction, current: Bool) -> SupportPurchaseRecord {
        SupportPurchaseRecord(productID: transaction.productID,
                              purchaseDate: transaction.purchaseDate,
                              originalPurchaseDate: transaction.originalPurchaseDate,
                              expirationDate: transaction.expirationDate,
                              isRevoked: transaction.revocationDate != nil,
                              isCurrentEntitlement: current)
    }

    /// Whether the monthly plan renews by itself; `nil` when the App Store does not say.
    static func willAutoRenew(_ product: Product?) async -> Bool? {
        guard let statuses = try? await product?.subscription?.status else { return nil }
        for status in statuses {
            if case let .verified(info) = status.renewalInfo { return info.willAutoRenew }
        }
        return nil
    }

    /// Only our products are ours to finish; anything else is left alone.
    static func isOurs(_ transaction: Transaction) -> Bool {
        SupportProductID.plan(for: transaction.productID) != nil
    }
}

/// **One holder for the whole app**, like `AppModel.only`.
@MainActor
@Observable
final class SupportModel {
    static let shared = SupportModel()

    enum ProductsState: Equatable {
        case idle, loading, ready, unavailable
    }

    /// What this app's own store (or its connected licence) says. Only this is passed on to our other app.
    private(set) var status: SupportStatus
    /// What our other app on this device says (`PassedOn`): bought there, it counts here too.
    private(set) var other: PassedOn?
    private(set) var products: [String: Product] = [:]
    private(set) var productsState: ProductsState = .idle
    /// The purchase that is running; the sheet shows progress on it.
    private(set) var purchasing: SupportChoice?
    /// What kind of support this device has, for the status on the profile.
    private(set) var plan: SupportPlan?
    /// The end of the paid period of the monthly plan, as the App Store last said.
    private(set) var renewsOn: Date?
    /// Whether the monthly plan renews by itself; `false` means it ends on `renewsOn`.
    private(set) var autoRenews: Bool?
    private(set) var restoring = false
    var notice: SupportNotice?
    /// After a purchase (or a late approval) the sheet shows the thank-you page.
    var showsThanks = false
    /// The page has nothing (more) to sell: a purchase just went through, or this person supports already.
    var showsDone: Bool { showsThanks || (isSupporter && purchasing == nil) }
    /// The support sheet (iPhone, iPad, Mac) or page (Apple TV) is open. Every
    /// entry point sets this one flag; the root view presents it.
    var presented = false
    /// The profile (or the watchlist) lies over the app as a sheet or cover of its own: the support page then hangs on that one
    /// (`PlaceSheetHost` sets it). From the root the system cannot present a second page past it.
    var overPlace = false
    /// The card at the end of the home page.
    private(set) var cardVisible = false
    #if DEBUG
    /// **Debug builds only: simulated purchases.** Off unless switched on in Settings →
    /// Swiftly → Preview; with it on, no StoreKit call is made and a tap on "Support" waits
    /// a moment and completes the purchase on this device.
    var simulatePurchases: Bool = UserDefaults.standard.bool(forKey: "support.debug.simulatePurchases") {
        didSet { UserDefaults.standard.set(simulatePurchases, forKey: "support.debug.simulatePurchases") }
    }
    /// The sheet shows the "prices not available" state instead of the prices.
    var forcePricesUnavailable = false
    #endif

    /// The rules and the stored records (status, usage, ask history, watch time) are the core's
    /// `SupportModel`, over the same `UserDefaults` keys as before. The purchase plan is not in the core:
    /// `plans` reads and writes just that one key.
    @ObservationIgnored private let core = SupportController(model: AppCore.shared.raw.supportModel())
    @ObservationIgnored private let plans = SupportStore(storage: UserDefaultsSupportStorage())
    @ObservationIgnored private let launchedAt = Date.now
    @ObservationIgnored private var started = false
    @ObservationIgnored private var updates: Task<Void, Never>?
    /// A purchase completed while no support page was open (Ask to Buy approved
    /// later, bought on another device): the next visit starts with the thank-you.
    @ObservationIgnored private var thanksPending = false
    /// The sheet was opened by the rules, not by a tap; counted once it appears.

    /// The app ran on this device before this launch (a first launch was recorded). Tells
    /// "What's New" an update apart from a fresh install.
    @ObservationIgnored private(set) var usedBeforeThisLaunch = false

    private init() {
        status = Self.status(core.status)
        other = PassedOnShelf.load()
        usedBeforeThisLaunch = plans.usage.firstLaunch != nil
        plan = plans.plan
        LookStore.shared.setSupporter(isSupporter)
    }

    static var platformKind: SupportPlatformKind {
        #if os(tvOS)
        .appleTv
        #elseif os(macOS)
        .mac
        #else
        ProcessInfo.processInfo.isMacCatalystApp ? .mac : (UIDevice.current.userInterfaceIdiom == .pad ? .iPad : .iPhone)
        #endif
    }

    private static func status(_ info: SupportStatusInfo) -> SupportStatus {
        guard info.supporter else { return .none }
        return .supporter(
            source: info.source == "key" ? .key : .store, since: info.since.map { Date(timeIntervalSince1970: $0) })
    }

    private static func info(_ status: SupportStatus) -> SupportStatusInfo {
        guard case let .supporter(source, since) = status else {
            return SupportStatusInfo(supporter: false, source: nil, since: nil)
        }
        return SupportStatusInfo(supporter: true, source: source.rawValue, since: since?.timeIntervalSince1970)
    }

    static var platform: SupportPlatform {
        #if os(tvOS)
        .appleTV
        #elseif os(macOS)
        .mac
        #else
        ProcessInfo.processInfo.isMacCatalystApp ? .mac : (UIDevice.current.userInterfaceIdiom == .pad ? .iPad : .iPhone)
        #endif
    }

    /// Bought here, or in our other app on this device.
    var isSupporter: Bool { status.isSupporter || boughtInOtherApp }

    /// Supports through our other app alone.
    var boughtInOtherApp: Bool { !status.isSupporter && other?.counts(at: .now) == true }

    /// The plan to show: this app's own, else the one of our other app.
    var shownPlan: SupportPlan? {
        guard boughtInOtherApp else { return plan }
        return switch other?.plan {
        case .monthly: .monthly
        case .yearly: .yearly
        case .lifetime, nil: .lifetime
        }
    }

    /// The App Store sells the support to this app. Not to the Mac app that is loaded outside of it (`DirectMac`): there no
    /// entry, card or page that ends in a purchase may appear, and no StoreKit call is made.
    #if SWIFTLY_MUSIC
    #if SWIFTLY_DIRECT
    static let sells = false
    #else
    static let sells = true
    #endif
    /// What waits for a purchase in Swiftly Music (a look to keep); set by its support page.
    @ObservationIgnored var onPurchase: () -> Void = {}
    #else
    static let sells = !DirectMac.on
    #endif

    private func purchaseCompleted() {
        #if SWIFTLY_MUSIC
        onPurchase()
        #else
        SupportFlow.shared.purchaseCompleted()
        #endif
    }

    /// When the support began, for the line on the profile.
    var supporterSince: Date? {
        if case let .supporter(_, since) = status { since } else { nil }
    }

    /// The price as the App Store formats it for this storefront; `nil` until it is known.
    func price(_ choice: SupportChoice) -> String? {
        #if DEBUG
        if simulatePurchases { return Self.placeholderPrice(choice) }
        #endif
        return products[choice.productID]?.displayPrice
    }

    /// The prices could not be loaded (offline, purchases off): the sheet says so and offers a retry.
    var pricesUnavailable: Bool {
        #if DEBUG
        if forcePricesUnavailable { return true }
        if simulatePurchases { return false }
        #endif
        return productsState == .unavailable
    }

    /// The prices are on screen (and the buttons may work).
    var pricesReady: Bool {
        #if DEBUG
        if simulatePurchases { return !forcePricesUnavailable }
        #endif
        return productsState == .ready && !pricesUnavailable
    }

    /// Whether the store has this choice. Until the prices are in, every plan keeps its place.
    func offers(_ choice: SupportChoice) -> Bool { !pricesReady || price(choice) != nil }

    var watchedHours: Int { Int(core.watchedHours) }

    // MARK: Start

    /// Once per app start: first launch, the App Store listener, the status from
    /// the purchase history.
    func start() {
        guard !started else { return }
        started = true
        try? core.recordLaunch(now: Date.now.timeIntervalSince1970)
        Task { await lookAround() }
        // No App Store, no purchase history: the stored standing stays as it is.
        guard Self.sells else {
            #if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
            Task { await ReceiveRun.shared.check() }
            #endif
            return observeLifecycle()
        }
        updates = Task { [weak self] in
            for await update in Transaction.updates {
                await self?.handle(update)
            }
        }
        Task {
            for await entry in Transaction.unfinished {
                await handle(entry)
            }
            await refreshStatus()
            #if SWIFTLY_SHARE
            #if DEBUG
            // A test proof stands for the purchase, so the device counts as a supporter's.
            if ProcessInfo.processInfo.environment["SWIFTLY_TEST_PASS_PROOF"] != nil { debugMarkSupporter() }
            #endif
            if isSupporter { await ShareRun.shared.renew() }
            #endif
        }
        observeLifecycle()
    }

    /// Has something been bought in our other app, or has it ended there? Asked at the start, when the app comes back to the
    /// front and before anything is sold.
    func lookAround() async {
        #if DEBUG
        if simulatePurchases { return }
        #endif
        let found = await PassedOnWriter.shared.read()
        if let found, found != other {
            other = found
            PassedOnShelf.save(found)
        }
        // Also without a new note: one that ran out while the app was open stops counting here.
        guard LookStore.shared.isSupporter != isSupporter else { return }
        LookStore.shared.setSupporter(isSupporter)
        if isSupporter { cardVisible = false } else { Task { await LookIcon.restore() } }
    }

    /// Reads the purchase history. A device that has nothing in it keeps its
    /// stored status: the record is the cache, the history the proof.
    func refreshStatus() async {
        #if DEBUG
        if simulatePurchases { return }
        #endif
        let standing = SupportStandingResolver.resolve(await SupportStoreKit.records(), now: .now)
        switch standing {
        case let .active(plan, since, renews):
            self.plan = plan
            plans.plan = plan
            renewsOn = renews
            autoRenews = plan.renews ? await SupportStoreKit.willAutoRenew(products[plan == .yearly ? SupportProductID.yearly : SupportProductID.monthly]) : nil
            if status != .supporter(source: .store, since: since) {
                setStatus(.supporter(source: .store, since: since))
            }
        case .ended:
            renewsOn = nil
            autoRenews = nil
            if case .supporter(.store, _) = status {
                plan = nil
                plans.plan = nil
                setStatus(.none)
            }
        case .unknown:
            break
        }
        passOn()
        #if SWIFTLY_SHARE
        // Bought here or through the family: only an own purchase connects devices.
        await ShareRun.shared.purchases()
        #endif
    }

    /// Without a store the support comes from a phone: the page shows a code instead of the plans.
    static var pairs: Bool {
        #if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
        true
        #else
        false
        #endif
    }

    #if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
    /// The support a phone gave this Mac. `thank`: it came just now, on the open page.
    func received(_ plan: SupportPlan, since: Date, thank: Bool) {
        self.plan = plan
        plans.plan = plan
        if status != .supporter(source: .key, since: since) { setStatus(.supporter(source: .key, since: since)) }
        guard thank else { return }
        showsThanks = true
        purchaseCompleted()
    }

    /// It ended, or was taken away on the phone.
    func receivedEnded() {
        guard case .supporter(.key, _) = status else { return }
        plan = nil
        plans.plan = nil
        setStatus(.none)
    }
    #endif

    #if SWIFTLY_SHARE
    /// Whether the profile offers "Verbundene Geräte".
    var connectsDevices: Bool { isSupporter && plan != .tip && ShareRun.shared.gives }
    #endif

    /// Notes for our other app on this device what counts here now (`PassedOn`). Nothing waits for it, and a simulated
    /// purchase is never written.
    func passOn() {
        #if DEBUG
        if simulatePurchases { return }
        #endif
        // Only what this app's own store said.
        guard Self.sells else { return }
        // A tip is a thank-you, not support. Support without a known plan says nothing yet.
        let supports = status.isSupporter && plan != .tip
        let kind: PassedOn.Plan? = switch plan {
        case .monthly: .monthly
        case .yearly: .yearly
        case .lifetime: .lifetime
        case .tip, nil: nil
        }
        guard !supports || kind != nil else { return }
        let looks = LookStore.shared
        let saved = looks.saved
        Task.detached(priority: .utility) { [renewsOn, owned = Array(looks.owned)] in
            await PassedOnWriter.shared.write(supporter: supports, plan: kind, renews: renewsOn, owned: owned,
                                              selection: saved == .original ? nil : saved)
        }
    }

    private func setStatus(_ new: SupportStatus) {
        status = new
        try? core.setStatus(Self.info(new))
        if isSupporter { cardVisible = false }
        LookStore.shared.setSupporter(isSupporter)
        // Refunded or expired: a look's own app icon goes back with the look.
        if !isSupporter { Task { await LookIcon.restore() } }
        AppLog.writeOut("[Support] Status: \(new.isSupporter ? "Unterstuetzer" : "keiner")")
    }

    /// A transaction from outside a purchase in this sheet: Ask to Buy approved,
    /// bought on another device, a renewal, a refund.
    private func handle(_ update: VerificationResult<Transaction>) async {
        guard case let .verified(transaction) = update else {
            // Never counted, but finished, so it does not come back on every launch.
            if case let .unverified(transaction, error) = update, SupportStoreKit.isOurs(transaction) {
                AppLog.writeOut("[Support] Unbestaetigte Transaktion: \(error)")
                await transaction.finish()
            }
            return
        }
        guard SupportStoreKit.isOurs(transaction) else { return }
        let wasSupporter = isSupporter
        await refreshStatus()
        if transaction.revocationDate == nil, isSupporter, !wasSupporter {
            notice = nil
            showsThanks = true
            thanksPending = true
            purchaseCompleted()
        }
        await transaction.finish()
    }

    // MARK: Products and purchases

    /// Loads the prices. Called when the sheet opens; `retry` asks again after a failure.
    func loadProducts(retry: Bool = false) async {
        guard Self.sells else { productsState = .unavailable; return }
        #if DEBUG
        if simulatePurchases { return }
        #endif
        guard productsState != .loading, productsState != .ready || retry else { return }
        productsState = .loading
        do {
            let found = try await SupportStoreKit.products()
            products = found
            // Monthly and forever must be there; a sheet with half the offer would be a trap. The year is shown once the App
            // Store has it (`offers`).
            let complete = found[SupportProductID.monthly] != nil && found[SupportProductID.lifetime] != nil
            productsState = complete ? .ready : .unavailable
            if !complete { AppLog.writeOut("[Support] Produkte unvollstaendig: \(found.keys.sorted())") }
        } catch {
            AppLog.writeOut("[Support] Produkte nicht geladen: \(error)")
            productsState = .unavailable
        }
        if productsState == .ready { await refreshStatus() }
    }

    /// Buys one plan or tip. `purchase` is SwiftUI's `PurchaseAction`, which brings the
    /// window or scene the App Store dialog belongs to.
    func buy(_ choice: SupportChoice,
             with purchase: (Product) async throws -> Product.PurchaseResult) async {
        guard Self.sells, purchasing == nil else { return }
        // Nobody pays twice: bought a moment ago in our other app, the page says so instead. A tip is no plan.
        if choice.plan != .tip {
            await lookAround()
            guard !isSupporter, purchasing == nil else { return }
        }
        notice = nil
        #if DEBUG
        if simulatePurchases {
            purchasing = choice
            try? await Task.sleep(for: .seconds(1.6))
            purchasing = nil
            debugCompletePurchase(choice.plan)
            purchaseCompleted()
            return
        }
        #endif
        guard let product = products[choice.productID] else {
            notice = .unavailable
            return
        }
        purchasing = choice
        defer { purchasing = nil }
        do {
            switch try await purchase(product) {
            case let .success(.verified(transaction)):
                // A tip is a thank-you only; it never changes the standing.
                if choice.plan != .tip {
                    plan = choice.plan
                    plans.plan = choice.plan
                    setStatus(.supporter(source: .store, since: transaction.purchaseDate))
                }
                await transaction.finish()
                await refreshStatus()
                showsThanks = true
                // Closed while the App Store dialog ran: the thank-you waits for the next visit.
                if !presented { thanksPending = true }
                // A tip unlocks no look either; a look waiting for it stays waiting.
                if choice.plan != .tip { purchaseCompleted() }
            case let .success(.unverified(transaction, error)):
                AppLog.writeOut("[Support] Unbestaetigter Kauf: \(error)")
                await transaction.finish()
                notice = .failed
            case .pending:
                notice = .pending
            case .userCancelled:
                notice = .cancelled
            @unknown default:
                notice = .failed
            }
        } catch StoreKitError.userCancelled {
            notice = .cancelled
        } catch StoreKitError.networkError, StoreKitError.notAvailableInStorefront {
            notice = .unavailable
        } catch {
            AppLog.writeOut("[Support] Kauf fehlgeschlagen: \(error)")
            notice = .failed
        }
    }

    /// "Restore Purchases". Shows an Apple sign-in, hence only on a tap.
    func restore() async {
        guard Self.sells, !restoring else { return }
        restoring = true
        notice = nil
        defer { restoring = false }
        #if DEBUG
        if simulatePurchases {
            if !isSupporter { notice = .nothingToRestore }
            return
        }
        #endif
        do {
            try await AppStore.sync()
        } catch StoreKitError.userCancelled {
            return
        } catch {
            AppLog.writeOut("[Support] Wiederherstellen fehlgeschlagen: \(error)")
            notice = .unavailable
            return
        }
        let wasSupporter = isSupporter
        await refreshStatus()
        if isSupporter {
            if !wasSupporter {
                showsThanks = true
                purchaseCompleted()
            }
        } else {
            notice = .nothingToRestore
        }
    }

    /// Opens the sheet from any entry point: header heart, settings row, card.
    ///
    /// **If the flag is already set, it is set again.** A sheet SwiftUI could not show
    /// (something else was presented at that moment) leaves the flag true without a
    /// sheet; setting it once more would change nothing, and every entry would be dead.
    func open() {
        prepare()
        if presented {
            presented = false
            Task { presented = true }
        } else {
            presented = true
        }
    }

    /// A fresh visit: no old notice; a thank-you that arrived meanwhile comes first.
    /// For pages that present themselves (the Apple TV settings entry).
    func prepare() {
        Task { await lookAround() }
        notice = nil
        showsThanks = thanksPending
        thanksPending = false
    }

    /// Closing the sheet keeps nothing half-done for the next time.
    func closed() {
        notice = nil
        showsThanks = false
        thanksPending = false
    }

    // MARK: Watch time

    /// From `AppModel.reportProgress`, every few seconds while a title is open.
    func playbackProgress(isPlaying: Bool) {
        try? core.playbackProgress(isPlaying: isPlaying, at: Date.now.timeIntervalSince1970)
    }

    /// The title ended or the player closed.
    func playbackStopped() {
        try? core.playbackStopped(at: Date.now.timeIntervalSince1970)
    }

    /// The app goes to the background: whatever was counted is stored now, a
    /// frozen app may never come back to do it.
    private func observeLifecycle() {
        #if os(macOS)
        let name = NSApplication.willTerminateNotification
        #else
        let name = UIApplication.didEnterBackgroundNotification
        #endif
        NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { SupportModel.shared.playbackStopped() }
        }
        #if !os(macOS)
        NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { _ = Task { await SupportModel.shared.lookAround() } }
        }
        #endif
    }

    // MARK: The asks

    /// **Decides whether the support notice at the top of Home shows, by the rules in the core**
    /// (`SupportPrompt`: 14 days after the first launch, then at most every 60 days, never for supporters). Called a
    /// minute after launch, when the player closes and when the app comes back to the front; never during playback
    /// (`isPlaying` is the open player, paused or not). There is no popup: the sheet opens only when the person taps
    /// "Unterstützen" on the notice or the heart.
    func evaluate(isPlaying: Bool) {
        guard Self.sells, !cardVisible else { return }
        let now = Date.now.timeIntervalSince1970
        let decision = core.decide(
            now: now, isPlaying: isPlaying,
            secondsSinceLaunch: Date.now.timeIntervalSince(launchedAt), platform: Self.platformKind,
            utcOffset: Int64(TimeZone.current.secondsFromGMT()))
        guard decision.showsCard else { return }
        // Recorded the moment it appears: closing it needs no answer, the next one is 60 days away.
        try? core.recordNoticeShown(now: now)
        // Fades in and the rails below glide down with it, instead of jumping.
        withAnimation(Theme.reveal) { cardVisible = true }
    }

    /// The close button on the notice.
    func closeCard() {
        cardVisible = false
    }

}

#if DEBUG
// MARK: - Preview (debug builds only)

extension SupportModel {
    /// Shows the notice at the top of the home page without the days of use.
    func debugShowCard() {
        if isSupporter { setStatus(.none) }
        cardVisible = true
    }

    /// Opens the sheet straight on the thank-you page.
    func debugShowThanks() {
        thanksPending = true
        open()
    }

    /// Supporter status without a purchase (key source, so the store history leaves it alone).
    func debugMarkSupporter() {
        plans.plan = .lifetime
        plan = .lifetime
        setStatus(.supporter(source: .key, since: .now))
    }

    /// The simulated purchase is through: supporter, with its plan, and the thank-you page.
    /// Source `.key`, so the store history leaves the status alone.
    func debugCompletePurchase(_ plan: SupportPlan) {
        plans.plan = plan
        self.plan = plan
        renewsOn = plan.renews ? Calendar.current.date(byAdding: plan == .yearly ? .year : .month, value: 1, to: .now) : nil
        autoRenews = plan.renews ? true : nil
        notice = nil
        setStatus(.supporter(source: .key, since: .now))
        showsThanks = true
    }

    static func placeholderPrice(_ choice: SupportChoice) -> String {
        switch choice {
        case .monthly: "2,99 €"
        case .yearly: "19,99 €"
        case .lifetime: "49,99 €"
        case let .tip(tip): tip == .coffee ? "1,99 €" : tip == .cake ? "4,99 €" : "9,99 €"
        }
    }

    /// Back to the state of a fresh install: no status, no ask history, regular icon.
    func debugReset() {
        other = nil
        plans.plan = nil
        plan = nil
        renewsOn = nil
        autoRenews = nil
        purchasing = nil
        forcePricesUnavailable = false
        setStatus(.none)
        plans.promptHistory = SupportPromptHistory()
        cardVisible = false
        notice = nil
        showsThanks = false
        thanksPending = false
        Task { await LookIcon.restore() }
    }
}
#endif
