import Foundation
import Testing
@testable import JellyfinKit

/// The Downloads page with a short list scrolled 15 pt and stayed there, its title half behind the back button.
@Suite("Ruhelage der grossen Ueberschrift")
struct HeaderRestTests {
    private let travel = 56.0

    @Test func noScrollEndsWithTheTitleHalfBehindTheButton() {
        for target in stride(from: 0.5, to: travel, by: 0.5) {
            let rest = HeaderRest.offset(target: target, travel: travel)
            #expect(rest == 0 || rest == travel, "\(target) rests at \(rest)")
        }
        #expect(HeaderRest.offset(target: 15, travel: travel) == 0)
        #expect(HeaderRest.offset(target: 40, travel: travel) == travel)
    }

    @Test func theRestOfThePageScrollsFreely() {
        for target in [-30.0, 0, 56, 57, 900] {
            #expect(HeaderRest.offset(target: target, travel: travel) == target)
        }
    }
}
