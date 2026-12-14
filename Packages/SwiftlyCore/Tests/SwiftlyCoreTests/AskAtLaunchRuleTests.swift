import Foundation
import Testing

@testable import SwiftlyCore

@Suite struct AskAtLaunchRuleTests {
    private func fresh() -> UserDefaults {
        let name = "AskAtLaunchRuleTests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: name)!
        defaults.removePersistentDomain(forName: name)
        return defaults
    }

    @Test func switchedOffDoesNotAsk() {
        let defaults = fresh()
        AskAtLaunchRule.set(false, defaults)
        #expect(!AskAtLaunchRule.asks(accounts: 2, defaults: defaults))
    }

    @Test func switchedOnWithTwoAccountsAsks() {
        let defaults = fresh()
        AskAtLaunchRule.set(true, defaults)
        #expect(AskAtLaunchRule.asks(accounts: 2, defaults: defaults))
        #expect(!AskAtLaunchRule.asks(accounts: 1, defaults: defaults))
    }

    @Test func onePersonOnTwoServersIsOnePerson() {
        #expect(AskAtLaunchRule.people(names: ["Paul", "paul "]) == 1)
        #expect(AskAtLaunchRule.people(names: ["Paul", "Mara"]) == 2)
        #expect(AskAtLaunchRule.people(names: []) == 0)
    }

    @Test func unsetMeansOn() {
        let defaults = fresh()
        #expect(AskAtLaunchRule.asks(accounts: 2, defaults: defaults))
    }

    /// Like Apple TV: every cold start asks, however little was watched and however short the app was closed.
    @Test func asksAtEveryLaunchWithoutWatchingOrWaiting() {
        let defaults = fresh()
        let now = Date()
        AskAtLaunchRule.noteWatched(account: "a", now: now, defaults)
        AskAtLaunchRule.noteClosed(now: now.addingTimeInterval(-5), defaults)
        #expect(AskAtLaunchRule.asks(accounts: 2, now: now, defaults: defaults))
    }

    /// The old sheet's switch may have been turned off under the old rule: the new rule turns it on once, then keeps the choice.
    @Test func oldSwitchIsResetOnceThenKept() {
        let defaults = fresh()
        defaults.set(false, forKey: AskAtLaunchRule.key)
        #expect(AskAtLaunchRule.asks(accounts: 2, defaults: defaults))
        AskAtLaunchRule.set(false, defaults)
        #expect(!AskAtLaunchRule.asks(accounts: 2, defaults: defaults))
    }
}
