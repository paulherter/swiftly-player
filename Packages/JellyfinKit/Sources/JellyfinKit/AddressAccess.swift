import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// The sign-in inside an address. Pictures, streams and downloads carry it as a query value. It belongs to the
/// server the address was made for.
///
/// The one rule for every redirect guard: ``OriginGuard``, `RedirectGuard` in `SwiftlyCore` and in `Sources/RustUI` (which
/// compiles this file by itself, so it stays without anything else of the package).
public enum AddressAccess {
    /// `goal` without the parameters whose value `first`, our own first request, sent as access: in its query or in a header.
    /// Also one that holds such a value anywhere inside, as a sign-in page gets the whole address it came from (`rd=https%3A…`).
    /// Everything else stays byte for byte, else a signed address would no longer be valid.
    public static func without(_ goal: URL, sentBy first: URLRequest?) -> URL {
        guard let first, var parts = URLComponents(url: goal, resolvingAgainstBaseURL: true),
              let query = parts.percentEncodedQuery else { return goal }
        let secrets = values(of: first)
        let all = query.split(separator: "&", omittingEmptySubsequences: false)
        let kept = all.filter { !holds($0, secrets) }
        guard kept.count < all.count else { return goal }
        parts.percentEncodedQuery = kept.isEmpty ? nil : kept.joined(separator: "&")
        // Never `nil`: only pieces of a valid query were taken out.
        return parts.url ?? goal
    }

    /// Whether `address` itself carries a sign-in.
    public static func isIn(_ address: URL?) -> Bool { !inQuery(of: address).isEmpty }

    /// The values the user's own headers put under a name the app uses itself (`User-Agent`). Those names go along to another
    /// server, these values never do. Kept for the whole launch: a request on its way may outlive the entry.
    private final class Lent: @unchecked Sendable {
        let barrier = NSLock()
        var values: [String: Set<String>] = [:]
    }
    private static let lent = Lent()

    /// An own header `name` with `value` went into a request.
    public static func ownHeader(_ name: String, _ value: String) {
        let name = name.lowercased()
        // Every other name stays with its server anyway.
        guard telling.contains(name) else { return }
        lent.barrier.lock(); defer { lent.barrier.unlock() }
        lent.values[name, default: []].insert(value)
    }

    /// Whether `value` under `name` is the user's and not the app's.
    public static func isOwnHeader(_ name: String, _ value: String?) -> Bool {
        guard let value else { return false }
        lent.barrier.lock(); defer { lent.barrier.unlock() }
        return lent.values[name.lowercased()]?.contains(value) ?? false
    }

    /// The names under which Jellyfin, Emby and Plex take the sign-in in an address; `secret` belongs to Quick Connect, `pin`
    /// to a Plex profile. The same as in the core (`sign_in.rs`).
    private static let names: Set<String> = [
        "api_key", "apikey", "x-plex-token", "x-emby-token", "x-mediabrowser-token", "token", "access_token", "secret", "pin",
    ]

    /// Headers that say something about the request or the device. Every other one is access, also a name the user chose.
    private static let telling: Set<String> = [
        "accept", "accept-encoding", "accept-language", "cache-control", "connection", "content-length", "content-type", "host",
        "if-match", "if-modified-since", "if-none-match", "if-range", "origin", "pragma", "range", "referer", "upgrade", "user-agent",
    ]

    /// A shorter value of a cookie or of an own header ("1", "true") is no secret, and other parameters may hold the same. Inside
    /// another value a shorter token does not count either.
    private static let shortest = 8

    private static func inQuery(of address: URL?) -> Set<String> {
        var found: Set<String> = []
        let query = address.flatMap { URLComponents(url: $0, resolvingAgainstBaseURL: true) }?.percentEncodedQuery ?? ""
        for piece in query.split(separator: "&") {
            guard let mark = piece.firstIndex(of: "="), names.contains(plain(piece[..<mark]).lowercased()) else { continue }
            found.insert(plain(piece[piece.index(after: mark)...]))
        }
        found.remove("")
        return found
    }

    private static func values(of request: URLRequest) -> Set<String> {
        var found = inQuery(of: request.url)
        for (name, value) in request.allHTTPHeaderFields ?? [:] {
            let name = name.lowercased()
            if names.contains(name) {
                found.insert(value)
            } else if name.hasSuffix("authorization") {
                found.insert(signIn(value))
            } else if name == "cookie" {
                for cookie in value.split(separator: ";") {
                    guard let mark = cookie.firstIndex(of: "=") else { continue }
                    let held = plain(cookie[cookie.index(after: mark)...])
                    if held.count >= shortest { found.insert(held) }
                }
            } else if !telling.contains(name), !name.hasPrefix("x-plex-"), !name.hasPrefix("sec-"), value.count >= shortest {
                found.insert(value)
            }
        }
        found.remove("")
        return found
    }

    /// `MediaBrowser Client="…", Token="…"` holds it by name, every other scheme (`Bearer …`) right after its own.
    private static func signIn(_ value: String) -> String {
        if let mark = value.range(of: "Token=\"", options: .caseInsensitive) {
            return String(value[mark.upperBound...].prefix { $0 != "\"" })
        }
        return value.firstIndex(of: " ").map { String(value[value.index(after: $0)...]) } ?? value
    }

    /// Whether the value of `piece` (all of it when it has no name) is one of `secrets` or has a longer one inside. An address in a
    /// value is encoded once more, and what it holds had been before: looked at as it came and decoded up to three times.
    private static func holds(_ piece: Substring, _ secrets: Set<String>) -> Bool {
        var value = piece.firstIndex(of: "=").map { String(piece[piece.index(after: $0)...]) } ?? String(piece)
        if secrets.contains(plain(value[...])) { return true }
        let long = secrets.filter { $0.count >= shortest }
        for _ in 0 ... 3 {
            if long.contains(where: { value.contains($0) }) { return true }
            let next = plain(value[...])
            if next == value { return false }
            value = next
        }
        return false
    }

    /// Decoded once. A `%` that begins no code stays: `removingPercentEncoding` would give up on the whole text.
    private static func plain(_ text: Substring) -> String {
        let bytes = Array(text.utf8)
        var out: [UInt8] = [], i = 0
        while i < bytes.count {
            if bytes[i] == UInt8(ascii: "%"), i + 2 < bytes.count,
               let high = Character(UnicodeScalar(bytes[i + 1])).hexDigitValue, let low = Character(UnicodeScalar(bytes[i + 2])).hexDigitValue {
                out.append(UInt8(high * 16 + low))
                i += 3
            } else {
                out.append(bytes[i])
                i += 1
            }
        }
        return String(decoding: out, as: UTF8.self)
    }
}

/// A POST at a 301 or 302. `URLSession` goes on with a GET without content, and what the app wanted to say is lost without a word.
/// Most services in front of a server lead from http to https just so.
public enum RedirectedContent {
    /// `request`, what the system would send next, with method and content of the call it answers: only where the own server leads
    /// from http to https at exactly the same name. A 303 asks for a GET, and every other way stays the system's.
    ///
    /// Judged by the step that was answered: what became a GET on the way stays one.
    public static func kept(_ request: URLRequest, after response: HTTPURLResponse, of task: URLSessionTask) -> URLRequest {
        guard let first = task.originalRequest, let method = first.httpMethod, ![nil, method].contains(request.httpMethod),
              [301, 302].contains(response.statusCode), let from = response.url, let goal = request.url,
              ["http", "ws"].contains(from.scheme?.lowercased() ?? ""), ["https", "wss"].contains(goal.scheme?.lowercased() ?? ""),
              let host = from.host?.lowercased(), host == goal.host?.lowercased(),
              (task.currentRequest ?? first).httpMethod == method, first.httpBodyStream == nil
        else { return request }
        var next = request
        next.httpMethod = method
        next.httpBody = first.httpBody
        next.setValue(first.value(forHTTPHeaderField: "Content-Type"), forHTTPHeaderField: "Content-Type")
        return next
    }
}
