import Foundation
import Network
import SwiftlyMusicCore

/// Bonjour (`_sonos._tcp`) finds Sonos speakers; each is resolved to an IPv4 address and reported to the core with
/// `sonosFound`, a vanished one with `sonosLost`. Shared by the phone and the Mac.
@MainActor
final class SonosDiscovery {
    private struct Address: Hashable { let host: String; let port: UInt16 }

    private var browser: NWBrowser?
    private var connections: [NWEndpoint: NWConnection] = [:]
    /// Bonjour service -> the address reported to the core (so `sonosLost` names the same one).
    private var reported: [NWEndpoint: Address] = [:]
    private weak var connect: ConnectModel?

    func start(_ connect: ConnectModel) {
        guard browser == nil else { return }
        self.connect = connect
        let browser = NWBrowser(for: .bonjour(type: "_sonos._tcp", domain: nil), using: .tcp)
        browser.browseResultsChangedHandler = { [weak self] _, changes in
            Task { @MainActor in self?.apply(changes) }
        }
        browser.stateUpdateHandler = { [weak self] state in
            // A failed browser is started again by the next `start`.
            if case .failed = state { Task { @MainActor in self?.stop() } }
        }
        browser.start(queue: .main)
        self.browser = browser
    }

    func stop() {
        browser?.cancel()
        browser = nil
        connections.values.forEach { $0.cancel() }
        connections = [:]
        for address in reported.values { connect?.sonosLost(host: address.host, port: address.port) }
        reported = [:]
    }

    private func apply(_ changes: Set<NWBrowser.Result.Change>) {
        for change in changes {
            switch change {
            case .added(let result): resolve(result.endpoint)
            case .removed(let result): forget(result.endpoint)
            case .changed(_, let new, _): if reported[new.endpoint] == nil { resolve(new.endpoint) }
            default: break
            }
        }
    }

    private func forget(_ endpoint: NWEndpoint) {
        connections[endpoint]?.cancel()
        connections[endpoint] = nil
        if let address = reported.removeValue(forKey: endpoint) { connect?.sonosLost(host: address.host, port: address.port) }
    }

    /// One TCP connection to the service until it is ready: its remote endpoint is the speaker's address.
    private func resolve(_ endpoint: NWEndpoint) {
        guard connections[endpoint] == nil, reported[endpoint] == nil else { return }
        let parameters = NWParameters.tcp
        // IPv4: the speakers list their members that way, and an IPv6 address with a zone does not fit a URL.
        if let ip = parameters.defaultProtocolStack.internetProtocol as? NWProtocolIP.Options { ip.version = .v4 }
        let connection = NWConnection(to: endpoint, using: parameters)
        connections[endpoint] = connection
        connection.stateUpdateHandler = { [weak self, weak connection] state in
            switch state {
            case .ready:
                let remote = connection?.currentPath?.remoteEndpoint
                connection?.cancel()
                Task { @MainActor in self?.resolved(endpoint, remote) }
            case .failed, .waiting:
                connection?.cancel()
                Task { @MainActor in self?.connections[endpoint] = nil }
            default: break
            }
        }
        connection.start(queue: .main)
    }

    private func resolved(_ endpoint: NWEndpoint, _ remote: NWEndpoint?) {
        connections[endpoint] = nil
        guard case .service(let name, _, _, _) = endpoint,
              case .hostPort(let host, _)? = remote,
              case .ipv4(let v4) = host else { return }
        let text = "\(v4)".split(separator: "%").first.map(String.init) ?? "\(v4)"
        let address = Address(host: text, port: 1400)
        reported[endpoint] = address
        connect?.sonosFound(host: address.host, port: address.port, name: name)
    }
}
