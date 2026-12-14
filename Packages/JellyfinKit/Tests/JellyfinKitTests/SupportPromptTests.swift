import Foundation
import Testing
@testable import JellyfinKit

@Suite("Support notice")
struct SupportPromptTests {
    static let day = SupportPrompt.day
    /// 2027-01-10 12:00 UTC.
    static let start = Date(timeIntervalSince1970: 1_799_582_400)

    func decide(days: Double, status: SupportStatus = .none, history: SupportPromptHistory = .init(),
                isPlaying: Bool = false, secondsSinceLaunch: TimeInterval = 120,
                platform: SupportPlatform = .iPhone, firstLaunch: Date? = start) -> SupportPrompt.Decision {
        SupportPrompt.decide(SupportPrompt.Context(
            now: Self.start.addingTimeInterval(days * Self.day), status: status,
            usage: SupportUsage(firstLaunch: firstLaunch, watchedSeconds: 0), history: history,
            isPlaying: isPlaying, secondsSinceLaunch: secondsSinceLaunch, platform: platform))
    }

    @Test("The heart is always there, even for supporters and during playback")
    func heartAlways() {
        #expect(decide(days: 0).showsHeart)
        #expect(decide(days: 100, status: .supporter(source: .store, since: nil), isPlaying: true).showsHeart)
    }

    @Test("The notice: not before 14 days, for every platform, no watch time needed")
    func noticeWaitsFourteenDays() {
        #expect(!decide(days: 13.99).showsCard)
        for platform in SupportPlatform.allCases { #expect(decide(days: 14, platform: platform).showsCard) }
        #expect(!decide(days: 100, firstLaunch: nil).showsCard)
    }

    @Test("The notice: at most once every 60 days")
    func noticeRests() {
        var history = SupportPromptHistory()
        history.recordSheetShown(at: Self.start.addingTimeInterval(14 * Self.day))
        #expect(!decide(days: 73.99, history: history).showsCard)
        #expect(decide(days: 74, history: history).showsCard)
    }

    @Test("Never for supporters, during playback or in the first minute")
    func neverThen() {
        #expect(!decide(days: 100, status: .supporter(source: .key, since: nil)).showsCard)
        #expect(!decide(days: 100, isPlaying: true).showsCard)
        #expect(!decide(days: 100, secondsSinceLaunch: 59.9).showsCard)
        #expect(decide(days: 100, secondsSinceLaunch: 60).showsCard)
    }

    @Test("Older answers are still respected")
    func oldAnswers() {
        #expect(!decide(days: 1_000, history: SupportPromptHistory(cardDismissed: true)).showsCard)
        let snoozed = SupportPromptHistory(cardSnoozedUntil: Self.start.addingTimeInterval(100 * Self.day))
        #expect(!decide(days: 99, history: snoozed).showsCard)
        #expect(decide(days: 100, history: snoozed).showsCard)
    }
}
