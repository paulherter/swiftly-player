import Foundation
import Testing

@testable import SwiftlyCore

/// F-433: a title page opened while the server is away knows that it waits, and one try after the return fills all of it.
@Suite(.serialized) struct TitlePageServerBackTests {
    @Test @MainActor func theFilmPageFillsAfterTheServerIsBack() async throws {
        let server = try await FixtureServer.start()
        defer { server.stop() }
        let vm = try makeCore().detailVm(account: account(server), locale: "de", tile: tile("m1", "Film", kind: "Movie"))
        let model = DetailModel(vm: vm)
        #expect(!model.waitsForServer, "nothing was asked yet")
        let observing = Task { @MainActor in await model.observe() }
        defer { observing.cancel() }

        server.goAway()
        model.load()
        #expect(await eventuallyOnMain { model.bottom.similarFailed && model.hero.failure != nil })
        #expect(model.waitsForServer)

        server.comeBack()
        model.askAgain()
        #expect(await eventuallyOnMain { !model.waitsForServer })
        #expect(await eventuallyOnMain { model.bottom.similar.map(\.id) == ["m2", "m3"] && model.hero.failure == nil })
        #expect(server.seen.contains { $0.target.contains("SpecialFeatures") }, "extras are asked for as well")
    }

    /// A downloaded title keeps its page while the server is away: only the similar titles say so.
    @Test @MainActor func aDownloadedFilmWaitsToo() async throws {
        let server = try await FixtureServer.start()
        defer { server.stop() }
        let vm = try makeCore().detailVm(account: account(server), locale: "de", tile: tile("m1", "Film", kind: "Movie"))
        let model = DetailModel(vm: vm)
        let observing = Task { @MainActor in await model.observe() }
        defer { observing.cancel() }

        server.goAway()
        model.setDownloaded(true)
        model.load()
        #expect(await eventuallyOnMain { model.bottom.similarFailed })
        #expect(model.hero.failure == nil)
        #expect(model.waitsForServer)

        server.comeBack()
        model.askAgain()
        #expect(await eventuallyOnMain { !model.waitsForServer && model.bottom.similar.count == 2 })
    }

    @Test @MainActor func theSeriesPageFillsAfterTheServerIsBack() async throws {
        let server = try await FixtureServer.start()
        defer { server.stop() }
        let vm = try makeCore().seriesVm(
            account: account(server), locale: "de", tile: tile("s1", "Serie", kind: "Series"),
            spec: SeriesSpec(startSeasonId: nil, startSeasonNumber: nil))
        let model = SeriesModel(vm: vm)
        #expect(!model.waitsForServer)
        let observing = Task { @MainActor in await model.observe() }
        defer { observing.cancel() }

        server.goAway()
        model.load()
        #expect(await eventuallyOnMain { model.more.similarFailed && model.seasons.disturbed })
        #expect(model.waitsForServer)

        server.comeBack()
        model.askAgain()
        #expect(await eventuallyOnMain { !model.waitsForServer && model.episodes.status == .ready })
        #expect(model.seasons.seasons.count == 2)
        #expect(await eventuallyOnMain { model.more.similar.map(\.id) == ["m2", "m3"] })
    }
}
