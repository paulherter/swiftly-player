import Foundation
// On Linux, URLSession is in a separate module, not in Foundation. Apple
// platforms have no such module, so the import is conditional and does nothing there.
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Quick Connect: authorize a code shown on another device.
///
/// The flow is the reverse of what the name suggests. This device does not sign in;
/// the TV shows a six-digit code and this already signed-in device authorizes it.
/// That is why it sits in the profile menu and not on the sign-in page.
extension JellyfinClient {

    /// Whether the server offers Quick Connect at all. Jellyfin answers 200 with `true` or `false`,
    /// Emby 404.
    public func quickConnectAddBar() async -> Bool {
        guard let req = try? rawRequest("QuickConnect/Enabled", method: "GET"),
              let (data, answer) = try? await rawSession.data(for: req),
              let http = answer as? HTTPURLResponse, http.statusCode == 200 else {
            return false
        }
        return String(data: data, encoding: .utf8)?.lowercased().contains("true") ?? false
    }

    /// Authorizes the code. Throws with a readable reason so the UI does not have to
    /// show a generic “Error”.
    public func quickConnectShare(code: String) async throws {
        let session = try requireSessionForReporting()
        let clean = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard clean.count >= 4 else { throw JellyfinError.transport(translated("Der Code ist zu kurz.")) }

        // **No `userId`.** The parameter is optional, and setting it asks the server for access
        // to *that* user; for the 403 the 10.11.11 spec literally says “Unknown user id”.
        //
        // Without the parameter the signed-in user applies, which is always the right one:
        // only someone signed in here can authorize anyway.
        // The session is still required: without a token the call has no sender.
        let req = try rawRequest(
            "QuickConnect/Authorize", method: "POST",
            query: [URLQueryItem(name: "code", value: clean)])

        let (data, answer) = try await rawSession.signedData(for: req)
        guard let http = answer as? HTTPURLResponse else {
            throw JellyfinError.transport(translated("Der Server hat nicht geantwortet."))
        }
        switch http.statusCode {
        case 200:
            // The server answers with true or false, not with an error.
            let text = String(data: data, encoding: .utf8)?.lowercased() ?? ""
            if text.contains("false") {
                throw JellyfinError.transport(translated("Der Code ist abgelaufen oder falsch."))
            }
        case 401:
            if Self.saysQuickConnectOff(data) {
                throw JellyfinError.transport(translated("Der Server hat Quick Connect abgeschaltet."))
            }
            // The Engine answers a wrong code this way.
            switch await signInState(session) {
            case .holds:
                throw JellyfinError.transport(translated("Der Code ist abgelaufen oder falsch."))
            case .refused:
                throw JellyfinError.http(status: 401, body: String(data: data.prefix(200), encoding: .utf8))
            case .unclear:
                throw JellyfinError.transport(translated("Der Server hat nicht geantwortet."))
            }
        case 404:
            // Jellyfin does not know the code: wrong or expired, it makes no difference.
            throw JellyfinError.transport(translated("Der Code ist abgelaufen oder falsch."))
        case 403:
            throw JellyfinError.transport(translated("Der Server hat die Anfrage abgelehnt"))
        case 503:
            throw await quickConnectUnavailable(data)
        default:
            throw JellyfinError.http(status: http.statusCode,
                                     body: String(data: data.prefix(200), encoding: .utf8))
        }
    }

    /// Jellyfin's 401 for Quick Connect switched off (the same sentence since 10.8), as a JSON string or as plain text.
    /// It says nothing about the sign-in. The same rule as the core's `says_switched_off`.
    static func saysQuickConnectOff(_ body: Data) -> Bool {
        let text = String(data: body, encoding: .utf8) ?? ""
        return text.trimmingCharacters(in: CharacterSet(charactersIn: "\"").union(.whitespacesAndNewlines))
            .lowercased() == "quick connect is disabled"
    }

    /// What the question for the signed-in user says about the sign-in.
    private enum SignInState {
        /// The server names the user: the token holds.
        case holds
        /// The server refuses the token.
        case refused
        /// No answer, or one that says neither.
        case unclear
    }

    /// Asks for the signed-in user. The same rule as the core's `sign_in_state`.
    private func signInState(_ session: Session) async -> SignInState {
        struct User: Decodable { let Id: String }
        guard let req = try? rawRequest("Users/\(session.userID)", method: "GET"),
              let (data, answer) = try? await rawSession.signedData(for: req),
              let http = answer as? HTTPURLResponse else { return .unclear }
        if http.statusCode == 401 { return .refused }
        guard http.statusCode == 200, let user = try? JSONDecoder().decode(User.self, from: data) else { return .unclear }
        func plain(_ id: String) -> String { id.replacingOccurrences(of: "-", with: "").lowercased() }
        return plain(user.Id) == plain(session.userID) ? .holds : .unclear
    }

    /// What a 503 to a Quick Connect call means: switched off, unless the server says that it is starting
    /// (``JellyfinError/saysStarting``). The bare word "Migrating" may mean a start but does not say so; then the
    /// Engine's own API is asked. The same rule as the core's `says_starting` and `may_be_starting`.
    func quickConnectUnavailable(_ body: Data) async -> JellyfinError {
        let answer = JellyfinError.http(status: 503, body: String(data: body, encoding: .utf8))
        if answer.saysStarting { return answer }
        if String(data: body, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) == "Migrating",
           var req = try? rawRequest("swiftly/v1/system", method: "GET") {
            req.timeoutInterval = 3
            if let (said, reply) = try? await rawSession.signedData(for: req, refusals: [503]),
               let http = reply as? HTTPURLResponse {
                let word = JellyfinError.http(status: http.statusCode, body: String(data: said, encoding: .utf8))
                if word.saysStarting { return word }
            }
        }
        return .transport(translated("Der Server hat Quick Connect abgeschaltet."))
    }
}

public extension JellyfinError {
    /// The server says that it is starting: a 503 whose body carries the code `starting`.
    var saysStarting: Bool {
        guard case let .http(503, body?) = self,
              let json = try? JSONSerialization.jsonObject(with: Data(body.utf8)) as? [String: Any] else { return false }
        return json["code"] as? String == "starting"
    }
}
