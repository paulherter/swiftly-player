import Testing
@testable import SwiftlyDesign

/// A long list opens at its running entry; the arrow keys begin there too.
@MainActor struct MenuStartRowTests {
    private func navigator(start: String?) -> SwiftlyMenuNavigator {
        let navigator = SwiftlyMenuNavigator()
        navigator.register(keys: ["a", "b", "c", "d"], drill: [], back: nil, start: start) { _ in }
        return navigator
    }

    @Test func firstArrowGoesToTheStartRowThenOn() {
        let navigator = navigator(start: "c")
        navigator.press(.down)
        #expect(navigator.cursor == "c" && navigator.keyed == "c")
        navigator.press(.down)
        #expect(navigator.cursor == "d" && navigator.keyed == "d")
    }

    @Test func withoutAStartRowTheFirstArrowGoesToTheTop() {
        let navigator = navigator(start: nil)
        navigator.press(.down)
        #expect(navigator.cursor == "a")
    }

    @Test func aStartRowThatIsNotInTheListIsIgnored() {
        let navigator = navigator(start: "x")
        navigator.press(.down)
        #expect(navigator.cursor == "a")
    }
}
