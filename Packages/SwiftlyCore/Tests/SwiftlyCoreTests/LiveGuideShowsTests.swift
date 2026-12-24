import Testing
@testable import SwiftlyCore

@Suite struct LiveGuideShowsTests {
    @Test func channelsAreDrawnBeforeTheirProgrammes() {
        #expect(liveGuideShows(.loading, hasRows: true) == .grid)
        #expect(liveGuideShows(.loading, hasRows: false) == .loading)
    }

    @Test func aFailedFirstLoadIsNeverAnEmptyGrid() {
        #expect(liveGuideShows(.neverUpdated(failure: .server), hasRows: false) == .failed(.server))
        #expect(liveGuideShows(.offline(hasCache: false, fetched: 0), hasRows: false) == .failed(nil))
        #expect(liveGuideShows(.cached(refreshing: true, fetched: 0), hasRows: false) == .loading)
    }

    @Test func whatIsKnownStaysOnScreen() {
        #expect(liveGuideShows(.stale(fetched: 5, failure: .server), hasRows: true) == .grid)
        #expect(liveGuideShows(.offline(hasCache: true, fetched: 5), hasRows: true) == .grid)
        #expect(liveGuideShows(.cached(refreshing: true, fetched: 5), hasRows: true) == .grid)
    }
}
