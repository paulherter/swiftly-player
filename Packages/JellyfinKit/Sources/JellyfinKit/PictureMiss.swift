/// **A picture that did not come, and whether to ask for it again** (F-355). A failed picture kept its symbol for as long as its
/// view stood, also after the server was back. It is asked for once more each time the server returns, and only when the reason
/// can pass by itself; a picture the server does not have (404) stays missing.
public struct PictureMiss: Equatable, Sendable {
    /// How often the server had returned when the failed attempt began; `nil` while nothing is missing.
    private var round: Int?

    public init() {}

    /// The attempt begun in `round` failed for a reason that can pass.
    public init(in round: Int) { self.round = round }

    /// Whether the server returned since that attempt began. An attempt that began before the return and failed after it counts
    /// too. `now` is read only while something is missing, so a picture that is there follows no counter.
    public func isDue(_ now: @autoclosure () -> Int) -> Bool {
        guard let round else { return false }
        return now() > round
    }

    /// Whether an answer with this status can be another one later: a server that is starting or busy. The same rule as on
    /// Android (`PictureRetry.passingCode`).
    public static func mayPass(status: Int) -> Bool { status >= 500 || status == 408 || status == 429 }
}
