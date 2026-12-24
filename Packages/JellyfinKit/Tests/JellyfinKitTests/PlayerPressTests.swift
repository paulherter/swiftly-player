import Testing
@testable import JellyfinKit

/// Apple TV player: a press was lost while the bar was on screen and the focus had stayed on the rest layer.
@Suite struct PlayerPressTests {
    @Test func aPressWithTheBarOnScreenActsWhereverTheFocusIs() {
        #expect(PlayerPress.meaning(onBar: false, controlsShown: true, openedByThisTouch: false) == .act)
        #expect(PlayerPress.meaning(onBar: true, controlsShown: true, openedByThisTouch: false) == .act)
    }

    @Test func theFirstPressWithHiddenControlsOnlyShowsThem() {
        #expect(PlayerPress.meaning(onBar: false, controlsShown: false, openedByThisTouch: false) == .show)
    }

    /// The finger slides a little before it presses and that alone fetches the controls.
    @Test func aPressOfTheTouchThatFetchedTheControlsOnlyShowsThem() {
        #expect(PlayerPress.meaning(onBar: false, controlsShown: true, openedByThisTouch: true) == .show)
    }

    /// #107: on the bar an edge click seeks, also when the finger slides before it.
    @Test func aPressOnTheBarActsEvenAfterASlide() {
        #expect(PlayerPress.meaning(onBar: true, controlsShown: true, openedByThisTouch: true) == .act)
    }
}
