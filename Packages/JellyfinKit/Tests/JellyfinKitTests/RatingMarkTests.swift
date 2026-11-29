import Testing
@testable import JellyfinKit

/// The same table as `rating_follows_the_language_of_the_app` in `crates/swiftly-vm/src/downloads_vm.rs`.
@Suite struct RatingMarkTests {
    @Test func theRatingFollowsTheLanguageOfTheApp() {
        #expect(comma(7.54, language: "de") == "7,5")
        #expect(comma(7.54, language: "en") == "7.5")
        #expect(comma(7.54, language: "en-GB") == "7.5")
        #expect(comma(7.44, language: "ru") == "7,4")
        #expect(comma(8.1, language: "de") == "8,1")
    }
}
