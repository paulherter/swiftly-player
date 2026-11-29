import Foundation
import Testing

@testable import SwiftlyCore

/// u7-5: the "sign in again" row opens the sign-in form with the address the core kept for that server kind.
/// The core owns the address (`sign_in_hint`); the shell only turns it into the `URL` the form is preset with.
@Suite("Sign-in again opens with the kept address (u7-5)")
struct U7_5_SignInAddressTests {
    private func model(_ secrets: FakeSecrets) throws -> AccountsModel {
        let core = Core(
            platform: FakePlatform(), secrets: secrets, store: MemoryKeyValue(), http: testHttp())
        return try core.accountsModel(deviceId: "test-device", locale: "de")
    }

    @Test func aRefusedServerKeepsItsAddressForTheForm() throws {
        let accounts = try model(FakeSecrets())
        #expect(accounts.signInURL(for: .emby) == nil, "nothing refused yet")
        accounts.markRevoked(kind: .emby, serverUrl: "https://emby.example:8920", userName: "ben")
        #expect(accounts.signInURL(for: .emby) == URL(string: "https://emby.example:8920"))
        #expect(accounts.signInURL(for: .jellyfin) == nil, "another kind stays empty")
    }

    @Test func aRefusalWithoutAnAddressGivesNoPreset() throws {
        let accounts = try model(FakeSecrets())
        accounts.markRevoked(kind: .plex, serverUrl: "", userName: "")
        #expect(accounts.signInURL(for: .plex) == nil)
    }
}
