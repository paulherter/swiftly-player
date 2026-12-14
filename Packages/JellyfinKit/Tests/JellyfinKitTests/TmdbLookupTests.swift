import Foundation
import Testing
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif
@testable import JellyfinKit

/// **A library title found by its TMDB id on a server that ignores `AnyProviderIdEquals`.**
///
/// Jellyfin 10.11+ and the Engine answer that filter with the whole library. With more than 200 films the wanted one
/// was then missing from the first page, and Search opened Seerr's request page for a film the server has
/// (slow, a black flash, no accent colour). The fake server here behaves like that.
@Suite("TMDB-Suche in der eigenen Bibliothek", .serialized)
struct TmdbLookupTests {

    /// Ignores the provider filter (200 other films), honours `searchTerm` (only the named film).
    final class IgnoringServer: URLProtocol, @unchecked Sendable {
        nonisolated(unsafe) static var asked: [URLComponents] = []

        override class func canInit(with request: URLRequest) -> Bool { true }
        override class func canonicalRequest(for r: URLRequest) -> URLRequest { r }

        override func startLoading() {
            let parts = URLComponents(url: request.url!, resolvingAgainstBaseURL: false)!
            Self.asked.append(parts)
            let term = parts.queryItems?.first { $0.name == "searchTerm" }?.value
            let items: [String]
            if term == "The Gallerist" {
                items = [#"{"Id":"gallerist","Name":"The Gallerist","Type":"Movie","ProviderIds":{"Tmdb":"1379537"}}"#]
            } else {
                items = (0..<200).map { #"{"Id":"m\#($0)","Name":"Film \#($0)","Type":"Movie","ProviderIds":{"Tmdb":"\#(5000 + $0)"}}"# }
            }
            let body = Data(#"{"Items":[\#(items.joined(separator: ","))],"TotalRecordCount":4000}"#.utf8)
            let response = HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!
            client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: body)
            client?.urlProtocolDidFinishLoading(self)
        }
        override func stopLoading() {}
    }

    private func client() async -> JellyfinClient {
        IgnoringServer.asked = []
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [IgnoringServer.self]
        let c = JellyfinClient(baseURL: URL(string: "https://tv.example.de")!, deviceID: "dev-42", deviceName: "Prüfgerät",
                               urlSession: URLSession(configuration: config))
        await c.setSession(Session(accessToken: "tok", userID: "u1", userName: "Testnutzer",
                                   serverURL: URL(string: "https://tv.example.de")!))
        return c
    }

    @Test("Findet den Film über seinen Namen, wenn der Server den Filter übergeht")
    func findsByTitle() async throws {
        let id = try await (await client()).itemID(tmdb: 1379537, kind: "Movie", title: "The Gallerist")
        #expect(id == "gallerist")
    }

    @Test("Ein anderer Film mit demselben Namen zählt nicht: die TMDB-Nummer entscheidet")
    func checksTheId() async throws {
        let id = try await (await client()).itemID(tmdb: 42, kind: "Movie", title: "The Gallerist")
        #expect(id == nil)
    }

    /// The cause, kept as a check: the old question alone misses the film on such a server.
    @Test("Ursache: nur mit der TMDB-Nummer fehlt der Film auf so einem Server")
    func causeWithoutTitle() async throws {
        let id = try await (await client()).itemID(tmdb: 1379537, kind: "Movie")
        #expect(id == nil)
    }

    @Test("Ohne Namen bleibt die alte Frage nach der TMDB-Nummer")
    func withoutTitle() async throws {
        _ = try await (await client()).itemID(tmdb: 1379537, kind: "Movie")
        let names = IgnoringServer.asked.flatMap { $0.queryItems ?? [] }.map(\.name)
        #expect(names.contains("AnyProviderIdEquals"))
        #expect(!names.contains("searchTerm"))
    }
}
