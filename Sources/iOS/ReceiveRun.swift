// The Mac app outside the App Store only, and only with the switch for sharing: a store build does not contain it.
#if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
import CoreImage.CIFilterBuiltins
import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI

/// The app's one holder over the core's `ReceiveModel`: the code on the support page, and the support that came with it.
@MainActor
@Observable
final class ReceiveRun {
    static let shared = ReceiveRun()

    private(set) var shown = SwiftlySupportCodeState.asking
    @ObservationIgnored private let core = try? AppCore.shared.raw.receiveModel(device: .mac, locale: AppCore.language)
    /// Raised when the page closes: a late answer does not come back onto it.
    @ObservationIgnored private var turn = 0
    private static let holdKey = "support.received"

    private init() {}

    private var hold: String { UserDefaults.standard.string(forKey: Self.holdKey) ?? "" }

    /// Asks for a code and keeps a fresh one on screen until the phone said yes or the page goes.
    func start() {
        turn += 1
        let mine = turn
        shown = .asking
        Task {
            guard let core else { return fail(nil, mine) }
            do {
                var step = try await core.open()
                guard mine == turn else { if case .showing = step { core.close() }; return }
                while case let .showing(code, link) = step, mine == turn {
                    guard let picture = Self.picture(link) else { return fail(nil, mine) }
                    shown = .shown(code: code, picture: picture)
                    step = try await core.wait()
                }
                // The status follows the licence even when the page was left in the last second.
                follow(core.received(hold: hold), thank: mine == turn)
                if case let .failed(why) = step { fail(why.shown, mine) }
            } catch {
                fail(nil, mine)
            }
        }
    }

    func close() {
        turn += 1
        core?.close()
        shown = .asking
    }

    /// At start: does the support still count?
    func check() async {
        guard let core else { return }
        follow(core.received(hold: hold), thank: false)
        guard receivedSupportHeld(hold: hold), let now = try? await core.check(hold: hold) else { return }
        follow(now, thank: false)
    }

    private func follow(_ now: ReceivedNow, thank: Bool) {
        let held = receivedSupportHeld(hold: hold)
        if now.hold != hold { UserDefaults.standard.set(now.hold, forKey: Self.holdKey) }
        switch now.support {
        case let .active(monthly, yearly, since):
            SupportModel.shared.received(monthly ? .monthly : yearly ? .yearly : .lifetime, since: Date(timeIntervalSince1970: since),
                                         thank: thank && !held)
        case .ended:
            if held { SupportModel.shared.receivedEnded() }
        case .none, .unreadable:
            break
        }
    }

    private func fail(_ why: String?, _ mine: Int) {
        guard mine == turn else { return }
        shown = .failed(why ?? String(localized: "Das hat nicht geklappt."))
    }

    /// The QR code, one pixel per module; the page scales it without smoothing.
    private static func picture(_ link: String) -> CGImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(link.utf8)
        filter.correctionLevel = "M"
        guard let image = filter.outputImage else { return nil }
        return CIContext().createCGImage(image, from: image.extent)
    }
}
#endif
