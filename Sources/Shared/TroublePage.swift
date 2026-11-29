import SwiftUI
import enum SwiftlyCore.Trouble
import enum SwiftlyCore.TroubleButton

/// **The failed page, decided once for iPhone, iPad, Mac and Apple TV** (r12-r8): icon, words and buttons come from
/// `Trouble` (SwiftlyCore); each platform's `EmptyState` only draws them in its own metrics. A page never builds this by hand.
struct TroublePage {
    typealias Action = (title: LocalizedStringKey, perform: () -> Void)

    let symbol: String
    let title: LocalizedStringKey
    let text: LocalizedStringKey
    let primary: Action?
    let quiet: Action?

    @MainActor
    init(_ trouble: Trouble, model: AppModel, loads: Bool = false, retry: (() -> Void)?, switchTo: (() -> Void)? = nil) {
        let copy = trouble.copy(server: model.serverAddress ?? String(localized: "Der Server"))
        func action(_ button: TroubleButton?) -> Action? {
            switch button {
            case .signInAgain: (title: "Neu anmelden", perform: { model.signInAgainFromPage() })
            case .retry: retry.map { (title: LocalizedStringKey("Erneut versuchen"), perform: $0) }
            case .switchServer: switchTo.map { (title: LocalizedStringKey("Server wechseln"), perform: $0) }
            case nil: nil
            }
        }
        let buttons = trouble.buttons(loads: loads, canRetry: retry != nil, canSwitch: switchTo != nil)
        symbol = trouble.symbol
        title = copy.title
        text = copy.text
        primary = action(buttons.primary)
        quiet = action(buttons.quiet)
    }
}
