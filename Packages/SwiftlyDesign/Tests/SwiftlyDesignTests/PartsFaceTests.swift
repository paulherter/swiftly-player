import SwiftUI
import XCTest
@testable import SwiftlyDesign

/// A person's picture comes the way the app says, never by a fetch of its own.
@MainActor
final class PartsFaceTests: XCTestCase {
    private actor Asked {
        private(set) var urls: [URL] = []
        func add(_ url: URL) { urls.append(url) }
    }

    func testAFaceIsFetchedTheWayTheAppSays() async throws {
        let before = SwiftlyFaces.load
        defer { SwiftlyFaces.load = before }
        let asked = Asked()
        // One red point.
        let png = try XCTUnwrap(Data(base64Encoded:
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg=="))
        SwiftlyFaces.load = { url in
            await asked.add(url)
            return url.lastPathComponent == "there" ? png : nil
        }
        let there = try XCTUnwrap(URL(string: "https://faces.test/there"))
        let missing = try XCTUnwrap(URL(string: "https://faces.test/missing"))

        let picture = await SwiftlyFaces.fetch(there)
        XCTAssertNotNil(picture)
        XCTAssertNotNil(SwiftlyFaces.kept(there), "it stands in the first frame of the next page")
        let none = await SwiftlyFaces.fetch(missing)
        XCTAssertNil(none)
        XCTAssertNil(SwiftlyFaces.kept(missing), "a refusal is not kept")
        let urls = await asked.urls
        XCTAssertEqual(urls, [there, missing])
    }
}
