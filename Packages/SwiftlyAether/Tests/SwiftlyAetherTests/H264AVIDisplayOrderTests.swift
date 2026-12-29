import Foundation
import Testing
@testable import AetherEngine

/// H.264 in AVI states no presentation time; the order comes from the bitstream (our change to the engine).
@Suite struct H264AVIDisplayOrderTests {
    /// Pictures in coding order by their place on the screen, shown at `pts`, decoded at `dts`.
    private func run(_ display: [Int], delay: Int, slots: [Int64]? = nil, origin: Int = 0) -> [(pts: Int64, dts: Int64)] {
        var order = H264AVIDisplayOrder(pocStep: 2, delay: delay, frameTicks: 1)
        var placed: [H264AVIDisplayOrder.Placement] = []
        for (index, place) in display.enumerated() {
            placed += order.admit(token: index, slot: slots?[index] ?? Int64(index), pictureOrderCount: Int64((place + origin) * 2))
        }
        placed += order.closeSequence()
        #expect(Set(placed.map(\.token)).count == display.count)
        return placed.sorted { $0.token < $1.token }.map { ($0.pts, $0.dts) }
    }

    private func isPlayable(_ out: [(pts: Int64, dts: Int64)]) -> Bool {
        zip(out, out.dropFirst()).allSatisfy { $0.dts < $1.dts } && out.allSatisfy { $0.pts >= $0.dts }
    }

    @Test func picturesAreShownInDisplayOrder() {
        // I P B B B with a pyramid, twice.
        let display = [0, 4, 2, 1, 3, 8, 6, 5, 7]
        let out = run(display, delay: 2)
        #expect(out.map(\.pts) == display.map(Int64.init))
        #expect(isPlayable(out))
    }

    @Test func aSkippedSlotStaysAGap() {
        let out = run([0, 2, 1, 4, 3], delay: 1, slots: [0, 1, 2, 4, 5])
        #expect(out.map(\.pts) == [0, 2, 1, 5, 4])
        #expect(isPlayable(out))
    }

    /// A seek into an open group lands on a keyframe with pictures shown before it.
    @Test func leadingPicturesAfterASeekKeepTheirPlaceBeforeTheKeyframe() {
        let out = run([3, 1, 0, 2, 7, 5, 4, 6], delay: 2, origin: 42)
        #expect(out.map(\.pts) == [3, 1, 0, 2, 7, 5, 4, 6])
    }

    @Test func everySequenceStartsOver() {
        var order = H264AVIDisplayOrder(pocStep: 2, delay: 1, frameTicks: 1)
        var shown: [Int: Int64] = [:]
        for (index, poc) in [Int64(0), 4, 2, 0, 4, 2].enumerated() {
            for placed in order.admit(token: index, slot: Int64(index), pictureOrderCount: poc) { shown[placed.token] = placed.pts }
        }
        #expect(shown == [0: 0, 1: 2, 2: 1, 3: 3, 4: 5, 5: 4])
    }

    @Test func theHeadSaysHowFarTheStreamReorders() throws {
        let pyramid = try #require(H264AVIDisplayOrder.measure(pictureOrderCounts: [0, 8, 4, 2, 6, 16, 12, 10, 14], declaredDelay: 0))
        #expect(pyramid.pocStep == 2 && pyramid.delay == 2)
        let plain = try #require(H264AVIDisplayOrder.measure(pictureOrderCounts: [0, 2, 4, 6], declaredDelay: 0))
        #expect(plain.delay == 0)
        #expect(H264AVIDisplayOrder.measure(pictureOrderCounts: [nil, nil, 0], declaredDelay: 2) == nil)
    }

    @Test func aPackedChunkIsCutBeforeItsSecondPicture() {
        let first: [UInt8] = [0, 0, 0, 1, 0x41, 0x9A, 1, 2], second: [UInt8] = [0, 0, 0, 1, 0x01, 0x9E, 3, 4]
        // A second slice of the same picture (first_mb_in_slice > 0) is not a second picture.
        let slice: [UInt8] = [0, 0, 1, 0x41, 0x40, 5]
        func cut(_ bytes: [UInt8]) -> Int? { bytes.withUnsafeBufferPointer { H264AVIDisplayOrderSession.secondPicture(in: $0) } }
        #expect(cut(first + second) == 8)
        #expect(cut(first + slice) == nil)
        #expect(cut(first + slice + second) == 14)
    }

    @Test func aPlaceholderHoldsNoPicture() {
        func has(_ bytes: [UInt8]) -> Bool { bytes.withUnsafeBufferPointer { H264AVIDisplayOrderSession.carriesSlice($0) } }
        #expect(!has([0x7F]))
        #expect(!has([]))
        #expect(has([0, 0, 0, 1, 0x41, 0x9A, 1]))
    }
}
