import Foundation
import Network
import enum SwiftlyCore.RuleNetworkKind
import func SwiftlyCore.networkChanged
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// **Which network the device is on right now**, for the quality limit by network (`max_bitrate` in the core).
/// Mobile data only when the path goes over the cellular radio and not over Wi-Fi or Ethernet; the monitor
/// starts with the app and only keeps the last answer. Every change also goes to the core (`networkChanged`): a Plex
/// server on http at home has to prove itself again before it gets the token.
enum CurrentNetwork {
    private final class Box: @unchecked Sendable {
        private let lock = NSLock()
        private var value = RuleNetworkKind.wifi
        private var heard = false
        func get() -> RuleNetworkKind { lock.lock(); defer { lock.unlock() }; return value }
        /// Whether this was the first answer: the network the app started in, not a change.
        func set(_ new: RuleNetworkKind) -> Bool {
            lock.lock(); defer { lock.unlock() }
            value = new
            defer { heard = true }
            return !heard
        }
    }

    private static let box = Box()
    private static let monitor: NWPathMonitor = {
        let m = NWPathMonitor()
        m.pathUpdateHandler = { path in
            let wired = path.usesInterfaceType(.wifi) || path.usesInterfaceType(.wiredEthernet)
            if !box.set(path.usesInterfaceType(.cellular) && !wired ? .mobile : .wifi) { networkChanged() }
        }
        m.start(queue: DispatchQueue(label: "de.paulherter.swiftly.netzart"))
        return m
    }()

    /// Starts listening (`AppCore`). A sleeping app hears of a change only some time after it woke, maybe after its first
    /// request: coming back counts as a change of its own.
    @MainActor static func watch() {
        _ = monitor
        #if canImport(UIKit)
        let (center, back) = (NotificationCenter.default, UIApplication.willEnterForegroundNotification)
        #else
        let (center, back) = (NSWorkspace.shared.notificationCenter, NSWorkspace.didWakeNotification)
        #endif
        _ = center.addObserver(forName: back, object: nil, queue: nil) { _ in networkChanged() }
    }

    static var kind: RuleNetworkKind {
        _ = monitor
        return box.get()
    }
}
