import CoreMedia

/// **Presentation times of the pulled blocks.** The blocks of the whole queue sit on one continuous
/// timeline, so a song that follows another in the same format has no gap and no overlap (gapless is
/// PTS continuity). Pure value logic, no AVFoundation: tested on the Mac with `swift test`.
struct PcmTimeline: Equatable {
    /// Where the next block starts.
    private(set) var next: CMTime = .zero
    /// Sample rate of the blocks placed last (0 before the first).
    private(set) var rate: Int32 = 0

    /// Starts over at zero (a new session, or after the renderer was flushed).
    mutating func reset() {
        next = .zero
        rate = 0
    }

    /// The start time of a block of `frames` frames at `sampleRate`, and moves the end of the timeline past it.
    /// A different rate than the block before keeps the time (converted), so the format change itself adds no gap.
    mutating func place(frames: Int, sampleRate: UInt32) -> CMTime {
        let newRate = Int32(clamping: max(sampleRate, 1))
        if newRate != rate {
            if rate != 0 { next = next.convertScale(newRate, method: .roundHalfAwayFromZero) }
            else { next = CMTime(value: 0, timescale: newRate) }
            rate = newRate
        }
        let start = next
        next = CMTimeAdd(start, CMTime(value: CMTimeValue(frames), timescale: newRate))
        return start
    }

    /// The output ran dry (the timeline end is already in the past): the next block starts a hair after `now`.
    mutating func catchUp(to now: CMTime, lead: Double = 0.02) {
        guard rate != 0, CMTimeCompare(next, now) < 0 else { return }
        next = CMTimeAdd(now, CMTime(seconds: lead, preferredTimescale: rate))
    }

    /// Seconds of audio between `now` and the end of the timeline (never negative).
    func ahead(of now: CMTime) -> Double {
        guard rate != 0 else { return 0 }
        return max(0, CMTimeSubtract(next, now).seconds)
    }
}
