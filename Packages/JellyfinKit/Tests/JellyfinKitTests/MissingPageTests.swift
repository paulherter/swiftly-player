import XCTest
@testable import JellyfinKit

/// F-355: a next page that failed is waited for until the list goes on.
final class MissingPageTests: XCTestCase {
    func testAListThatGoesOnWaitsForNothing() {
        var page = MissingPage()
        XCTAssertFalse(page.isMissing)
        page.asked(failed: false, wentOn: true)
        XCTAssertFalse(page.isMissing, "no request without a missing page")
    }

    func testAFailedPageIsWaitedForUntilItComes() {
        var page = MissingPage()
        page.asked(failed: true, wentOn: false)
        XCTAssertTrue(page.isMissing)
        page.asked(failed: true, wentOn: false)
        XCTAssertTrue(page.isMissing, "a second failure changes nothing")
        page.asked(failed: false, wentOn: false)
        XCTAssertTrue(page.isMissing, "a try that was not made is no answer")
        page.asked(failed: false, wentOn: true)
        XCTAssertFalse(page.isMissing)
    }
}
