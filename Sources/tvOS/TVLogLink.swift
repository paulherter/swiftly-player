import Foundation
import JellyfinKit
import Network
import SwiftUI
import SwiftlyCore

/// "Protokoll teilen" on Apple TV (SP-044): the TV has no share sheet, so it serves the log of the last hour on the local
/// network for as long as the card is open and shows the address as a QR code. What the file holds, the secret in the path
/// and what a request gets back is the core (`LogLinkModel`); this file owns only the socket and the address of the TV.
@MainActor
@Observable
final class TVLogLink {
    enum Phase: Equatable { case starting, ready(URL), failed }
    private(set) var phase: Phase = .starting

    private var listener: NWListener?
    private var link: LogLinkModel?
    private let queue = DispatchQueue(label: "tv.loglink")

    func start() {
        stop()
        guard let host = Self.localAddress() else { phase = .failed; return }
        let v = ProcessInfo.processInfo.operatingSystemVersion
        let body = LogShareText.text(
            version: Version.withBase, system: LogShareText.systemTvOS(v), now: Date(),
            excerpt: LogRing.shared.excerpt(seconds: 3600))
        var random = SystemRandomNumberGenerator()
        let model = LogLinkModel(random: Data((0..<16).map { _ in UInt8.random(in: 0...255, using: &random) }), body: body)
        link = model
        guard let listener = try? NWListener(using: .tcp) else { phase = .failed; return }
        self.listener = listener
        let limit = Int(model.maxRequest())
        let queue = self.queue
        // Network calls both handlers on `queue`: without `@Sendable` they belong to the main actor and Swift 6 traps there.
        listener.newConnectionHandler = { @Sendable connection in
            Self.serve(connection, model: model, limit: limit, queue: queue)
        }
        listener.stateUpdateHandler = { @Sendable [weak self] state in
            Task { @MainActor in
                guard let self, self.listener === listener else { return }
                switch state {
                case .ready:
                    guard let port = listener.port?.rawValue,
                          let url = URL(string: model.url(host: host, port: port)) else { self.phase = .failed; return }
                    AppLog.writeOut("[Protokoll] liegt im Netz bereit (Port \(port))")
                    self.phase = .ready(url)
                case .failed, .cancelled: if self.phase == .starting { self.phase = .failed }
                default: break
                }
            }
        }
        listener.start(queue: queue)
    }

    func stop() {
        listener?.cancel()
        listener = nil
        link = nil
        phase = .starting
    }

    /// One request head in, the core's answer out, connection closed.
    private nonisolated static func serve(_ connection: NWConnection, model: LogLinkModel, limit: Int, queue: DispatchQueue) {
        connection.start(queue: queue)
        // The head read so far travels as a parameter: a captured var cannot cross into the receive callback.
        func next(_ soFar: Data) {
            connection.receive(minimumIncompleteLength: 1, maximumLength: 2048) { data, _, done, error in
                var head = soFar
                if let data { head.append(data) }
                let complete = head.range(of: Data("\r\n\r\n".utf8)) != nil
                if complete || head.count >= limit || done || error != nil {
                    let answer = complete ? model.answer(request: head) : model.answer(request: Data())
                    connection.send(content: answer.bytes, contentContext: .finalMessage, isComplete: true,
                                    completion: .contentProcessed { _ in connection.cancel() })
                } else {
                    next(head)
                }
            }
        }
        next(Data())
    }

    /// The TV's IPv4 address on its network cable or Wi-Fi; any other up interface when there is no "en*" one.
    private nonisolated static func localAddress() -> String? {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0, let first = list else { return nil }
        defer { freeifaddrs(list) }
        func address(onlyEn: Bool) -> String? {
            for p in sequence(first: first, next: { $0.pointee.ifa_next }) {
                let i = p.pointee
                guard let sa = i.ifa_addr, sa.pointee.sa_family == UInt8(AF_INET),
                      Int32(i.ifa_flags) & (IFF_UP | IFF_LOOPBACK) == IFF_UP else { continue }
                if onlyEn, !String(cString: i.ifa_name).hasPrefix("en") { continue }
                var name = [CChar](repeating: 0, count: Int(NI_MAXHOST))
                if getnameinfo(sa, socklen_t(sa.pointee.sa_len), &name, socklen_t(name.count), nil, 0, NI_NUMERICHOST) == 0 {
                    return String(cString: name)
                }
            }
            return nil
        }
        return address(onlyEn: true) ?? address(onlyEn: false)
    }
}

/// The card on the TV: the code while the log is on the network, a line when it could not be put there.
struct TVLogLinkHost: View {
    let close: () -> Void
    @State private var link = TVLogLink()

    var body: some View {
        CodeHost(
            title: "Protokoll teilen",
            text: link.phase == .failed
                ? "Das Protokoll ließ sich nicht bereitstellen. Prüf, ob der Fernseher im WLAN ist."
                : "Scann den Code mit dem Handy, im selben WLAN wie der Fernseher. Er gilt nur, solange dieses Fenster offen ist.",
            address: { if case .ready(let url) = link.phase { url } else { nil } }(),
            label: "QR-Code zum Protokoll",
            close: close)
        .onAppear { link.start() }
        .onDisappear { link.stop() }
    }
}
