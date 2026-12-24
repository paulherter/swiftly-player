import XCTest
@testable import JellyfinKit

/// F-355: which failed pictures are asked for again when the server is back.
final class PictureMissTests: XCTestCase {
    func testOnlyAReturnAfterTheAttemptAsksAgain() {
        let miss = PictureMiss(in: 3)
        XCTAssertFalse(miss.isDue(3), "no return yet, no request")
        XCTAssertTrue(miss.isDue(4))
        XCTAssertFalse(PictureMiss(in: 4).isDue(4), "one attempt per return")
    }

    func testAPictureThatIsThereNeverAsks() {
        var read = false
        XCTAssertFalse(PictureMiss().isDue({ read = true; return 9 }()))
        XCTAssertFalse(read, "it does not follow the counter either")
    }

    func testAMissingPictureStaysMissing() {
        for status in [500, 502, 503, 504, 408, 429] { XCTAssertTrue(PictureMiss.mayPass(status: status), "\(status)") }
        for status in [200, 400, 401, 403, 404, 410] { XCTAssertFalse(PictureMiss.mayPass(status: status), "\(status)") }
    }
}
