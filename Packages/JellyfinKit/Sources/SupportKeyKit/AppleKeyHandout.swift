import Foundation
import JellyfinKit

// **The key hand-out: whoever supports through the App Store gets a key for the direct apps.**
//
// The signed purchase record goes to the payment server once; the server checks Apple's signature
// and answers with a key that unlocks the same thing in the direct builds (Windows, Linux, the
// Android APK from GitHub). Nothing is unlocked on Apple and nothing is stored: the key is asked
// for each time, and the same purchase gives the same key.
//
// **It lives here, not in the Apple apps.** The server address and the words "key" and "Windows,
// Linux and Android" point from a store app to a payment outside the store (App Review,
// guideline 3.1.1). No Apple app links this module; only a direct Apple build, if there ever is
// one, may. `Werkzeuge/store-guard.py` proves it on the built bundles. The row and page that
// showed the key (iPhone, iPad, Mac, Apple TV) are gone with it; they were in commit f764df8c0.

/// Why there is no key. One case per cause, so a page can say what to do.
public enum SupportKeyFailure: Equatable, Sendable {
    /// No connection to the server.
    case offline
    /// This Apple Account has no active plan to send.
    case noPurchase
    /// A test purchase (TestFlight, Xcode): the server does not give keys for those.
    case sandbox
    /// The monthly plan has run out.
    case expired
    /// The purchase was refunded.
    case revoked
    /// Too many tries from one address.
    case tooMany
    /// Anything else the server said no to.
    case server
}

/// The whole state of the hand-out. A key exists only in `.key`.
public enum SupportKeyState: Equatable, Sendable {
    case idle
    case loading
    /// `expires` is `nil` for the lifetime plan.
    case key(String, plan: SupportPlan, expires: Date?)
    case failed(SupportKeyFailure)
}

/// What the server's answer means. Pure, so it is tested without a network.
public enum SupportKeyReply {
    public static func state(status: Int, body: Data) -> SupportKeyState {
        let object = (try? JSONSerialization.jsonObject(with: body)) as? [String: Any]
        if status == 200 {
            guard let key = object?["key"] as? String, key.hasPrefix("SS2-"),
                  let planName = object?["plan"] as? String,
                  let plan = SupportPlan(rawValue: planName), plan != .tip else { return .failed(.server) }
            let expires = (object?["expires"] as? Double).map { Date(timeIntervalSince1970: $0) }
            return .key(key, plan: plan, expires: expires)
        }
        switch object?["error"] as? String {
        case "sandbox": return .failed(.sandbox)
        case "expired": return .failed(.expired)
        case "revoked": return .failed(.revoked)
        case "rate_limited": return .failed(.tooMany)
        default: return .failed(.server)
        }
    }
}

extension SupportCopy {
    public static let handoutTitle = SupportCopy(de: "Schlüssel für Windows, Linux und Android",
                                                 en: "Key for Windows, Linux and Android")
    public static let handoutDetail = SupportCopy(de: "Damit schaltest du Swiftly dort frei.",
                                                  en: "It unlocks Swiftly there.")
    public static let handoutLoading = SupportCopy(de: "Schlüssel wird geholt …", en: "Getting your key …")
    public static let handoutCopy = SupportCopy(de: "Kopieren", en: "Copy")
    public static let handoutPaste = SupportCopy(
        de: "Einfügen: In Swiftly für Windows, Linux oder Android unter Swiftly unterstützen › Ich habe einen Unterstützer-Schlüssel.",
        en: "Paste it in Swiftly for Windows, Linux or Android under Support Swiftly › I have a supporter key.")
    /// Takes the date as `%@`.
    public static let handoutValidUntil = SupportCopy(de: "Gilt bis %@.", en: "Valid until %@.")
    public static let handoutValidForever = SupportCopy(de: "Gilt für immer.", en: "Valid forever.")
    public static let handoutOffline = SupportCopy(de: "Keine Verbindung. Versuch es gleich noch mal.",
                                                   en: "No connection. Try again in a moment.")
    public static let handoutNoPurchase = SupportCopy(de: "Auf diesem Apple Account ist kein Plan aktiv.",
                                                      en: "No plan is active on this Apple Account.")
    public static let handoutSandbox = SupportCopy(de: "Im TestFlight-Test gibt es keinen Schlüssel.",
                                                   en: "There is no key in the TestFlight test.")
    public static let handoutExpired = SupportCopy(
        de: "Dein Monatsabo ist abgelaufen. Mit der Verlängerung gibts wieder einen Schlüssel.",
        en: "Your monthly plan has run out. Renew it and you get a key again.")
    public static let handoutRevoked = SupportCopy(de: "Dieser Kauf wurde erstattet. Dafür gibt es keinen Schlüssel.",
                                                   en: "This purchase was refunded. There is no key for it.")
    public static let handoutTooMany = SupportCopy(
        de: "Zu viele Versuche. Probier es in ein paar Minuten noch mal.",
        en: "Too many tries. Try again in a few minutes.")
    public static let handoutServer = SupportCopy(de: "Das hat nicht geklappt. Versuch es später noch mal.",
                                                  en: "That did not work. Try again later.")

    /// Every text of the hand-out, for the catalog checks.
    public static let appleKeyHandout: [SupportCopy] = [
        handoutTitle, handoutDetail, handoutLoading, handoutCopy, handoutPaste, handoutValidUntil,
        handoutValidForever, handoutOffline, handoutNoPurchase, handoutSandbox, handoutExpired,
        handoutRevoked, handoutTooMany, handoutServer,
    ]

    /// The line for a refused hand-out.
    public static func handoutMessage(for failure: SupportKeyFailure) -> SupportCopy {
        switch failure {
        case .offline: handoutOffline
        case .noPurchase: handoutNoPurchase
        case .sandbox: handoutSandbox
        case .expired: handoutExpired
        case .revoked: handoutRevoked
        case .tooMany: handoutTooMany
        case .server: handoutServer
        }
    }
}
