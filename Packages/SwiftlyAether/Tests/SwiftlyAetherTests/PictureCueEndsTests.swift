import Testing
@testable import SwiftlyAether

@Suite struct PictureCueEndsTests {
    /// Measured with the live fixture (F-123): the cue starts at the rounded 0.021 s and ends at its own packet, 0.021333 s.
    @Test func aCueClosedAtItsOwnPacketStaysUntilTheNextPicture() {
        let ends = PictureCueEnds.repaired(starts: [16.021, 18.021], ends: [16.021333, 18.021333], pictures: [true, true])
        #expect(ends == [18.021, 23.021])
    }

    @Test func aRealEndStays() {
        #expect(PictureCueEnds.repaired(starts: [10, 14], ends: [12.5, 16], pictures: [true, true]) == [12.5, 16])
    }

    @Test func aLongPauseDoesNotKeepThePicture() {
        #expect(PictureCueEnds.repaired(starts: [10.021, 60], ends: [10.021333, 63], pictures: [true, true]) == [15.021, 63])
    }

    @Test func picturesOfOneSetStayTogetherAndTextIsLeftAlone() {
        let ends = PictureCueEnds.repaired(starts: [10, 10, 11, 12], ends: [10.0003, 10.0003, 11, 13],
                                           pictures: [true, true, false, true])
        #expect(ends == [12, 12, 11, 13])
    }
}
