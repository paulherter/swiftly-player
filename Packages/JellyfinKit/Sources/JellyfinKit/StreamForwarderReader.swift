import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// What fetches a stream for the forwarder: the system's task, or ``ServerReader`` on Apple.
protocol StreamSource: AnyObject {
    func suspend()
    func resume()
    func cancel()
}
extension URLSessionTask: StreamSource {}

#if canImport(Network)
import Network

/// **One GET or HEAD over HTTP/1.1, read by the forwarder itself.** `URLSession` on Apple keeps two things to itself that the
/// player has to know:
///
/// - It hands over the head of an answer only with the first bytes of the body. A slow tuner sends them long after it.
/// - A body in chunks whose connection closes between two of them counts as complete. A film that broke off would look
///   finished.
///
/// Redirects follow the app's rule (``OriginGuard``). The certificate is judged by the system. One connection per request.
final class ServerReader: StreamSource, @unchecked Sendable {
    /// Reading a head stops here.
    private static let headLimit = 256 << 10
    private static let mostRedirects = 20
    /// Never taken from the request: they belong to this connection.
    private static let own: Set<String> = ["host", "connection", "content-length", "transfer-encoding", "expect", "upgrade", "te"]

    private enum Body {
        case head
        case length(Int)
        case untilClose
        case chunkSize, chunk(Int), chunkEnd, trailer
    }

    private let queue = DispatchQueue(label: "Stromweiterleiter.Leser")
    private let first: URLRequest
    private let conduit: Line
    /// Idle time, not total duration.
    private let patience: Double
    /// Fetches a request whose answer came compressed although it asked for none: the system unpacks it.
    private let unpacked: @Sendable (URLRequest) -> StreamSource?

    // Only on `queue`.
    private var current: URLRequest
    private var connection: NWConnection?
    private var other: StreamSource?
    private var buffer = Data()
    private var body = Body.head
    private var redirects = 0
    private var halted = false
    private var receiving = false
    private var over = false
    private var deadline: DispatchWorkItem?

    init(_ request: URLRequest, _ conduit: Line, patience: Double, unpacked: @escaping @Sendable (URLRequest) -> StreamSource?) {
        first = request
        current = request
        self.conduit = conduit
        self.patience = patience
        self.unpacked = unpacked
    }

    func start() { queue.async { self.connect() } }

    func suspend() { queue.async { self.halted = true; self.other?.suspend() } }

    func resume() {
        queue.async {
            self.halted = false
            if let other = self.other { other.resume() } else { self.receive() }
        }
    }

    func cancel() {
        queue.async {
            self.other?.cancel()
            self.finish(whole: false)
        }
    }

    // MARK: The connection

    private func connect() {
        guard !over else { return }
        guard let url = current.url, let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              let name = url.host, !name.isEmpty,
              let port = NWEndpoint.Port(rawValue: UInt16(exactly: url.port ?? (scheme == "https" ? 443 : 80)) ?? 0), port != 0,
              let petition = Self.petition(current)
        else { finish(whole: false); return }
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let host = NWEndpoint.Host(name.trimmingCharacters(in: CharacterSet(charactersIn: "[]")))
        let c = NWConnection(host: host, port: port, using: NWParameters(tls: scheme == "https" ? Self.tls(for: name) : nil, tcp: tcp))
        connection = c
        deadline?.cancel()
        buffer = Data()
        body = .head
        receiving = false
        c.stateUpdateHandler = { [weak self, weak c] state in
            guard let self, let c, c === self.connection else { return }
            switch state {
            // Nobody answers there, or not with a certificate that holds: no waiting for a better network.
            case .waiting, .failed: self.finish(whole: false)
            default: break
            }
        }
        c.start(queue: queue)
        c.send(content: petition, completion: .contentProcessed { [weak self, weak c] error in
            guard let self, let c, c === self.connection, error != nil else { return }
            self.finish(whole: false)
        })
        receive()
    }

    private static func tls(for name: String) -> NWProtocolTLS.Options {
        let options = NWProtocolTLS.Options()
        sec_protocol_options_add_tls_application_protocol(options.securityProtocolOptions, "http/1.1")
        #if DEBUG && SWIFTLY_FIXTURE_TRUST
        // Only the known certificate of the test server; every other one is judged as by the system.
        sec_protocol_options_set_verify_block(options.securityProtocolOptions, { _, trust, done in
            let trust = sec_trust_copy_ref(trust).takeRetainedValue()
            let leaf = (SecTrustCopyCertificateChain(trust) as? [SecCertificate])?.first.map { SecCertificateCopyData($0) as Data }
            let isOn = FixtureTrust.isTestApp && !ProcessInfo.processInfo.arguments.contains("-SwiftlyTestFixtureTrustOff")
            done((isOn && FixtureTrust.accepts(host: name, method: NSURLAuthenticationMethodServerTrust, leaf: leaf))
                || SecTrustEvaluateWithError(trust, nil))
        }, DispatchQueue.global())
        #endif
        return options
    }

    /// The request as it goes out; `nil` where a value would begin a line of its own.
    static func petition(_ r: URLRequest) -> Data? {
        guard let url = r.url, let parts = URLComponents(url: url, resolvingAgainstBaseURL: true),
              let host = parts.percentEncodedHost ?? url.host else { return nil }
        let path = parts.percentEncodedPath.isEmpty ? "/" : parts.percentEncodedPath
        var lines = ["\(r.httpMethod ?? "GET") \(path)\(parts.percentEncodedQuery.map { "?" + $0 } ?? "") HTTP/1.1",
                     "Host: \(host)\(parts.port.map { ":\($0)" } ?? "")", "Connection: close"]
        let fields = r.allHTTPHeaderFields ?? [:]
        if !fields.keys.contains(where: { $0.lowercased() == "accept" }) { lines.append("Accept: */*") }
        if !fields.keys.contains(where: { $0.lowercased() == "user-agent" }) { lines.append("User-Agent: \(agent)") }
        for (name, value) in fields where !own.contains(name.lowercased()) { lines.append("\(name): \(value)") }
        // Bytes, as "\r\n" is one character of a text.
        guard !lines.contains(where: { $0.utf8.contains { $0 == 13 || $0 == 10 || $0 == 0 } }) else { return nil }
        return Data((lines.joined(separator: "\r\n") + "\r\n\r\n").utf8)
    }

    private static let agent: String = {
        let info = Bundle.main.infoDictionary
        let name = (info?["CFBundleName"] as? String ?? "Swiftly").filter { $0.isASCII && ($0.isLetter || $0.isNumber) }
        return "\(name.isEmpty ? "Swiftly" : name)/\(info?["CFBundleVersion"] as? String ?? "1")"
    }()

    private func receive() {
        guard !over, !halted, !receiving, let c = connection else { return }
        receiving = true
        let limit = DispatchWorkItem { [weak self] in self?.finish(whole: false) }
        deadline = limit
        queue.asyncAfter(deadline: .now() + patience, execute: limit)
        c.receive(minimumIncompleteLength: 1, maximumLength: 256 << 10) { [weak self, weak c] data, _, closed, error in
            guard let self, let c, c === self.connection, !self.over else { return }
            self.deadline?.cancel()
            self.receiving = false
            if let data, !data.isEmpty {
                self.buffer.append(data)
                self.take()
            }
            // `take` may have ended it, or gone on to another server.
            guard !self.over, c === self.connection else { return }
            if closed || error != nil {
                if case .untilClose = self.body, error == nil { self.finish(whole: true) } else { self.finish(whole: false) }
            } else {
                self.receive()
            }
        }
    }

    private func finish(whole: Bool) {
        guard !over else { return }
        over = true
        deadline?.cancel()
        connection?.cancel()
        connection = nil
        buffer = Data()
        conduit.end(whole: whole)
    }

    // MARK: The answer

    /// Everything that can be read from `buffer`.
    private func take() {
        while !over {
            switch body {
            case .head:
                guard let end = Self.headEnd(buffer) else {
                    if buffer.count > Self.headLimit { finish(whole: false) }
                    return
                }
                let head = Data(buffer.prefix(end))
                buffer = Data(buffer.dropFirst(end))
                guard let (status, fields) = Self.head(head) else { finish(whole: false); return }
                // "Go on" and "early hints" come before the answer.
                if (100..<200).contains(status), status != 101 { continue }
                guard answered(status, fields) else { return }
            case .length(let left):
                if left == 0 { finish(whole: true); return }
                guard let piece = cut(left) else { return }
                body = .length(left - piece.count)
                conduit.data(piece)
            case .untilClose:
                guard let piece = cut(.max) else { return }
                conduit.data(piece)
            case .chunkSize:
                guard let line = nextLine() else { return }
                let digits = line.prefix { $0 != ";" }.trimmingCharacters(in: .whitespaces)
                guard !digits.isEmpty, digits.utf8.allSatisfy({ Character(UnicodeScalar($0)).isHexDigit }), let size = Int(digits, radix: 16)
                else { finish(whole: false); return }
                body = size == 0 ? .trailer : .chunk(size)
            case .chunk(let left):
                guard let piece = cut(left) else { return }
                body = left == piece.count ? .chunkEnd : .chunk(left - piece.count)
                conduit.data(piece)
            case .chunkEnd:
                guard let line = nextLine() else { return }
                guard line.isEmpty else { finish(whole: false); return }
                body = .chunkSize
            case .trailer:
                guard let line = nextLine() else { return }
                if line.isEmpty { finish(whole: true) }
            }
        }
    }

    /// Up to `most` waiting bytes, `nil` when there are none.
    private func cut(_ most: Int) -> Data? {
        guard !buffer.isEmpty else { return nil }
        let piece = Data(buffer.prefix(most))
        buffer = Data(buffer.dropFirst(piece.count))
        return piece
    }

    /// The next line without its end, `nil` while it is not all there.
    private func nextLine() -> String? {
        guard let end = buffer.firstIndex(of: 10) else {
            if buffer.count > Self.headLimit { finish(whole: false) }
            return nil
        }
        var text = Data(buffer[buffer.startIndex..<end])
        buffer = Data(buffer[(end + 1)...])
        if text.last == 13 { text.removeLast() }
        return String(decoding: text, as: UTF8.self)
    }

    /// The head is here. `false` when the way goes on elsewhere or this is the end.
    private func answered(_ status: Int, _ fields: [String: String]) -> Bool {
        guard let url = current.url,
              let answer = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: fields)
        else { finish(whole: false); return false }
        if [301, 302, 303, 307, 308].contains(status), let place = answer.value(forHTTPHeaderField: "Location"),
           let goal = URL(string: place, relativeTo: url)?.absoluteURL, let next = self.next(goal, after: answer) {
            redirects += 1
            connection?.cancel()
            connection = nil
            guard redirects <= Self.mostRedirects else { finish(whole: false); return false }
            current = next
            connect()
            return false
        }
        let bodiless = current.httpMethod == "HEAD" || status == 204 || status == 304
        let packed = answer.value(forHTTPHeaderField: "Content-Encoding").map { $0.lowercased() != "identity" } ?? false
        if packed, !bodiless {
            connection?.cancel()
            connection = nil
            // From here the system's task speaks to the line.
            guard let task = unpacked(current) else { finish(whole: false); return false }
            other = task
            over = true
            if halted { task.suspend() }
            return false
        }
        let coding = answer.value(forHTTPHeaderField: "Transfer-Encoding")?.lowercased()
        let length = answer.value(forHTTPHeaderField: "Content-Length").map { Self.length($0) }
        if bodiless { body = .length(0) }
        else if let coding, coding != "identity" {
            guard coding == "chunked" else { finish(whole: false); return false }
            body = .chunkSize
        } else if let length {
            guard let length else { finish(whole: false); return false }
            body = .length(length)
        } else { body = .untilClose }
        conduit.responsePresent(answer)
        return true
    }

    /// The request after a redirect, by the rule for every request of the app; `nil` where it is not followed.
    private func next(_ goal: URL, after answer: HTTPURLResponse) -> URLRequest? {
        guard let from = current.url else { return nil }
        var proposed = current
        proposed.url = goal
        // The rule asks a task what was sent. This one only holds the request and never starts.
        let holder = URLSession.shared.dataTask(with: current)
        defer { holder.cancel() }
        guard var next = OriginGuard.next(proposed, after: answer, of: holder) else { return nil }
        if !OriginGuard.sameServer(from, goal) {
            // Also what only the very first request said, when a later server leads on with it.
            if let url = next.url { next.url = AddressAccess.without(url, sentBy: first) }
            conduit.ledElsewhere()
            for name in ["User-Agent", "Range", "Accept"] where next.value(forHTTPHeaderField: name) == nil {
                next.setValue(conduit.usual[name], forHTTPHeaderField: name)
            }
        }
        return next
    }

    // MARK: Reading a head

    /// Behind the empty line that ends a head.
    static func headEnd(_ d: Data) -> Int? {
        let bytes = [UInt8](d)
        var i = 0
        while let end = bytes[i...].firstIndex(of: 10) {
            if end + 1 < bytes.count, bytes[end + 1] == 10 { return end + 2 }
            if end + 2 < bytes.count, bytes[end + 1] == 13, bytes[end + 2] == 10 { return end + 3 }
            i = end + 1
        }
        return nil
    }

    static func head(_ d: Data) -> (status: Int, fields: [String: String])? {
        let text = String(data: d, encoding: .utf8) ?? String(data: d, encoding: .isoLatin1) ?? ""
        let lines = text.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n")
        guard let first = lines.first, first.hasPrefix("HTTP/1.") else { return nil }
        let words = first.split(separator: " ", maxSplits: 2)
        guard words.count > 1, let status = Int(words[1]), (100..<600).contains(status) else { return nil }
        var fields: [String: String] = [:], names: [String: String] = [:]
        for line in lines.dropFirst() {
            guard let mark = line.firstIndex(of: ":") else { continue }
            let name = String(line[..<mark]), value = line[line.index(after: mark)...].trimmingCharacters(in: .whitespaces)
            let known = names[name.lowercased()] ?? name
            names[name.lowercased()] = known
            fields[known] = fields[known].map { $0 + ", " + value } ?? value
        }
        return (status, fields)
    }

    /// `nil` where it is no length. The same one said twice counts.
    static func length(_ w: String) -> Int? {
        let all = Set(w.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) })
        guard all.count == 1, let one = all.first, one.utf8.allSatisfy({ (48...57).contains($0) }) else { return nil }
        return Int(one)
    }
}
#endif
