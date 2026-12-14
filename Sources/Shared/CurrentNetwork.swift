import Foundation
import Network
import enum SwiftlyCore.RuleNetworkKind

/// **Which network the device is on right now**, for the quality limit by network (`max_bitrate` in the core).
/// Mobile data only when the path goes over the cellular radio and not over Wi-Fi or Ethernet; the monitor
/// starts with the first read and only keeps the last answer.
enum CurrentNetwork {
    private final class Box: @unchecked Sendable {
        private let lock = NSLock()
        private var value = RuleNetworkKind.wifi
        func get() -> RuleNetworkKind { lock.lock(); defer { lock.unlock() }; return value }
        func set(_ new: RuleNetworkKind) { lock.lock(); value = new; lock.unlock() }
    }

    private static let box = Box()
    private static let monitor: NWPathMonitor = {
        let m = NWPathMonitor()
        m.pathUpdateHandler = { path in
            let wired = path.usesInterfaceType(.wifi) || path.usesInterfaceType(.wiredEthernet)
            box.set(path.usesInterfaceType(.cellular) && !wired ? .mobile : .wifi)
        }
        m.start(queue: DispatchQueue(label: "de.paulherter.swiftly.netzart"))
        return m
    }()

    static var kind: RuleNetworkKind {
        _ = monitor
        return box.get()
    }
}
