import Foundation
import Testing
@testable import AetherEngine

/// Phase tracking on `CFRFrameGrid` (backported from upstream AetherEngine PR #1139 / #1195).
@Suite struct CFRFrameGridTests {
    private func matroskaPts(_ n: Int64, rate: Double) -> Int64 {
        Int64((Double(n) * 1000.0 / rate).rounded())
    }

    /// Slightly longer than 1001/24000 s (41.70839 ms vs 41.70833 ms): drifts ~1.3 ms in 12.5 min.
    private func slowDriftingPts(_ n: Int64) -> Int64 {
        Int64((Double(n) * 41.70839).rounded())
    }

    /// Slightly shorter than 1001/24000 s (`27021/1127` fps = 41.708301 ms): drifts ~2.2 ms over 46 min.
    private func fastRatePts(_ n: Int64) -> Int64 {
        matroskaPts(n, rate: 27021.0 / 1127.0)
    }

    private func make23976Grid(rateNum: Int32 = 24000, rateDen: Int32 = 1001) throws -> CFRFrameGrid {
        try #require(CFRFrameGrid.make(
            sourceTimeBaseNum: 1, sourceTimeBaseDen: 1000,
            frameRateNum: rateNum, frameRateDen: rateDen,
            startPts: 0
        ))
    }

    @Test("An anchored grid loses a slowly drifting track")
    func anchoredGridLosesADriftingTrack() throws {
        let grid = try make23976Grid()
        let from: Int64 = 18_000   // 12.5 minutes in
        let missed = (from..<from + 1200).filter { grid.snap(slowDriftingPts($0)) == nil }.count
        #expect(missed > 300)
    }

    @Test("A tracking grid follows positive drift: every frame lands on an exact 1001-tick step")
    func trackingGridFollowsPositiveDrift() throws {
        let anchored = try make23976Grid()
        let grid = anchored.trackingCopy()
        let from: Int64 = 18_000
        var previous: Int64?
        for n in from..<from + 86_400 {
            let placed = try #require(grid.snap(slowDriftingPts(n)), "frame \(n) was left off the grid")
            if let previous { #expect(placed - previous == 1001, "frame \(n)") }
            previous = placed
            #expect(placed == n * 1001)
        }
    }

    @Test("A tracking grid follows negative drift (27021/1127 fps across a 46-minute episode)")
    func trackingGridFollowsNegativeDrift() throws {
        let anchored = try make23976Grid(rateNum: 27021, rateDen: 1127)
        // Anchored loses over half the episode once drift passes 1 ms.
        let anchoredMissed = (0..<Int64(66_606)).filter { anchored.snap(fastRatePts($0)) == nil }.count
        #expect(anchoredMissed > 30_000)

        let tracking = anchored.trackingCopy()
        for n in 0..<Int64(66_606) {
            let placed = try #require(tracking.snap(fastRatePts(n)), "frame \(n) was left off the grid")
            #expect(placed == n * 1001, "frame \(n)")
        }
    }

    @Test("A tracking grid still passes a real irregularity through")
    func trackingGridKeepsIrregularFramesOffGrid() throws {
        let grid = try make23976Grid().trackingCopy()
        for n: Int64 in 0..<200 { _ = grid.snap(slowDriftingPts(n)) }
        let irregular = grid.snap(slowDriftingPts(200) + 20)
        #expect(irregular == nil)
        let next = grid.snap(slowDriftingPts(201))
        #expect(next == Int64(201 * 1001))
    }

    @Test("Frames arrive in decode order: a B-frame's earlier time does not disturb the tracking")
    func trackingGridTakesDecodeOrder() throws {
        let grid = try make23976Grid().trackingCopy()
        let from: Int64 = 60_000
        for group in stride(from: from, to: from + 3000, by: 3) {
            for n in [group + 2, group, group + 1] {
                #expect(grid.snap(slowDriftingPts(n)) == n * 1001, "frame \(n)")
            }
        }
    }

    @Test("An untracked grid behaves exactly as before")
    func anchoredGridIsUnchanged() throws {
        let grid = try make23976Grid()
        #expect(grid.snap(41) == 1001)
        #expect(grid.snap(43) == nil)
    }

    @Test("A continuous producer and a restarted one agree on every slot, far past the tracking limit")
    func continuousAndRestartedProducersAgree() throws {
        let anchored = try make23976Grid()
        func fastDrift(_ n: Int64) -> Int64 { Int64((Double(n) * (1001.0 / 24.0 + 0.002)).rounded()) }
        let continuous = anchored.trackingCopy()
        for n: Int64 in 0..<30_000 {
            let placed = continuous.snap(fastDrift(n))
            if n % 500 == 0 {
                let restarted = anchored.trackingCopy().snap(fastDrift(n))
                if let placed, let restarted { #expect(placed == restarted, "frame \(n)") }
            }
            if n < 7_000 { #expect(placed == n * 1001, "frame \(n)") }
        }
    }

    @Test("The tracking limit is under half a slot, whatever the rate")
    func trackingLimitIsUnderHalfASlot() throws {
        for (num, den) in [(24000, 1001), (24, 1), (30000, 1001), (60000, 1001)] as [(Int32, Int32)] {
            let grid = try #require(CFRFrameGrid.make(
                sourceTimeBaseNum: 1, sourceTimeBaseDen: 1000,
                frameRateNum: num, frameRateDen: den,
                startPts: 0
            ))
            #expect(grid.maximumPhase * 2 < grid.slotSpan)
            #expect(grid.maximumPhase > 0)
        }
    }

    @Test("A decode time does not move the phase")
    func decodeTimesDoNotMoveThePhase() throws {
        let grid = try make23976Grid().trackingCopy()
        for n: Int64 in 0..<2_000 {
            let pts = matroskaPts(n + 2, rate: 24000.0 / 1001.0)
            let dts = matroskaPts(n, rate: 24000.0 / 1001.0) - 1
            let placed = try #require(grid.place(pts: pts, dts: dts, duration: 42, shift: 0), "frame \(n)")
            #expect(placed.pts == (n + 2) * 1001, "frame \(n)")
        }
        #expect(abs(grid.phase?.offset ?? .max) <= grid.scale / 2)
    }
}
