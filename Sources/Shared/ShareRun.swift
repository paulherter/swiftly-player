// Compiled only with the switch (project.yml, `SWIFTLY_SHARE_FLAG`, Debug builds): a store build does not contain it.
#if SWIFTLY_SHARE
import Foundation
import JellyfinKit
import StoreKit
import SwiftlyCore

// Connecting a supporter's own devices, for every Apple platform: the purchases that prove it and one holder over the core's
// `ShareModel`. The pages are the platform's (`ShareViews`, `TVShare`).

struct ConnectedDevicesRoute: Hashable {}

// MARK: - Purchases

enum ShareStoreKit {
    /// The plans count, tips do not.
    private static let plans = [SupportProductID.monthly, SupportProductID.lifetime]

    /// All current purchases of a plan, the running ones first; behind them a plan that ended (`Transaction.latest`), so
    /// the service recognises the same supporter after a new purchase. Empty: nothing runs on this account.
    static func purchases() async -> [SwiftlyCore.SharePurchase] {
        #if DEBUG
        // Proof runs against the local service bring its own test purchase; it knows no purchase of a simulator.
        if let made = ProcessInfo.processInfo.environment["SWIFTLY_TEST_PASS_PROOF"] { return [.apple(transaction: made)] }
        #endif
        var running: [SwiftlyCore.SharePurchase] = []
        var seen = Set<String>()
        for await entry in Transaction.currentEntitlements {
            guard let own = own(entry) else { continue }
            running.append(.apple(transaction: entry.jwsRepresentation))
            seen.insert(own.productID)
        }
        guard !running.isEmpty else { return [] }
        for id in plans where !seen.contains(id) {
            guard let entry = await Transaction.latest(for: id), own(entry) != nil else { continue }
            running.append(.apple(transaction: entry.jwsRepresentation))
        }
        return running
    }

    /// A verified plan bought by this person (family sharing does not count).
    private static func own(_ entry: VerificationResult<Transaction>) -> Transaction? {
        guard case let .verified(transaction) = entry, plans.contains(transaction.productID),
              transaction.ownershipType == .purchased else { return nil }
        return transaction
    }
}

// MARK: - Words

/// The sentences of these pages. They stand in a table of their own (`Share.xcstrings`), which a build without the switch
/// does not contain; `project.yml` leaves the file out.
enum ShareWords {
    static var devices: String { String(localized: "Verbundene Geräte", table: "Share") }
    static var connect: String { String(localized: "Gerät verbinden", table: "Share") }
    static var none: String { String(localized: "Noch kein Gerät verbunden", table: "Share") }
    static var noneText: String { String(localized: "Hol dir deine Looks und Icons auch auf deinen anderen Geräten.", table: "Share") }
    static var typeCode: String { String(localized: "Tipp den Code ein, den dein anderes Gerät zeigt.", table: "Share") }
    static var removal: String {
        String(localized: "Das Gerät verliert dann seine Looks und Icons. Das kann bis zu 30 Tage dauern. Du kannst es jederzeit neu verbinden.",
               table: "Share")
    }

    static func since(_ seconds: Double) -> String {
        String(localized: "Verbunden am \(SwiftlyCore.ShareText.day(seconds))", table: "Share")
    }

    static func has(_ name: String) -> String {
        String(localized: "\(name) hat jetzt deine Looks und Icons.", table: "Share")
    }

    /// The line under "Dieses Gerät verbinden?": which device, and what it takes the place of.
    static func question(_ name: String, _ replaces: Double?) -> String {
        guard let replaces else { return name }
        return String(localized: "\(name). Es ersetzt das Gerät, das du am \(SwiftlyCore.ShareText.day(replaces)) verbunden hast.",
                      table: "Share")
    }
}

// MARK: - Model

/// One holder for the app, over the core's model.
@MainActor
@Observable
final class ShareRun {
    static let shared = ShareRun()

    private(set) var step: SwiftlyCore.ShareStep = .idle
    private(set) var devices: SwiftlyCore.SharedDevices = .loading
    /// This person bought a plan themselves. Support that came through family sharing keeps its looks and icons but connects
    /// nothing, so the profile has no row for it.
    private(set) var gives = false
    @ObservationIgnored private let core = try? AppCore.shared.raw.shareModel(locale: AppCore.language)
    /// Raised when the page closes: a late answer does not come back onto it.
    @ObservationIgnored private var turn = 0
    @ObservationIgnored private var visit = 0
    /// The field's text as last handled: a ninth character, cut off again, does not send the same code once more.
    @ObservationIgnored private var last = ""

    /// The current purchases, asked anew every time. What they say about the row in the profile is kept.
    @discardableResult
    func purchases() async -> [SwiftlyCore.SharePurchase] {
        let found = await ShareStoreKit.purchases()
        if gives == found.isEmpty { gives = !found.isEmpty }
        return found
    }

    /// At start: a running monthly plan, or a second purchase, reaches the devices connected from here. The core sends
    /// nothing when there are none, and at most once a day.
    func renew() async {
        let purchases = await self.purchases()
        guard !purchases.isEmpty, SupportModel.shared.plan == .monthly || purchases.count > 1 else { return }
        _ = try? await core?.renew(purchases: purchases)
    }

    /// The field for the code changed. Answers with the text it should show; a full code is looked up. Emptied by the page,
    /// what was wrong with the last code stays on screen.
    func edit(_ text: String) -> String {
        let clean = Self.typed(text)
        guard clean != last else { return clean }
        if case .failed = step, !clean.isEmpty { close() }
        last = clean
        if clean.count == Self.codeLength { Task { await look(clean) } }
        return clean
    }

    func look(_ code: String) async {
        // A device that is being connected right now is finished first.
        if case .connecting = step { return }
        turn += 1
        let mine = turn
        step = .looking
        let purchases = await self.purchases()
        guard mine == turn else { return }
        let answer = try? await core?.look(code: code, purchases: purchases)
        guard mine == turn else { return }
        step = answer ?? Self.broken
    }

    func confirm() async {
        guard case let .confirm(device, name, _) = step else { return }
        let mine = turn
        step = .connecting(device: device, name: name)
        let answer = try? await core?.confirm()
        // First the answer, then the list: its question to the service may take long.
        if mine == turn { step = answer ?? Self.broken }
        // Connected is connected, also when the page was closed meanwhile: the list shows it.
        if case .done? = answer { await load() }
    }

    func close() {
        turn += 1
        last = ""
        core?.close()
        step = .idle
    }

    /// The page for the code came. A link opened over it brings a new page, and the old one leaves only after that: it must
    /// not end what the new one began (`leave`).
    func enter() -> Int {
        visit += 1
        // Whatever an older page left standing; a device being connected right now is finished.
        if case .connecting = step {} else { close() }
        return visit
    }

    func leave(_ owner: Int) {
        if owner == visit { close() }
    }

    /// Reads the list anew. What is on screen is always the core's list, never one answer: answers overtake each other.
    func load() async {
        guard let core else {
            devices = .failed(why: Self.failure)
            return
        }
        devices = core.loading()
        let purchases = await self.purchases()
        _ = try? await core.load(purchases: purchases)
        devices = core.devices()
    }

    /// Answers with what went wrong, or nothing.
    func remove(_ device: SwiftlyCore.SharedDevice) async -> String? {
        guard let core else { return Self.failure.shown }
        guard core.removing(deviceId: device.id) else { return nil }
        devices = core.devices()
        defer { devices = core.devices() }
        let purchases = await self.purchases()
        do {
            return try await core.remove(deviceId: device.id, purchases: purchases)?.shown
        } catch {
            return Self.failure.shown
        }
    }

    static let codeLength = 8

    /// What a field for the code keeps of the typed text. A pasted link carries the code behind its "#".
    static func typed(_ text: String) -> String {
        let code = text.split(separator: "#").last.map(String.init) ?? text
        return String(code.uppercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.prefix(codeLength))
    }

    private static var failure: SwiftlyCore.ShareText {
        SwiftlyCore.ShareText(text: String(localized: "Das hat nicht geklappt."), date: nil)
    }

    private static var broken: SwiftlyCore.ShareStep { .failed(why: failure, again: .sameCode) }
}

#if os(iOS)
// MARK: - The link of a scanned code

/// Opens "Gerät verbinden" with the code of a scanned link. The code is only filled in: the person still says yes.
struct ConnectDeviceRoute: Hashable {
    let code: String
    /// The same code scanned again is a new visit.
    let came = Date.now
}

/// Keeps the code of an opened link until the app can show the page: a film goes on playing, the page comes after it.
@MainActor
@Observable
final class ScannedCode {
    static let shared = ScannedCode()

    private(set) var waiting: ConnectDeviceRoute?
    /// A code lives ten minutes at the service; one that waited longer than this for the end of a film is dropped.
    private static let life: TimeInterval = 5 * 60

    func came(_ url: URL) {
        guard let code = Self.code(url) else { return }
        waiting = ConnectDeviceRoute(code: code)
    }

    /// iPad and Mac: the page on its way into the right column of the profile (`PadProfile`), which takes it out.
    var inColumn: ConnectDeviceRoute?

    /// The route to open now, once; nothing when it waited too long.
    func take() -> ConnectDeviceRoute? {
        defer { waiting = nil }
        guard let waiting, Date.now.timeIntervalSince(waiting.came) < Self.life else { return nil }
        return waiting
    }

    /// The code behind `swiftly://t#…` (or the address in the QR code, should the system ever hand it to the app); any other
    /// link is not ours.
    static func code(_ url: URL) -> String? {
        let ours = (url.scheme?.lowercased() == "swiftly" && url.host() == "t")
            || (url.scheme?.lowercased() == "https" && url.host() == "swiftlyplayer.com" && url.path() == "/t")
        guard ours, let text = url.fragment() else { return nil }
        let code = ShareRun.typed(text)
        return code.count == ShareRun.codeLength ? code : nil
    }
}
#endif

extension SwiftlyCore.ShareText {
    /// The sentence with its day written the way the device writes days.
    var shown: String {
        guard let date else { return text }
        return text.replacingOccurrences(of: "%@", with: Self.day(date))
    }

    static func day(_ seconds: Double) -> String {
        Date(timeIntervalSince1970: seconds).formatted(date: .long, time: .omitted)
    }
}

extension SwiftlyCore.SharedDevice {
    /// What a list row is recognised by: a device stands in the list once.
    var rowKey: String { id }
}

extension SwiftlyCore.ShareDevice {
    var symbol: String {
        switch self {
        case .iphone, .android: "iphone"
        case .ipad: "ipad"
        case .appleTv, .androidTv: "tv"
        case .mac, .linux, .windows: "laptopcomputer"
        }
    }
}
#endif
