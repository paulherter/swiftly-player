import Foundation
import Testing
@testable import JellyfinKit

@Suite("Fehlerart eines Client-Aufrufs")
struct FailureTopicTests {
    @Test func refusedTokenIsAuth() {
        #expect(FailureTopic(JellyfinError.notAuthenticated) == .auth)
        #expect(FailureTopic(JellyfinError.http(status: 401, body: nil)) == .auth)
    }

    /// A 403 answers a good sign-in (a child outside its hours): never "Neu anmelden".
    @Test func a403KeepsItsBodyAndIsNoRefusedToken() {
        #expect(FailureTopic(JellyfinError.http(status: 403, body: "Nein.")) == .forbidden(body: "Nein."))
        #expect(FailureTopic(JellyfinError.http(status: 403, body: nil)) == .forbidden(body: nil))
    }

    @Test func theRestKeepsItsGroup() {
        #expect(FailureTopic(JellyfinError.http(status: 500, body: nil)) == .server)
        #expect(FailureTopic(JellyfinError.network(code: -1001)) == .network)
        #expect(FailureTopic(JellyfinError.decoding("x")) == .decode)
        #expect(FailureTopic(URLError(.notConnectedToInternet)) == .network)
        #expect(FailureTopic(PlexError.serverUnreachable) == .network)
    }
}
