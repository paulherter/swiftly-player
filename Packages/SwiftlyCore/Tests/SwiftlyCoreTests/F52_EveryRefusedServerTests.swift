import Foundation
import Testing

@testable import SwiftlyCore

/// F-52: every refused server is a row of its own with its own address, on iPhone, iPad, Mac and Apple TV (`UnreadableAccounts`).
@Suite("Every refused server has its own row (F-52)")
struct F52_EveryRefusedServerTests {
    @Test func twoServersOfOneKindAreTwoRowsAndSigningInEndsOnlyOne() throws {
        let core = Core(
            platform: FakePlatform(), secrets: FakeSecrets(), store: MemoryKeyValue(), http: testHttp())
        let accounts = try core.accountsModel(deviceId: "test-device", locale: "de")
        let home = "https://home.example", parents = "https://parents.example"
        accounts.noteRefused(kind: .jellyfin, serverUrl: home, userName: "gatea")
        #expect(accounts.signInRows(elsewhere: []).map(\.under) == ["Neu anmelden nötig · gatea · \(home)"], "alone it says who and where too (F-263)")
        accounts.noteRefused(kind: .jellyfin, serverUrl: parents, userName: "mia")
        accounts.reload()
        let rows = accounts.signInRows(elsewhere: [])
        #expect(rows.map(\.serverUrl) == [home, parents])
        #expect(rows.map(\.userName) == ["gatea", "mia"])
        #expect(rows.map(\.under) == ["Neu anmelden nötig · gatea · \(home)", "Neu anmelden nötig · mia · \(parents)"])
        accounts.forgetSignIn(kind: .jellyfin, serverUrl: home)
        #expect(accounts.signInRows(elsewhere: []).map(\.serverUrl) == [parents])
    }
}
