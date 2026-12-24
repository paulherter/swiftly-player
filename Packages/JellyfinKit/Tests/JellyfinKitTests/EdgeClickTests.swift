import Foundation
import Testing
@testable import JellyfinKit

/// GitHub #107: clicks on the edge of the first-generation Siri Remote.
@Suite struct EdgeClickTests {
    private let start = Date(timeIntervalSinceReferenceDate: 0)

    @Test func aTapLongAfterTheReleaseStillBelongsToTheEdge() {
        var click = EdgeClick()
        click.pressed(-1)
        let answer1 = click.released(at: start)
        #expect(answer1 == -1)
        // 0.5 s used to be the limit; a busy player delivers the tap later.
        let answer2 = click.takeTap(at: start + 0.9)
        #expect(answer2)
    }

    @Test func aTapBeforeTheReleaseLeavesTheEdgeForTheRelease() {
        var click = EdgeClick()
        click.pressed(1)
        let answer3 = click.takeTap(at: start)
        #expect(answer3)
        let answer4 = click.released(at: start)
        #expect(answer4 == 1)
        let answer5 = click.takeTap(at: start + 0.1)
        #expect(!answer5)
    }

    @Test func onlyTheFirstTapBelongsToTheEdge() {
        var click = EdgeClick()
        click.pressed(1)
        _ = click.released(at: start)
        let answer6 = click.takeTap(at: start + 0.1)
        #expect(answer6)
        let answer7 = click.takeTap(at: start + 0.2)
        #expect(!answer7)
    }

    @Test func aMiddlePressEndsTheWait() {
        var click = EdgeClick()
        click.pressed(1)
        _ = click.released(at: start)
        click.pressed(nil)
        let answer8 = click.released(at: start + 0.2)
        #expect(answer8 == nil)
        let answer9 = click.takeTap(at: start + 0.2)
        #expect(!answer9)
    }

    @Test func anEdgeWithoutATapIsForgotten() {
        var click = EdgeClick()
        click.pressed(1)
        _ = click.released(at: start)
        let answer10 = click.takeTap(at: start + 5)
        #expect(!answer10)
    }
}
