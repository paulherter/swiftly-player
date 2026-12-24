import Foundation

/// What the button of a failed page does.
public enum TroubleAction: Equatable, Sendable {
    /// Leave for the sign-in again (u7-5): the token was refused.
    case signInAgain
    /// Load the page again.
    case retry
}

/// One button of the failed page, before a platform draws it.
public enum TroubleButton: Equatable, Sendable {
    case signInAgain, retry, switchServer
}

/// Why a page could not be shown: the server cannot be reached or answered with an error (the shipping wording),
/// refused the sign-in, does not allow this account in now, or sent something unreadable. **One enum decides the whole error page** (r12-r8): its words
/// (`copy`, in the app), its icon and its buttons; no shell compares a cause word.
public enum Trouble: Equatable, Sendable {
    case unreachable, server, denied, unreadable
    /// 403: the sign-in is fine, the server says no for now (a child outside its hours, a missing right). With the
    /// core's sentence, already translated, when it knows the reason; never the server's own (English) text. Signing in
    /// again would not help and would take the account away.
    case forbidden(String?)

    public init(_ failure: LoadFailure) {
        switch failure {
        case .offline: self = .unreachable
        case .failed(.server): self = .server
        case .failed(.denied): self = .denied
        case .failed(.forbidden): self = .forbidden(refusalSentence())
        case .failed(.unreadable): self = .unreadable
        }
    }

    /// From a screen's load state: a failure keeps its kind, anything else (offline, or unknown) is "unreachable".
    public init(_ state: LoadState) {
        if case .failed(let kind) = state {
            switch kind {
            case .server: self = .server
            case .denied: self = .denied
            case .forbidden: self = .forbidden(refusalSentence())
            case .unreadable: self = .unreadable
            }
        } else {
            self = .unreachable
        }
    }

    /// From the error a core page call threw: the core puts the cause word in front of its message
    /// (`legacy_failure_message`: `abgelehnt: ...`), read here and nowhere else.
    public init(_ error: any Error) {
        if case CoreError.Failed(let message) = error {
            if message.hasPrefix("verwehrt: ") {
                self = .forbidden(refusalSentence())
            } else {
                self = Self.words.first { message.hasPrefix($0.0 + ": ") }?.1 ?? .unreachable
            }
        } else {
            self = .unreachable
        }
    }

    private static let words: [(String, Trouble)] = [
        ("offline", .unreachable), ("server", .server), ("abgelehnt", .denied), ("unlesbar", .unreadable),
    ]

    /// The icon name of the page (resolved to Lucide by `Image(icon:)`): a lock when the server answered and said no.
    public var symbol: String { locked ? "lock" : "wifi.exclamationmark" }

    /// The server is there and keeps this closed: a refused sign-in or a 403.
    public var locked: Bool {
        switch self {
        case .denied, .forbidden: true
        case .unreachable, .server, .unreadable: false
        }
    }

    /// The server is away or stumbling and may be back on its own: only then a page asks again by itself (F-341). A refusal
    /// or an unreadable answer stays what it is until someone does something.
    public var mayPass: Bool { self == .unreachable || self == .server }

    /// The main button: "Neu anmelden" when the token was refused, else loading again.
    public var primary: TroubleAction { self == .denied ? .signInAgain : .retry }

    /// The quiet button below it: loading again, only next to "Neu anmelden".
    public var quiet: TroubleAction? { self == .denied ? .retry : nil }

    /// **Which buttons the failed page shows, for every platform** (r12-r8): `primary` is the main one, `quiet` the one below it.
    /// While a retry runs (`loads`) there is none. "Neu anmelden" needs no caller (the app model does it); a retry needs a caller
    /// that can load again (`canRetry`); "Server wechseln" only fills the quiet slot when "Neu anmelden" does not.
    public func buttons(loads: Bool, canRetry: Bool, canSwitch: Bool) -> (primary: TroubleButton?, quiet: TroubleButton?) {
        if loads { return (nil, nil) }
        func button(_ action: TroubleAction) -> TroubleButton? {
            switch action {
            case .signInAgain: .signInAgain
            case .retry: canRetry ? .retry : nil
            }
        }
        return (button(primary), quiet.flatMap(button) ?? (canSwitch ? .switchServer : nil))
    }
}
