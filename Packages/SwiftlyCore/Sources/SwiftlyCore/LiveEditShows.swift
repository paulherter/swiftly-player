/// What "Sender bearbeiten" shows on Apple TV, where it opens from the settings without the Live TV page before it.
public enum LiveEditShows: Equatable, Sendable {
    /// No channel yet, and an answer is on its way.
    case loading
    case channels
    /// The server has no channel: the core's words and its way out.
    case empty(LivePageNotice)
    case failed(Trouble)
}

/// `page` is the core's page state of the channel list. A list that is there stays, also when a later refresh failed.
public func liveEditShows(_ page: LivePageState, hasChannels: Bool) -> LiveEditShows {
    if hasChannels { return .channels }
    switch page {
    case .empty(let notice) where notice.kind == .noChannels: return .empty(notice)
    case .offline(let trouble), .error(let trouble):
        switch trouble.kind {
        case .unreachable: return .failed(.unreachable)
        case .unreadable: return .failed(.unreadable)
        case .server: return .failed(.server)
        }
    case .loading, .rows, .search, .empty, .allHidden, .noSearchHits: return .loading
    }
}
