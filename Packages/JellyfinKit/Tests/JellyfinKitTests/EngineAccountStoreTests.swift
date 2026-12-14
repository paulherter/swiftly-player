import Foundation
import XCTest
@testable import JellyfinKit

/// after signing in to a Swiftly Engine the other account was gone from the switcher. The core writes
/// an Engine account into the Jellyfin bundle (`konten`) with `"kind":"swiftly"`; this side must still read that
/// bundle (all accounts) and write the kind back unchanged.
final class EngineAccountStoreTests: XCTestCase {
    private let konten = Data(#"""
    {"konten":[
      {"accessToken":"t-1","userID":"u1","userName":"Anna","serverURL":"http://nas:8096"},
      {"accessToken":"t-2","userID":"u2","userName":"Anna","serverURL":"http://nas:8097","kind":"swiftly"}
    ],"aktiveKennung":"http://nas:8097|u2"}
    """#.utf8)

    func testBundleWithEngineAccountKeepsBothAccounts() throws {
        let all = ServerBundles.load { $0 == ServerKind.jellyfin.bundleStorageKey ? konten : nil }
        let bundle = try XCTUnwrap(all.bundle(for: .jellyfin), "Jellyfin bundle with an Engine account was unreadable")
        XCTAssertEqual(bundle.accounts.map(\.userID), ["u1", "u2"])
    }

    func testEngineKindIsWrittenBackUnchanged() throws {
        let all = ServerBundles.load { $0 == ServerKind.jellyfin.bundleStorageKey ? konten : nil }
        var written: [String: Data] = [:]
        try all.save { key, data in if let data { written[key] = data } }
        let text = String(decoding: try XCTUnwrap(written[ServerKind.jellyfin.bundleStorageKey]), as: UTF8.self)
        XCTAssertTrue(text.contains(#""kind":"swiftly""#), text)
    }
}
