// The end of a picture subtitle (DVB, PGS) the engine closed at its own packet.
//
// The engine (7.58) hands a stored subtitle packet to its decoder with the time rounded to whole milliseconds and then ends
// every picture cue at "the next packet after the cue's start". Broadcasts count in 1/90 ms: a packet at 16.021333 s becomes
// a cue from 16.021 s, and the next packet after that is the very same one. The cue lasts 0.3 ms and is never seen, on every
// Apple device. Containers that count in milliseconds (MKV) are not touched by this.
public enum PictureCueEnds {
    /// No authored picture is this short; the rounding is at most half of it.
    static let roundingSeconds = 0.001
    /// The longest a cue without a known end stays, the engine's own answer for a packet without a duration.
    static let openSeconds = 5.0

    /// The ends to show, in the same order: a picture cue that ends at its own packet stays until the next picture starts,
    /// at most ``openSeconds``. Every other cue keeps its end.
    public static func repaired(starts: [Double], ends: [Double], pictures: [Bool]) -> [Double] {
        guard starts.count == ends.count, starts.count == pictures.count else { return ends }
        let pictureStarts = zip(starts, pictures).filter(\.1).map(\.0).sorted()
        return starts.indices.map { i in
            guard pictures[i], ends[i] - starts[i] < roundingSeconds else { return ends[i] }
            // Several pictures of one display set share a start: none of them ends the others.
            let next = pictureStarts.first { $0 > starts[i] + roundingSeconds }
            return min(next ?? .infinity, starts[i] + openSeconds)
        }
    }
}
