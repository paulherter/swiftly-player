import Foundation
import Testing
@testable import JellyfinKit

/// "Neu anmelden" on an error page leaves the app on the first page; its "needs sign-in" row opens the kind's form with the kept
/// address (u7-5), the same flow as on Android.
@Suite("First start: the row of a refused account opens its form with the address")
struct FirstStartStateTests {
    @Test func startsOnThePicker() {
        let state = FirstStartState()
        #expect(state.chosen == nil)
        #expect(state.address == nil)
    }

    @Test func aRowOpensItsKindWithTheKeptAddress() {
        var state = FirstStartState()
        state.reopen(.emby, address: URL(string: "https://emby.example:8920"))
        #expect(state.chosen == .emby)
        #expect(state.address == "https://emby.example:8920")
        state.back()
        state.reopen(.jellyfin, address: URL(string: "http://jf.example:8096"))
        #expect(state.chosen == .jellyfin)
        #expect(state.address == "http://jf.example:8096")
    }

    @Test func aRowWithoutAKeptAddressOpensTheFormEmpty() {
        var state = FirstStartState()
        state.reopen(.plex, address: nil)
        #expect(state.chosen == .plex)
        #expect(state.address == nil)
    }

    @Test func aCardStartsClean() {
        var state = FirstStartState()
        state.reopen(.emby, address: URL(string: "https://emby.example"))
        state.back()
        state.pick(.emby)
        #expect(state.chosen == .emby)
        #expect(state.address == nil, "an old address must not leak into a fresh pick")
    }

    @Test func embyFindingJellyfinHandsOverItsAddress() {
        var state = FirstStartState()
        state.pick(.emby)
        state.useJellyfin(at: "http://jf.example:8096")
        #expect(state.chosen == .jellyfin)
        #expect(state.address == "http://jf.example:8096")
    }

    @Test func theArrowGoesBackToThePickerAndForgets() {
        var state = FirstStartState()
        state.reopen(.jellyfin, address: URL(string: "http://jf.example"))
        state.back()
        #expect(state == FirstStartState())
    }
}
