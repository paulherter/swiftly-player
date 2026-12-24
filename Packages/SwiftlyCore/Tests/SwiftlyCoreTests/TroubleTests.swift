import Testing
@testable import SwiftlyCore

/// r12-r8 (Apple): the state decides icon and buttons of a failed page; a refused sign-in offers "Neu anmelden".
@Suite("Trouble: Fehlerseite")
struct TroubleTests {
    @Test func refusedSignInShowsLockAndSignInAgain() {
        #expect(Trouble.denied.symbol == "lock")
        #expect(Trouble.denied.primary == .signInAgain)
        #expect(Trouble.denied.quiet == .retry)
    }

    @Test func everyOtherStateKeepsTheWifiIconAndOneRetryButton() {
        for t in [Trouble.unreachable, .server, .unreadable] {
            #expect(t.symbol == "wifi.exclamationmark")
            #expect(t.primary == .retry)
            #expect(t.quiet == nil)
        }
    }

    @Test func a403KeepsTheLockAndOnlyLoadsAgain() {
        for t in [Trouble.forbidden(nil), .forbidden("Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.")] {
            #expect(t.symbol == "lock")
            let b = t.buttons(loads: false, canRetry: true, canSwitch: true)
            #expect(b.primary == .retry)
            #expect(b.quiet == .switchServer)
        }
        #expect(Trouble(CoreError.Failed(message: "verwehrt: Http { status: 403 }")).primary == .retry)
        #expect(Trouble(LoadState.failed(kind: .forbidden)).primary == .retry)
    }

    /// F-341: the page asks again by itself only for a server that may come back, at the core's pace.
    @Test func onlyASilentServerIsAskedAgain() {
        #expect([Trouble.unreachable, .server].allSatisfy { $0.mayPass })
        #expect(![Trouble.denied, .forbidden(nil), .unreadable].contains { $0.mayPass })
        #expect((0..<6).map { serverRetryAfter(tries: $0) } == [3, 6, 12, 24, 30, 30])
    }

    @Test func coreFailuresMapToTheirState() {
        #expect(Trouble(LoadFailure.offline) == .unreachable)
        #expect(Trouble(LoadFailure.failed(.denied)) == .denied)
        #expect(Trouble(LoadFailure.failed(.server)) == .server)
        #expect(Trouble(LoadFailure.failed(.unreadable)) == .unreadable)
        #expect(Trouble(LoadState.failed(kind: .denied)) == .denied)
    }

    @Test func aThrownCorePageErrorCarriesItsCause() {
        #expect(Trouble(CoreError.Failed(message: "abgelehnt: NotAuthenticated")) == .denied)
        #expect(Trouble(CoreError.Failed(message: "unlesbar: Decode")) == .unreadable)
        #expect(Trouble(CoreError.Failed(message: "server: Http { status: 500 }")) == .server)
        #expect(Trouble(CoreError.Failed(message: "offline: Network")) == .unreachable)
        #expect(Trouble(CoreError.Failed(message: "Http { status: 401 }")) == .unreachable)
        #expect(Trouble(CoreError.Closed) == .unreachable)
    }

    @Test func buttonsFollowTheStateOnEveryPlatform() {
        let denied = Trouble.denied.buttons(loads: false, canRetry: true, canSwitch: true)
        #expect(denied.primary == .signInAgain)
        #expect(denied.quiet == .retry)
        // Without a way to load again the quiet slot falls back to switching the server.
        #expect(Trouble.denied.buttons(loads: false, canRetry: false, canSwitch: true).quiet == .switchServer)
        for t in [Trouble.unreachable, .server, .unreadable] {
            let b = t.buttons(loads: false, canRetry: true, canSwitch: true)
            #expect(b.primary == .retry)
            #expect(b.quiet == .switchServer)
            #expect(t.buttons(loads: false, canRetry: false, canSwitch: false).primary == nil)
        }
        // While a retry runs there is no button.
        let waiting = Trouble.denied.buttons(loads: true, canRetry: true, canSwitch: true)
        #expect(waiting.primary == nil && waiting.quiet == nil)
    }
}
