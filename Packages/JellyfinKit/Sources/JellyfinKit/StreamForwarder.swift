import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
#if os(Windows)
import WinSDK
#elseif canImport(Darwin)
import Darwin
#elseif canImport(Android)
import Android
#elseif canImport(Glibc)
import Glibc
#endif

/// **The forwarder in front of the player, for servers behind a gateway.**
///
/// Cloudflare Access, Authelia, Authentik or Pangolin only let through requests that
/// carry certain headers (``OwnHeaders``). API, images and downloads go through
/// `URLSession` and carry them. **VLC cannot:** libVLC only sets user agent, referrer
/// and cookies through options, no arbitrary headers, so the stream never got past
/// the gateway (issue #4).
///
/// So the app fetches the stream itself: a small HTTP service on
/// `127.0.0.1:<random port>` accepts VLC's request, fetches the same URL from the
/// server with the headers, and passes on status, the headers VLC needs for seeking,
/// and the body, **streamed**.
///
/// - **Only if headers are configured**, and with `signIns` also for an address that carries
///   a sign-in: a redirect is then followed by the app's rule and not by the player.
///   Otherwise ``address(for:)`` returns the URL unchanged and the player talks directly to
///   the server as usual. For almost everyone nothing changes.
/// - **Only on 127.0.0.1**, and every server gets a random token (128 bit) as the first
///   path component. Another app on the device can reach the port but does not know
///   the token and gets 404. Of the connections that never name it only the newest few stay open.
/// - **One connection, one thread.** VLC opens its own connections for seeking and
///   subtitles; each runs on its own, blocking, and ends with `Connection: close`.
/// - **Range passes through 1:1**, `Content-Range` and `Content-Length` come back
///   unchanged. When fetching in pieces (below), the forwarder derives them from the
///   total length to match what VLC asked.
/// - **No buffering of whole files.** If VLC does not read (pause), on Apple the
///   forwarder pauses the request to the server once 8 MiB are waiting. If the backlog
///   grows past 64 MiB it aborts; VLC resumes with `:http-reconnect` and a Range at
///   exactly that point. On Linux and Windows (swift-corelibs) `suspend()` stops
///   nothing and `cancel()` only takes effect once much more has been loaded (hundreds
///   of MB over loopback under load). There it fetches in pieces of 16 MiB instead,
///   each with its own Range, the next only once VLC has taken the previous one. Only
///   if the server does not serve Range does the upper limit remain.
/// - **Abort:** if VLC closes the connection, the next send fails and the request to
///   the server is cancelled.
/// - **HLS:** relative segment URLs go through the forwarder by themselves. Absolute
///   and root-relative ones (`/…`) are rewritten in playlists. A list that came from another
///   place than the one asked (a redirect) names its pieces from there: every address in it is
///   written out, and what lies on another server the player fetches there itself, with nothing.
///   Nothing of a list that came over another server goes through the forwarder: that one could
///   name anything in it.
/// - **An answer without a length goes on in chunks,** so that the player can tell its end from a
///   break.
/// - **Only as long as its player:** ``end()`` closes the port and every connection.
///
/// **The same code on Apple, Linux and Windows**, down to what reads from the server: `URLSession`, on Apple
/// ``ServerReader``. No further dependency: SwiftNIO would be
/// a heavy dependency in the Android core for a service with a handful of connections.
/// Android itself no longer uses it: there a forwarder reads over OkHttp in blocking
/// mode, so pause and abort take effect immediately
/// (`Android/phone/…/StreamForwarder.kt`).
public final class StreamForwarder: @unchecked Sendable {

    /// The one for the app. Tests build their own.
    public static let gemeinsam = StreamForwarder()

    /// Where the forwarder reports what it does: **never values, never queries**, only
    /// method, path and status. The app attaches its log here.
    public nonisolated(unsafe) static var log: (@Sendable (String) -> Void)?

    private let barrier = NSLock()
    private var listener: Plug.Handle?
    private var port: UInt16 = 0
    /// Token → origin (`https://host[:port]`), and back.
    private var originMark: [String: String] = [:]
    private var markOrigin: [String: String] = [:]
    private var ended = false
    /// The open connections, to close them at the end.
    private var players: Set<Plug.Handle> = []
    /// Those among them that have not named the token yet, the oldest first.
    private var strangers: [Plug.Handle] = []
    /// So many of those at once; the player names it right away. Beyond it the oldest closes, so another app that says nothing
    /// never keeps the player out. With the token a connection is the player's: those are not counted, else many subtitles from
    /// a slow server would hold up the picture or a jump.
    static let mostStrangers = 32
    /// Addresses that carry a sign-in go through it, too.
    private let signIns: Bool
    private let session: URLSession
    private let distributor = Splitter()
    #if canImport(Network)
    /// What reads from a server right now, to end it with the player.
    private let readers = NSHashTable<ServerReader>.weakObjects()
    #endif

    public init(signIns: Bool = false) {
        self.signIns = signIns
        let k = URLSessionConfiguration.default
        k.urlCache = nil
        // The system would add the cookies of the app by name alone: also for another port, after every redirect.
        k.httpCookieStorage = nil
        k.httpShouldSetCookies = false
        k.requestCachePolicy = .reloadIgnoringLocalCacheData
        // Idle time, not total duration: a film runs for hours.
        k.timeoutIntervalForRequest = 60
        // More than a player ever opens: with a low limit, many subtitles from a slow server would hold up the picture.
        k.httpMaximumConnectionsPerHost = 256
        // **Serial, and it stays that way.** The suspicion was that subtitles wait for the
        // video here. They do not: the callbacks of the `Splitter` only put a piece into the
        // connection's buffer and return; sending happens on each connection's own thread.
        // A concurrent queue, by contrast, may let `URLSession` deliver the pieces of one task
        // in any order, and Apple explicitly requires a serial one for the delegate. In the
        // video that would mean swapped bytes.
        let queue = OperationQueue()
        queue.maxConcurrentOperationCount = 1
        session = URLSession(configuration: k, delegate: distributor, delegateQueue: queue)
    }

    /// The player is gone: the port closes, what still runs to the server is cancelled, and ``address(for:)`` changes
    /// nothing any more. For good.
    public func end() {
        barrier.lock()
        guard !ended else { barrier.unlock(); return }
        ended = true
        let open = listener == nil ? 0 : port
        // Also one that waits for a paused player. Under the lock: each leaves the set before its socket is closed.
        players.forEach(Plug.hangUp)
        #if canImport(Network)
        readers.allObjects.forEach { $0.cancel() }
        #endif
        barrier.unlock()
        // Until here the session holds its delegate. No task starts after `ended` (``start(_:_:)``).
        session.invalidateAndCancel()
        // Wakes the listener, which then sees the end and closes the port.
        if open != 0, let knock = Plug.linkUp(port: open) { Plug.close(knock) }
    }

    // MARK: Address

    /// The address VLC should get.
    ///
    /// Unchanged if no headers are configured for the server (and with `signIns` it carries no sign-in either), if it is not `http(s)`
    /// (downloads exist as files) or if the forwarder cannot listen; playback then fails
    /// at the gateway as before instead of not starting at all.
    public func address(for url: URL) -> URL {
        address(for: url, mine: !OwnHeaders.of(url).isEmpty || (signIns && AddressAccess.isIn(url)))
    }

    /// The forwarder's address for `url` when it is `mine` to fetch, else `url` itself.
    private func address(for url: URL, mine: Bool) -> URL {
        guard mine,
              let k = URLComponents(url: url, resolvingAgainstBaseURL: true),
              let schema = k.scheme?.lowercased(), schema == "http" || schema == "https",
              let computer = k.percentEncodedHost, !computer.isEmpty
        else { return url }
        let provenance = "\(schema)://\(computer)" + (k.port.map { ":\($0)" } ?? "")

        barrier.lock()
        defer { barrier.unlock() }
        guard let port = listenLocked() else { return url }
        let mark: String
        if let m = markOrigin[provenance] {
            mark = m
        } else {
            mark = Self.newMark()
            markOrigin[provenance] = mark
            originMark[mark] = provenance
        }
        let path = k.percentEncodedPath.isEmpty ? "/" : k.percentEncodedPath
        let query = k.percentEncodedQuery.map { "?" + $0 } ?? ""
        return URL(string: "http://127.0.0.1:\(port)/\(mark)\(path)\(query)") ?? url
    }

    /// The port currently listened on, 0 while not.
    var currentPort: UInt16 {
        barrier.lock(); defer { barrier.unlock() }
        return listener == nil ? 0 : port
    }

    /// From VLC's request path the address at the server, `nil` for a wrong token.
    func target(for requestPath: String) -> (url: URL, mark: String)? {
        guard requestPath.hasPrefix("/") else { return nil }
        let without = requestPath.dropFirst()
        let end = without.firstIndex(where: { $0 == "/" || $0 == "?" }) ?? without.endIndex
        let mark = String(without[..<end])
        var rest = String(without[end...])
        if !rest.hasPrefix("/") { rest = "/" + rest }
        barrier.lock()
        let provenance = originMark[mark]
        barrier.unlock()
        guard let provenance, let url = URL(string: provenance + rest) else { return nil }
        return (url, mark)
    }

    private static func newMark() -> String {
        var random = SystemRandomNumberGenerator()
        return (0..<16).map { _ in
            let b = UInt8.random(in: 0...255, using: &random)
            return String(b, radix: 16).count == 1 ? "0" + String(b, radix: 16) : String(b, radix: 16)
        }.joined()
    }

    // MARK: Listening

    /// Starts the listener if it is not running. **The caller holds the lock.**
    ///
    /// After a restart, the same port first: iOS takes the listening socket away from a
    /// suspended app, and VLC may still hold a URL with the old port.
    private func listenLocked() -> UInt16? {
        if ended { return nil }
        if listener != nil { return port }
        guard let (grip, new) = Plug.eavesdrop(preferred: port) else {
            Self.log?("[Weiterleiter] Lauschen gescheitert")
            return nil
        }
        listener = grip
        port = new
        Self.log?("[Weiterleiter] lauscht auf 127.0.0.1:\(new)")
        let t = Thread { [weak self] in self?.accept(grip) }
        t.name = "Stromweiterleiter"
        t.start()
        return new
    }

    private func accept(_ first: Plug.Handle) {
        var grip = first
        var failures = 0
        while true {
            let got = Plug.acceptConnection(grip)
            // Read before anything else of this turn changes it.
            let again = got == nil && Plug.anotherTime()
            barrier.lock()
            let over = ended
            barrier.unlock()
            if over {
                if let got { Plug.close(got) }
                finish(grip)
                return
            }
            guard let connection = got else {
                failures += 1
                if again, failures < 100 { continue }
                // iOS took the socket away while the app was suspended. A paused player still holds the address, so the same
                // port opens again; only when that does not work the listener is gone until the next address.
                guard let new = reopened(grip, tries: failures) else { return }
                grip = new
                continue
            }
            failures = 0
            guard enter(connection) else { Plug.close(connection); continue }
            let t = Thread { [weak self] in
                self?.operate(connection)
                self?.leave(connection)
                Plug.close(connection)
            }
            t.name = "Stromweiterleiter.Verbindung"
            t.start()
        }
    }

    /// `false` when the end has come.
    private func enter(_ connection: Plug.Handle) -> Bool {
        barrier.lock()
        defer { barrier.unlock() }
        guard !ended else { return false }
        players.insert(connection)
        strangers.append(connection)
        // Under the lock, as in ``end()``. It stays in the set until its thread has closed it.
        if strangers.count > Self.mostStrangers { Plug.hangUp(strangers.removeFirst()) }
        return true
    }

    /// It named the token.
    private func known(_ connection: Plug.Handle) {
        barrier.lock()
        strangers.removeAll { $0 == connection }
        barrier.unlock()
    }

    private func leave(_ connection: Plug.Handle) {
        barrier.lock()
        players.remove(connection)
        strangers.removeAll { $0 == connection }
        barrier.unlock()
    }

    /// `grip` is dead: a new one on the same port, or `nil` when that does not work.
    private func reopened(_ grip: Plug.Handle, tries: Int) -> Plug.Handle? {
        Plug.close(grip)
        if tries < 110 { Thread.sleep(forTimeInterval: 0.1) }
        barrier.lock()
        defer { barrier.unlock() }
        if !ended, tries < 110, let (new, at) = Plug.eavesdrop(preferred: port) {
            if at == port {
                listener = new
                Self.log?("[Weiterleiter] lauscht wieder")
                return new
            }
            Plug.close(new)
        }
        listener = nil
        Self.log?("[Weiterleiter] Lauscher beendet")
        return nil
    }

    private func finish(_ grip: Plug.Handle) {
        barrier.lock()
        if listener == grip { listener = nil }
        barrier.unlock()
        Plug.close(grip)
        Self.log?("[Weiterleiter] Lauscher beendet")
    }

    // MARK: One connection

    /// Waiting bytes at which the request to the server is paused.
    static let haltOff = 8 << 20
    /// … and at which it resumes.
    static let nextOff = 2 << 20
    /// Hard limit: above it, abort; VLC resumes with a Range.
    static let upperLimit = 64 << 20
    /// Playlists are small; anything bigger is not one.
    static let listsLimit = 4 << 20

    private func operate(_ v: Plug.Handle) {
        Plug.readDeadline(v, seconds: 30)
        guard let petition = RequestHeader.read(v) else { return }
        guard petition.procedure == "GET" || petition.procedure == "HEAD" else {
            Plug.dispatch(v, Self.header(405, ["Allow": "GET, HEAD"], length: 0)); return
        }
        guard let (url, mark) = target(for: petition.target) else {
            Self.log?("[Weiterleiter] fremde Marke abgewiesen")
            Plug.dispatch(v, Self.header(404, [:], length: 0)); return
        }
        known(v)

        var r = URLRequest(url: url)
        r.httpMethod = petition.procedure
        // Passed through unchanged what matters for seeking. Everything else (cookies,
        // Icy-MetaData) stays out.
        for name in ["Range", "If-Range", "User-Agent", "Accept"] {
            if let w = petition.headers[name.lowercased()] { r.setValue(w, forHTTPHeaderField: name) }
        }
        // A playlist is asked for as a whole: it is rewritten.
        let namedList = Self.isListName(url)
        if namedList {
            for name in ["Range", "If-Range"] { r.setValue(nil, forHTTPHeaderField: name) }
        }
        // Otherwise URLSession unpacks it and Content-Length no longer matches.
        r.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
        let usual = r.allHTTPHeaderFields ?? [:]
        OwnHeaders.apply(on: &r)

        // Where `suspend()` does not pause (swift-corelibs), fetching is done in pieces:
        // each request to the server carries a bounded Range, and the next piece only comes
        // once VLC has taken the previous one. If VLC does not read, no request is open at
        // the server any more, without depending on `cancel()`, which takes effect late there.
        let erbeten = Line.haltActs || petition.procedure != "GET"
            || namedList
            ? nil : Self.sectionRead(petition.headers["range"])
        if let e = erbeten {
            r.setValue("bytes=\(e.from)-\(Self.pieceEnd(since: e.from, until: e.until))",
                       forHTTPHeaderField: "Range")
        }

        let conduit = Line(usual: usual) { Plug.isGone(v) }
        let task = start(r, conduit)
        defer { task?.cancel() }

        let path = url.path
        guard let answer = conduit.waitResponse() else {
            Self.log?("[Weiterleiter] \(petition.procedure) \(path) → keine Antwort vom Server")
            Plug.dispatch(v, Self.header(502, [:], length: 0)); return
        }
        let section = petition.headers["range"].map { " \($0)" } ?? ""
        Self.log?("[Weiterleiter] \(petition.procedure) \(path)\(section) → \(answer.statusCode)")

        var fields: [String: String] = [:]
        for name in ["Content-Type", "Content-Length", "Content-Range", "Accept-Ranges",
                     "Last-Modified", "ETag"] {
            if let w = answer.value(forHTTPHeaderField: name) { fields[name] = w }
        }
        if answer.value(forHTTPHeaderField: "Content-Encoding") != nil {
            fields["Content-Length"] = nil
        }
        var status = answer.statusCode

        // In pieces only if the server served the Range exactly like that. Otherwise (200
        // without Range, total length unknown) it runs as before in one go, with the upper
        // limit as the last stop.
        var proceed: (since: Int, until: Int)?
        if let e = erbeten, status == 206,
           let part = Self.contentSectionRead(answer.value(forHTTPHeaderField: "Content-Range")),
           part.from == e.from {
            let until = min(e.until ?? part.total - 1, part.total - 1)
            if petition.headers["range"] == nil {
                status = 200
                fields["Content-Range"] = nil
                fields["Content-Length"] = String(part.total)
            } else {
                fields["Content-Range"] = "bytes \(e.from)-\(until)/\(part.total)"
                fields["Content-Length"] = String(until - e.from + 1)
            }
            if part.until < until { proceed = (part.until + 1, until) }
        }

        let type = (fields["Content-Type"] ?? "").lowercased()
        // Where the answer came from, after every redirect.
        let from = answer.url ?? url
        var list = type.contains("mpegurl") || namedList || Self.isListName(from)
        // The player knows a playlist by its beginning, so that counts here, too.
        if !list, petition.procedure == "GET", [200, 206].contains(answer.statusCode), Self.typeIsOpen(type) { list = conduit.startsList() }
        if list {
            // Another length than the server's, and always the whole of it.
            for name in ["Content-Length", "Content-Range", "Accept-Ranges", "ETag"] { fields[name] = nil }
            if status == 206 { status = 200 }
        }
        if petition.procedure == "HEAD" {
            Plug.dispatch(v, Self.header(status, fields, length: nil)); return
        }
        if list {
            // Of a playlist only the whole can be rewritten.
            let part = answer.statusCode == 206 && Self.isPart(answer.value(forHTTPHeaderField: "Content-Range"))
            guard !part, let raw = conduit.everything(until: Self.listsLimit) else {
                Plug.dispatch(v, Self.header(502, [:], length: 0)); return
            }
            let text = String(decoding: raw, as: UTF8.self)
            let new = Data(listWrite(text, mark: mark, asked: url, from: from, sent: r, elsewhere: conduit.elsewhere).utf8)
            Plug.dispatch(v, Self.header(status, fields, length: new.count))
            Plug.dispatch(v, new)
            return
        }

        let chunks = fields["Content-Length"] == nil && status != 204
        if chunks { fields["Transfer-Encoding"] = "chunked" }
        guard Plug.dispatch(v, Self.header(status, fields, length: nil)) else { return }
        var sent = 0
        guard nextGive(conduit, an: v, path: path, sent: &sent, chunks: chunks) else { return }
        if chunks {
            // Only a body that is whole gets its end.
            if conduit.whole { Plug.dispatch(v, Data("0\r\n\r\n".utf8)) }
            return
        }

        // The further pieces. If the file changes in between, the server answers If-Range
        // with 200; the connection then ends, and VLC resumes with `:http-reconnect`.
        if r.value(forHTTPHeaderField: "If-Range") == nil {
            if let eTag = fields["ETag"], !eTag.hasPrefix("W/") {
                r.setValue(eTag, forHTTPHeaderField: "If-Range")
            } else if let date = fields["Last-Modified"] {
                r.setValue(date, forHTTPHeaderField: "If-Range")
            }
        }
        while let w = proceed {
            let since = w.since, until = w.until
            let end = Self.pieceEnd(since: since, until: until)
            r.setValue("bytes=\(since)-\(end)", forHTTPHeaderField: "Range")
            let l = Line(usual: usual) { Plug.isGone(v) }
            let a = start(r, l)
            defer { a?.cancel() }
            guard let quickReply = l.waitResponse(), quickReply.statusCode == 206,
                  let part = Self.contentSectionRead(quickReply.value(forHTTPHeaderField: "Content-Range")),
                  part.from == since, part.until >= since else {
                Self.log?("[Weiterleiter] \(path) Stück ab \(since) nicht bedient")
                return
            }
            guard nextGive(l, an: v, path: path, sent: &sent) else { return }
            proceed = part.until < until ? (part.until + 1, until) : nil
        }
    }

    /// Piece size where throttling is only possible this way.
    static let piece = 16 << 20

    /// `nil` once the player is gone (``end()``): an invalidated session takes no task any more.
    ///
    /// On Apple the forwarder reads itself (``ServerReader``): `URLSession` there keeps the head until the first bytes and takes
    /// some breaks for the end.
    private func start(_ r: URLRequest, _ conduit: Line) -> StreamSource? {
        #if canImport(Network)
        barrier.lock()
        defer { barrier.unlock() }
        guard !ended else { conduit.end(whole: false); return nil }
        let reader = ServerReader(r, conduit, patience: session.configuration.timeoutIntervalForRequest) { [weak self, weak conduit] r in
            guard let self, let conduit else { return nil }
            return self.startSystem(r, conduit)
        }
        conduit.task = reader
        readers.add(reader)
        reader.start()
        return reader
        #else
        return startSystem(r, conduit)
        #endif
    }

    private func startSystem(_ r: URLRequest, _ conduit: Line) -> StreamSource? {
        barrier.lock()
        defer { barrier.unlock() }
        guard !ended else { conduit.end(whole: false); return nil }
        let task = session.dataTask(with: r)
        #if !canImport(Network)
        conduit.task = task
        #endif
        distributor.register(conduit, for: task)
        task.resume()
        return task
    }

    /// Everything from the line to VLC; `false` if VLC no longer reads.
    private func nextGive(_ conduit: Line, an v: Plug.Handle, path: String,
                             sent: inout Int, chunks: Bool = false) -> Bool {
        while let piece = conduit.nextItem() {
            let size = "\(String(piece.count, radix: 16))\r\n"
            guard !chunks || Plug.dispatch(v, Data(size.utf8)), Plug.dispatch(v, piece),
                  !chunks || Plug.dispatch(v, Data("\r\n".utf8)) else {
                Self.log?("[Weiterleiter] \(path) abgebrochen nach \(sent) Bytes")
                return false
            }
            sent += piece.count
        }
        return true
    }

    /// Last byte of the piece from `from`, at most up to `until`.
    static func pieceEnd(since from: Int, until: Int?) -> Int {
        let end = from + piece - 1
        return until.map { min($0, end) } ?? end
    }

    /// `Range` from VLC: without the header everything from 0, otherwise `bytes=N-` or
    /// `bytes=N-E`. Suffix and multiple ranges: `nil`, handled in one go.
    static func sectionRead(_ w: String?) -> (from: Int, until: Int?)? {
        guard let w else { return (0, nil) }
        let t = w.trimmingCharacters(in: .whitespaces)
        guard t.hasPrefix("bytes="), !t.contains(",") else { return nil }
        let z = t.dropFirst(6).split(separator: "-", maxSplits: 1, omittingEmptySubsequences: false)
        guard z.count == 2, let from = Int(z[0].trimmingCharacters(in: .whitespaces)) else { return nil }
        let behind = z[1].trimmingCharacters(in: .whitespaces)
        if behind.isEmpty { return (from, nil) }
        guard let until = Int(behind), until >= from else { return nil }
        return (from, until)
    }

    /// `Content-Range: bytes A-B/T` with known total length.
    static func contentSectionRead(_ w: String?) -> (from: Int, until: Int, total: Int)? {
        guard let w, w.hasPrefix("bytes ") else { return nil }
        let z = w.dropFirst(6).split(separator: "/")
        guard z.count == 2, let total = Int(z[1]) else { return nil }
        let b = z[0].split(separator: "-")
        guard b.count == 2, let from = Int(b[0]), let until = Int(b[1]),
              from <= until, until < total else { return nil }
        return (from, until, total)
    }

    // MARK: Playlists

    /// Redirect absolute addresses and root-relative paths in an HLS playlist to the
    /// forwarder. Relative ones stay as they are; VLC resolves them against the playlist's
    /// address, which already points here.
    ///
    /// `asked` is where the list was asked for, `from` where it came from. Is that another place, everything in the list is
    /// resolved from there and written out in full, the relative addresses too. `sent` asked for it: an address at another
    /// server is left without what it signed in with. `elsewhere`: the way led over another server.
    func listWrite(_ text: String, mark: String, asked: URL, from: URL, sent: URLRequest? = nil, elsewhere: Bool = false) -> String {
        func bend(_ a: String) -> String {
            let small = a.lowercased()
            let whole = a.hasPrefix("//") || small.hasPrefix("http://") || small.hasPrefix("https://")
            if !elsewhere, !whole, Self.samePlace(asked, from) { return a.hasPrefix("/") ? "/\(mark)\(a)" : a }
            guard let piece = URL(string: a, relativeTo: from)?.absoluteURL,
                  ["http", "https"].contains(piece.scheme?.lowercased() ?? "") else { return a }
            guard !elsewhere, OriginGuard.sameServer(asked, piece) || OriginGuard.sameServer(from, piece) else {
                // Also when there are own headers for that address, too: the player fetches it itself, with nothing.
                return AddressAccess.without(piece, sentBy: sent).absoluteString
            }
            // With `signIns` also a piece that carries none: a list below this one may name addresses that do.
            let own = Self.known(piece, asked: asked, from: from) ?? piece
            return address(for: own, mine: signIns || !OwnHeaders.of(own).isEmpty).absoluteString
        }
        // By scalars: "\r\n" is a single character, and a list with such line ends would stay one row.
        // A byte order mark would make the first row an address.
        let rows = text.unicodeScalars.drop { $0 == "\u{FEFF}" }.split(separator: "\n", omittingEmptySubsequences: false).map { raw -> String in
            var row = String(raw)
            let cr = row.hasSuffix("\r")
            if cr { row.removeLast() }
            let trimmed = row.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty {
                // stays
            } else if trimmed.hasPrefix("#") {
                // URI="…" in EXT-X-MAP, EXT-X-MEDIA, EXT-X-KEY …
                if let a = row.range(of: "URI=\""),
                   let e = row[a.upperBound...].firstIndex(of: "\"") {
                    let alt = String(row[a.upperBound..<e])
                    row.replaceSubrange(a.upperBound..<e, with: bend(alt))
                }
            } else {
                row = bend(trimmed)
            }
            return cr ? row + "\r" : row
        }
        return rows.joined(separator: "\n")
    }

    static func isListName(_ url: URL) -> Bool { url.pathExtension.lowercased() == "m3u8" }

    /// Whether a body that begins with `head` is a playlist, whatever its type and its name say; `nil` while more of it is needed.
    static func startsList(_ head: [UInt8]) -> Bool? {
        let bom: [UInt8] = [0xEF, 0xBB, 0xBF], tag = Array("#EXTM3U".utf8)
        if head.count < bom.count, bom.starts(with: head) { return nil }
        let text = head.dropFirst(head.starts(with: bom) ? bom.count : 0).drop { [0x20, 0x09, 0x0A, 0x0C, 0x0D].contains($0) }
        if text.starts(with: tag) { return true }
        return tag.starts(with: text) && head.count < 64 ? nil : false
    }

    /// Whether the type leaves open what a body is, so that its beginning has to tell. Picture and sound are named clearly: their
    /// head goes on at once, as a slow tuner may send the first bytes long after it and the player waits only for so long. The
    /// types of playlists (`audio/mpegurl`) are known before this is asked.
    static func typeIsOpen(_ type: String) -> Bool {
        let type = type.trimmingCharacters(in: .whitespaces).lowercased()
        return !["video/", "audio/", "image/"].contains { type.hasPrefix($0) }
    }

    /// Whether an answer with this `Content-Range` is only a part of its file.
    static func isPart(_ w: String?) -> Bool {
        contentSectionRead(w).map { $0.from > 0 || $0.until + 1 < $0.total } ?? false
    }

    /// The same server and path: a relative address means the same from both.
    private static func samePlace(_ a: URL, _ b: URL) -> Bool { origin(a) == origin(b) && a.path == b.path }

    private static func origin(_ url: URL) -> String {
        let scheme = url.scheme?.lowercased() ?? ""
        return "\(scheme)://\(url.host?.lowercased() ?? ""):\(url.port ?? (scheme == "https" ? 443 : 80))"
    }

    /// The own server went from http to https on the way: what its list names there is asked for at the http address the own
    /// headers belong to. The server sends it on again, and ``OriginGuard`` decides again whether the headers go along.
    private static func known(_ piece: URL, asked: URL, from: URL) -> URL? {
        guard asked.scheme?.lowercased() == "http", from.scheme?.lowercased() == "https",
              asked.host?.lowercased() == from.host?.lowercased(), origin(piece) == origin(from),
              OwnHeaders.of(piece).isEmpty,
              var parts = URLComponents(url: piece, resolvingAgainstBaseURL: true) else { return nil }
        parts.scheme = asked.scheme
        parts.port = asked.port
        // Outside the folder of the headers there is no reason to leave https.
        guard let known = parts.url, !OwnHeaders.of(known).isEmpty else { return nil }
        return known
    }

    // MARK: Response head

    static func header(_ status: Int, _ fields: [String: String], length: Int?) -> Data {
        let reason: String
        switch status {
        case 200: reason = "OK"
        case 206: reason = "Partial Content"
        case 404: reason = "Not Found"
        case 405: reason = "Method Not Allowed"
        case 502: reason = "Bad Gateway"
        default: reason = "Status"
        }
        var s = "HTTP/1.1 \(status) \(reason)\r\n"
        for (n, w) in fields.sorted(by: { $0.key < $1.key }) { s += "\(n): \(w)\r\n" }
        if let length { s += "Content-Length: \(length)\r\n" }
        s += "Connection: close\r\n\r\n"
        return Data(s.utf8)
    }
}

// MARK: - Reading the request

struct RequestHeader {
    let procedure: String
    let target: String
    /// Names in lower case.
    let headers: [String: String]

    /// Read up to the blank line. More than 64 KiB of head is not a VLC request.
    static func read(_ v: Plug.Handle) -> RequestHeader? {
        var buffer = [UInt8]()
        let end: [UInt8] = [13, 10, 13, 10]
        var piece = [UInt8](repeating: 0, count: 4096)
        while buffer.count < 65536 {
            let n = Plug.read(v, &piece)
            guard n > 0 else { return nil }
            buffer.append(contentsOf: piece[0..<n])
            if buffer.count >= 4, let _ = buffer.indices.dropLast(3).first(where: {
                buffer[$0] == end[0] && buffer[$0 + 1] == end[1]
                    && buffer[$0 + 2] == end[2] && buffer[$0 + 3] == end[3]
            }) { return dismantle(String(decoding: buffer, as: UTF8.self)) }
        }
        return nil
    }

    static func dismantle(_ text: String) -> RequestHeader? {
        let rows = text.components(separatedBy: "\r\n")
        let first = rows.first?.split(separator: " ") ?? []
        guard first.count >= 2 else { return nil }
        var headers: [String: String] = [:]
        for z in rows.dropFirst() {
            guard let d = z.firstIndex(of: ":") else { continue }
            let n = z[..<d].trimmingCharacters(in: .whitespaces).lowercased()
            headers[n] = z[z.index(after: d)...].trimmingCharacters(in: .whitespaces)
        }
        return RequestHeader(procedure: String(first[0]), target: String(first[1]), headers: headers)
    }
}

// MARK: - Between URLSession and a connection's thread

/// What comes from the server waits here until the thread sends it to VLC.
final class Line: @unchecked Sendable {
    /// **Pausing only on Apple.** In swift-corelibs-foundation (Android, Linux, Windows)
    /// `suspend()` does not stop the transfer: measured on Android, it paused at 8 MiB and
    /// data kept arriving, and a task cancelled afterwards never reported its end. There
    /// the forwarder fetches in pieces (``Stromweiterleiter/stueck``); the upper limit
    /// remains for servers that do not serve Range.
    #if canImport(Darwin)
    static let haltActs = true
    #else
    static let haltActs = false
    #endif

    private let requirement = NSCondition()
    private var answer: HTTPURLResponse?
    private var pieces: [Data] = []
    private var waiting = 0
    private var done = false
    private var halted = false
    private var broken = false
    private var led = false
    weak var task: StreamSource?
    /// What the player itself says under a name one of the own headers may have.
    let usual: [String: String]

    /// Whether the player closed its connection.
    private let gone: @Sendable () -> Bool

    init(usual: [String: String] = [:], gone: @escaping @Sendable () -> Bool = { false }) {
        self.usual = usual
        self.gone = gone
    }

    /// Waits for news of the server, and ends the request when the player leaves meanwhile. **The caller holds the lock.**
    private func hearNews() {
        guard !requirement.wait(until: Date(timeIntervalSinceNow: 1)), !done, gone() else { return }
        done = true
        broken = true
        task?.cancel()
    }

    func responsePresent(_ a: URLResponse) {
        requirement.lock()
        answer = a as? HTTPURLResponse
        if answer == nil { done = true }
        requirement.broadcast(); requirement.unlock()
    }

    func data(_ d: Data) {
        requirement.lock()
        // After the abort, URLSession still delivers what was already queued; that is no
        // longer sent, so it is not held either.
        guard !done else { requirement.unlock(); return }
        pieces.append(d)
        waiting += d.count
        if waiting > StreamForwarder.upperLimit {
            done = true
            broken = true
            task?.cancel()
        } else if Self.haltActs && !halted && waiting > StreamForwarder.haltOff {
            halted = true
            task?.suspend()
        }
        requirement.broadcast(); requirement.unlock()
    }

    /// `whole`: the server sent everything it had to.
    func end(whole: Bool) {
        requirement.lock()
        done = true
        if !whole { broken = true }
        requirement.broadcast(); requirement.unlock()
    }

    /// The body came to its end; asked after the last ``nextItem()``.
    var whole: Bool { requirement.lock(); defer { requirement.unlock() }; return done && !broken }

    /// The way led over another server; settled once the answer is there.
    var elsewhere: Bool { requirement.lock(); defer { requirement.unlock() }; return led }
    func ledElsewhere() { requirement.lock(); led = true; requirement.unlock() }

    func waitResponse() -> HTTPURLResponse? {
        requirement.lock(); defer { requirement.unlock() }
        while answer == nil && !done { hearNews() }
        return answer
    }

    /// Whether the body begins as a playlist does. Waits for its first bytes and leaves them where they are.
    func startsList() -> Bool {
        requirement.lock(); defer { requirement.unlock() }
        while true {
            if let known = StreamForwarder.startsList(Array(pieces.joined().prefix(128))) { return known }
            if done { return false }
            hearNews()
        }
    }

    /// The next piece, `nil` at the end.
    func nextItem() -> Data? {
        requirement.lock(); defer { requirement.unlock() }
        while pieces.isEmpty && !done { hearNews() }
        guard !pieces.isEmpty else { return nil }
        let d = pieces.count == 1 ? pieces[0] : pieces.reduce(into: Data()) { $0.append($1) }
        pieces.removeAll(keepingCapacity: true)
        waiting = 0
        if halted && waiting < StreamForwarder.nextOff {
            halted = false
            task?.resume()
        }
        return d
    }

    /// The whole body, only for playlists.
    func everything(until limit: Int) -> Data? {
        var d = Data()
        while let s = nextItem() {
            d.append(s)
            if d.count > limit { return nil }
        }
        return d
    }
}

/// The session's single delegate; assigns each callback to its line.
final class Splitter: OriginGuard, URLSessionDataDelegate, @unchecked Sendable {
    private let barrier = NSLock()
    private var conduits: [Int: Line] = [:]

    func register(_ l: Line, for a: URLSessionTask) {
        barrier.lock(); conduits[a.taskIdentifier] = l; barrier.unlock()
    }

    private func conduit(_ a: URLSessionTask) -> Line? {
        barrier.lock(); defer { barrier.unlock() }
        return conduits[a.taskIdentifier]
    }

    override func urlSession(_ session: URLSession, task: URLSessionTask,
                             willPerformHTTPRedirection response: HTTPURLResponse,
                             newRequest request: URLRequest,
                             completionHandler: @escaping (URLRequest?) -> Void) {
        var next = Self.next(request, after: response, of: task)
        if next != nil, let from = response.url ?? task.currentRequest?.url, let goal = request.url, !Self.sameServer(from, goal),
           let line = conduit(task) {
            line.ledElsewhere()
            for name in ["User-Agent", "Range", "Accept"] where next?.value(forHTTPHeaderField: name) == nil {
                next?.setValue(line.usual[name], forHTTPHeaderField: name)
            }
        }
        completionHandler(next)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask,
                    didReceive response: URLResponse,
                    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        conduit(dataTask)?.responsePresent(response)
        completionHandler(.allow)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        conduit(dataTask)?.data(data)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        barrier.lock()
        let l = conduits.removeValue(forKey: task.taskIdentifier)
        barrier.unlock()
        l?.end(whole: error == nil)
    }
}

// MARK: - Sockets, per platform

/// The little BSD sockets surface the forwarder needs. Winsock is named almost the
/// same but takes different types.
enum Plug {
    #if os(Windows)
    typealias Handle = SOCKET
    static let winsock: Void = {
        var d = WSADATA()
        _ = WSAStartup(0x0202, &d)
    }()
    #else
    typealias Handle = Int32
    #endif

    /// Bind to 127.0.0.1, preferably to `preferred`, otherwise to a free port.
    static func eavesdrop(preferred: UInt16) -> (Handle, UInt16)? {
        if preferred != 0, let g = eavesdrop(port: preferred) { return g }
        return eavesdrop(port: 0)
    }

    private static func eavesdrop(port: UInt16) -> (Handle, UInt16)? {
        #if os(Windows)
        _ = winsock
        let g = socket(AF_INET, SOCK_STREAM, 0)
        guard g != INVALID_SOCKET else { return nil }
        #else
        #if canImport(Glibc) && !os(Android)
        let g = socket(AF_INET, Int32(SOCK_STREAM.rawValue), 0)
        #else
        let g = socket(AF_INET, SOCK_STREAM, 0)
        #endif
        guard g >= 0 else { return nil }
        var one: Int32 = 1
        _ = setsockopt(g, SOL_SOCKET, SO_REUSEADDR, &one, socklen_t(MemoryLayout<Int32>.size))
        #endif

        var a = sockaddr_in()
        #if canImport(Darwin)
        a.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        #endif
        #if os(Windows)
        a.sin_family = ADDRESS_FAMILY(AF_INET)
        #else
        a.sin_family = sa_family_t(AF_INET)
        #endif
        a.sin_port = port.bigEndian
        _ = inet_pton(AF_INET, "127.0.0.1", &a.sin_addr)

        let size = MemoryLayout<sockaddr_in>.size
        let bound = withUnsafePointer(to: &a) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                #if os(Windows)
                bind(g, $0, Int32(size)) == 0
                #else
                bind(g, $0, socklen_t(size)) == 0
                #endif
            }
        }
        guard bound, listen(g, 16) == 0 else { close(g); return nil }

        var b = sockaddr_in()
        #if os(Windows)
        var l = Int32(size)
        #else
        var l = socklen_t(size)
        #endif
        _ = withUnsafeMutablePointer(to: &b) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(g, $0, &l) }
        }
        return (g, UInt16(bigEndian: b.sin_port))
    }

    /// Connect to 127.0.0.1, only for the tests that play VLC.
    static func linkUp(port: UInt16) -> Handle? {
        #if os(Windows)
        _ = winsock
        let g = socket(AF_INET, SOCK_STREAM, 0)
        guard g != INVALID_SOCKET else { return nil }
        #elseif canImport(Glibc) && !os(Android)
        let g = socket(AF_INET, Int32(SOCK_STREAM.rawValue), 0)
        guard g >= 0 else { return nil }
        #else
        let g = socket(AF_INET, SOCK_STREAM, 0)
        guard g >= 0 else { return nil }
        #endif
        var a = sockaddr_in()
        #if canImport(Darwin)
        a.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        var one: Int32 = 1
        _ = setsockopt(g, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
        #endif
        #if os(Windows)
        a.sin_family = ADDRESS_FAMILY(AF_INET)
        #else
        a.sin_family = sa_family_t(AF_INET)
        #endif
        a.sin_port = port.bigEndian
        _ = inet_pton(AF_INET, "127.0.0.1", &a.sin_addr)
        let size = MemoryLayout<sockaddr_in>.size
        let ok = withUnsafePointer(to: &a) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                #if os(Windows)
                connect(g, $0, Int32(size)) == 0
                #else
                connect(g, $0, socklen_t(size)) == 0
                #endif
            }
        }
        guard ok else { close(g); return nil }
        return g
    }

    static func acceptConnection(_ g: Handle) -> Handle? {
        let v = accept(g, nil, nil)
        #if os(Windows)
        guard v != INVALID_SOCKET else { return nil }
        #else
        guard v >= 0 else { return nil }
        var one: Int32 = 1
        #if canImport(Darwin)
        _ = setsockopt(v, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
        #endif
        // The head and the first bytes are small: they do not wait for each other.
        _ = setsockopt(v, Int32(IPPROTO_TCP), TCP_NODELAY, &one, socklen_t(MemoryLayout<Int32>.size))
        #endif
        return v
    }

    /// An interrupted `accept` is not an end.
    static func anotherTime() -> Bool {
        #if os(Windows)
        return false
        #else
        return errno == EINTR || errno == ECONNABORTED
        #endif
    }

    static func readDeadline(_ g: Handle, seconds: Int) {
        #if os(Windows)
        var ms = DWORD(seconds * 1000)
        _ = withUnsafePointer(to: &ms) {
            $0.withMemoryRebound(to: CChar.self, capacity: 4) {
                setsockopt(g, SOL_SOCKET, SO_RCVTIMEO, $0, Int32(MemoryLayout<DWORD>.size))
            }
        }
        #else
        var t = timeval()
        t.tv_sec = .init(seconds)
        #if os(Android) && arch(arm)
        // 32-bit Android (many TVs): `SO_RCVTIMEO` is a macro with `sizeof` there that Swift
        // does not import. time_t is 32 bit here, so the old value applies.
        let option = SO_RCVTIMEO_OLD
        #else
        let option = SO_RCVTIMEO
        #endif
        _ = setsockopt(g, SOL_SOCKET, option, &t, socklen_t(MemoryLayout<timeval>.size))
        #endif
    }

    static func read(_ g: Handle, _ buffer: inout [UInt8]) -> Int {
        let count = buffer.count
        return buffer.withUnsafeMutableBytes { p in
            #if os(Windows)
            Int(recv(g, p.baseAddress?.assumingMemoryBound(to: CChar.self), Int32(count), 0))
            #else
            recv(g, p.baseAddress, count, 0)
            #endif
        }
    }

    /// Whether the other side closed the connection. It has said everything, so there is nothing else to come from it.
    static func isGone(_ g: Handle) -> Bool {
        #if os(Windows)
        // Asked without waiting only there where this runs.
        return false
        #else
        var one: UInt8 = 0
        let n = recv(g, &one, 1, Int32(MSG_PEEK) | Int32(MSG_DONTWAIT))
        return n == 0 || (n < 0 && errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR)
        #endif
    }

    /// Send everything. `false` as soon as the other side is gone.
    @discardableResult
    static func dispatch(_ g: Handle, _ data: Data) -> Bool {
        data.withUnsafeBytes { p -> Bool in
            guard let base = p.baseAddress else { return true }
            var since = 0
            while since < p.count {
                #if os(Windows)
                let n = Int(send(g, base.advanced(by: since).assumingMemoryBound(to: CChar.self),
                                 Int32(p.count - since), 0))
                #elseif canImport(Darwin)
                let n = send(g, base.advanced(by: since), p.count - since, 0)
                #else
                let n = send(g, base.advanced(by: since), p.count - since, Int32(MSG_NOSIGNAL))
                #endif
                if n <= 0 {
                    #if !os(Windows)
                    if n < 0 && errno == EINTR { continue }
                    #endif
                    return false
                }
                since += n
            }
            return true
        }
    }

    /// Ends the connection and wakes whoever reads or writes on it; its thread closes the socket.
    static func hangUp(_ g: Handle) {
        #if os(Windows)
        _ = shutdown(g, SD_BOTH)
        #else
        _ = shutdown(g, Int32(SHUT_RDWR))
        #endif
    }

    static func close(_ g: Handle) {
        #if os(Windows)
        _ = closesocket(g)
        #else
        _ = closeRawDescriptor(g)
        #endif
    }
}

#if !os(Windows)
/// The C `close`, out of reach of `Plug.close`, which would call itself.
private func closeRawDescriptor(_ g: Int32) -> Int32 { close(g) }
#endif
