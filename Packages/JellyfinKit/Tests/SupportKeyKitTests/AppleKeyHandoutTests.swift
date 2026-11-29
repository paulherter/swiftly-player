import Foundation
import Testing
import JellyfinKit
@testable import SupportKeyKit

@Suite("Apple key hand-out")
struct AppleKeyHandoutTests {
    private func reply(_ status: Int, _ json: String) -> SupportKeyState {
        SupportKeyReply.state(status: status, body: Data(json.utf8))
    }

    @Test("A good answer gives the key with its plan and expiry")
    func goodAnswer() {
        #expect(reply(200, #"{"key":"SS2-abc","plan":"lifetime"}"#)
            == .key("SS2-abc", plan: .lifetime, expires: nil))
        #expect(reply(200, #"{"key":"SS2-abc","plan":"monthly","expires":1800000000}"#)
            == .key("SS2-abc", plan: .monthly, expires: Date(timeIntervalSince1970: 1_800_000_000)))
    }

    @Test("A 200 that is not a key of a plan is a server failure")
    func badAnswer() {
        #expect(reply(200, #"{"key":"abc","plan":"lifetime"}"#) == .failed(.server))
        #expect(reply(200, #"{"key":"SS2-abc","plan":"tip"}"#) == .failed(.server))
        #expect(reply(200, "not json") == .failed(.server))
    }

    @Test("Every refusal the server names has its own failure")
    func refusals() {
        #expect(reply(403, #"{"error":"sandbox"}"#) == .failed(.sandbox))
        #expect(reply(403, #"{"error":"expired"}"#) == .failed(.expired))
        #expect(reply(403, #"{"error":"revoked"}"#) == .failed(.revoked))
        #expect(reply(429, #"{"error":"rate_limited"}"#) == .failed(.tooMany))
        #expect(reply(500, "") == .failed(.server))
    }

    @Test("Every failure has a text in both languages")
    func texts() {
        for failure in [SupportKeyFailure.offline, .noPurchase, .sandbox, .expired, .revoked, .tooMany, .server] {
            let copy = SupportCopy.handoutMessage(for: failure)
            #expect(!copy.de.isEmpty && !copy.en.isEmpty)
        }
    }
}
