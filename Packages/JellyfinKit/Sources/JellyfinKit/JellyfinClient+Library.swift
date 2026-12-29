import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// What the Seerr screens ask of the media server: which library item carries a TMDB id, and a new scan.
extension JellyfinClient {

    /// The id of the library item (film or series) whose `ProviderIds.Tmdb` is `tmdb`, `nil` when the
    /// server has none. The server filters (`AnyProviderIdEquals`); the answer is checked again here, so
    /// a server that ignores the filter cannot hand back an unrelated title.
    public func itemID(tmdb: Int, series: Bool) async throws -> String? {
        try await itemID(tmdb: tmdb, kind: series ? "Series" : "Movie")
    }

    /// The same for any item kind that carries a TMDB id (`Movie`, `Series`, `Person`, `BoxSet`)
    /// search shows a person or collection hit of Seerr only when the own server has it.
    ///
    /// **With `title`, the server's own search comes first.** Jellyfin 10.11+ and the Engine ignore
    /// `AnyProviderIdEquals` and answer with the whole library; at `Limit=200` a title in a larger library was
    /// then simply missing, and Search opened Seerr's request page for a film the server has.
    /// The search by name is small and exact; every answer is still checked against the TMDB id itself.
    public func itemID(tmdb: Int, kind: String, title: String? = nil) async throws -> String? {
        if let title, !title.trimmingCharacters(in: .whitespaces).isEmpty,
           let found = try await itemID(tmdb: tmdb, kind: kind, extra: [.init(name: "searchTerm", value: title)], limit: 50) {
            return found
        }
        return try await itemID(tmdb: tmdb, kind: kind,
                                extra: [.init(name: "AnyProviderIdEquals", value: "tmdb.\(tmdb)")], limit: 200)
    }

    private func itemID(tmdb: Int, kind: String, extra: [URLQueryItem], limit: Int) async throws -> String? {
        let s = try requireSessionForReporting()
        let req = try rawRequest("Items", method: "GET", query: [
            .init(name: "userId", value: s.userID),
            .init(name: "Recursive", value: "true"),
            .init(name: "IncludeItemTypes", value: kind),
            .init(name: "Fields", value: "ProviderIds"),
            .init(name: "EnableImages", value: "false"),
            .init(name: "EnableUserData", value: "false"),
            .init(name: "Limit", value: String(limit)),
        ] + extra)
        let data = try await answer(for: req)
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let items = root["Items"] as? [[String: Any]] else { return nil }
        return items.first { item in
            (item["Type"] as? String).map { $0 == kind } ?? true
                && (item["ProviderIds"] as? [String: Any]).flatMap { ids in
                    (ids["Tmdb"] ?? ids["tmdb"]).flatMap { "\($0)" }
                } == String(tmdb)
        }?["Id"] as? String
    }

    /// The public TMDB address of a title's poster, `nil` when the server knows none: the first one in the server's list
    /// of pictures (it puts the user's language first). An episode asks with the id of its series.
    public func publicCover(of itemID: String) async throws -> String? {
        _ = try requireSessionForReporting()
        let data = try await answer(for: try rawRequest("Items/\(itemID)/RemoteImages", method: "GET", query: [
            .init(name: "type", value: "Primary"),
            .init(name: "providerName", value: "TheMovieDb"),
        ]))
        let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        return (root?["Images"] as? [[String: Any]])?.lazy
            .compactMap { $0["Url"] as? String }.compactMap(DiscordDisplay.publicCover).first
    }

    /// Asks the server to scan its libraries again (`POST /Library/Refresh`, needs an administrator).
    public func scanLibraries() async throws {
        _ = try requireSessionForReporting()
        _ = try await answer(for: try rawRequest("Library/Refresh", method: "POST"))
    }

    /// The checked body of an answer; a refusal or a failure throws.
    private func answer(for req: URLRequest) async throws -> Data {
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await rawSession.signedData(for: req)
        } catch let error as JellyfinError {
            throw error
        } catch {
            throw JellyfinError(petition: error)
        }
        guard let http = response as? HTTPURLResponse else {
            throw JellyfinError.transport(translated("Der Server hat nicht geantwortet."))
        }
        guard (200..<300).contains(http.statusCode) else {
            throw JellyfinError.http(status: http.statusCode, body: String(data: data.prefix(300), encoding: .utf8))
        }
        return data
    }
}
