/// What the guide's area shows on Apple TV.
public enum LiveGuideShows: Equatable, Sendable {
    /// Nothing to draw yet, and an answer is on its way.
    case loading
    case empty
    case noLiveTv
    /// The first load failed and there is no channel to draw: say so and offer a new try. `nil` = no network.
    case failed(LiveFailure?)
    case grid
}

/// The guide's channels are known before their programmes: rows are drawn as soon as they exist, not only once every programme
/// answered. A failed first load has no rows; it used to draw an empty grid with nothing to press.
public func liveGuideShows(_ state: LiveGuideState, hasRows: Bool) -> LiveGuideShows {
    switch state {
    case .empty: return .empty
    case .noLiveTv: return .noLiveTv
    case .idle: return .loading
    case .loading: return hasRows ? .grid : .loading
    case .cached(let refreshing, _): return hasRows || !refreshing ? .grid : .loading
    case .stale(_, let failure), .neverUpdated(let failure): return hasRows ? .grid : .failed(failure)
    case .offline: return hasRows ? .grid : .failed(nil)
    case .live: return .grid
    }
}
