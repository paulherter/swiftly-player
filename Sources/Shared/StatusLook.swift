import SwiftUI
import SwiftlyDesign
import enum SwiftlyCore.Trouble
import enum SwiftlyCore.TroubleButton

/// The app's side of the one status family (`SwiftlyStatusPage` in the design package): the colours that follow the chosen
/// look and the app's typeface, passed in once here. Layout, sizes, modes, the entrance and the breathing live in the package.
extension SwiftlyStatusLook {
    static var app: SwiftlyStatusLook {
        SwiftlyStatusLook(title: Theme.font, text: Theme.fontQuiet, textQuiet: Theme.fontVeryQuiet, symbol: Theme.font,
                          symbolQuiet: Theme.fontQuiet, disc: Theme.area, plate: Theme.raised, card: Theme.groupsArea,
                          accent: Theme.accent, button: .app(area: Theme.area), typeface: .app)
    }
}

extension SwiftlyStatusPage {
    typealias Action = (title: LocalizedStringKey, perform: () -> Void)

    /// A status with the app's words and icons. `symbol` is an icon name; `loads` means a retry is on its way (the symbol
    /// breathes and the main button waits); `primaryGlyph` is the icon name in front of the main button's label.
    init(_ mode: SwiftlyStatusMode = .empty, placement: SwiftlyStatusPlacement = .page, symbol: String? = nil,
         title: LocalizedStringKey? = nil, text: LocalizedStringKey? = nil, loads: Bool = false,
         primary: Action? = nil, quiet: Action? = nil, primaryGlyph: String? = nil, top: CGFloat? = nil) {
        self.init(mode, placement: placement,
                  symbol: symbol.map { Image(icon: $0, size: nil) },
                  title: title.map { Text($0) }, text: text.map { Text($0) }, busy: loads,
                  primary: primary.map { action in
                      SwiftlyStatusAction(Text(action.title), glyph: primaryGlyph.map { Image(icon: $0, size: nil) },
                                          perform: action.perform)
                  },
                  quiet: quiet.map { SwiftlyStatusAction(Text($0.title), perform: $0.perform) },
                  look: .app, top: top)
    }

    /// A status whose words come from the core at run time (never looked up as catalog keys); an empty text leaves no gap.
    init(_ mode: SwiftlyStatusMode = .empty, placement: SwiftlyStatusPlacement = .page, symbol: String? = nil,
         verbatimTitle: String, verbatimText: String?,
         primary: Action? = nil, secondary: Action? = nil, quiet: Action? = nil) {
        self.init(mode, placement: placement,
                  symbol: symbol.map { Image(icon: $0, size: nil) },
                  title: Text(verbatim: verbatimTitle),
                  text: (verbatimText ?? "").isEmpty ? nil : Text(verbatim: verbatimText ?? ""),
                  primary: primary.map { SwiftlyStatusAction(Text($0.title), perform: $0.perform) },
                  secondary: secondary.map { SwiftlyStatusAction(Text($0.title), perform: $0.perform) },
                  quiet: quiet.map { SwiftlyStatusAction(Text($0.title), perform: $0.perform) },
                  look: .app)
    }

    /// A card with a cause: the plate, what it is about (verbatim), the sentence below.
    init(card symbol: String, head: String, text: String?) {
        self.init(.error, placement: .card, symbol: Image(icon: symbol, size: nil), title: Text(verbatim: head),
                  text: text.map { Text(verbatim: $0) }, look: .app)
    }

    /// **"The server did not answer" as a whole page: decided once for iPhone, iPad, Mac and Apple TV.** Icon, words and
    /// buttons come from `Trouble` (SwiftlyCore); a page never builds this by hand. Without `retry` no main button,
    /// without `switchTo` no quiet one; while `loads`, neither is offered.
    @MainActor
    static func serverDived(_ model: AppModel, loads: Bool = false, trouble: Trouble = .unreachable,
                            retry: (() -> Void)?, switchTo: (() -> Void)? = nil) -> SwiftlyStatusPage {
        #if os(iOS)
        // One offline block for every tab (Start, Filme, Serien, Live TV, ...): "Server wechseln" always stands beside
        // "Erneut versuchen"; the question itself lives once at the app's root (`AppModel.switchServerAsked`).
        let switchTo: (() -> Void)? = switchTo ?? { model.switchServerAsked = true }
        #endif
        let copy = trouble.copy(server: model.serverAddress ?? String(localized: "Der Server"), at: model.session?.serverURL)
        func action(_ button: TroubleButton?) -> Action? {
            switch button {
            case .signInAgain: (title: "Neu anmelden", perform: { model.signInAgainFromPage() })
            case .retry: retry.map { (title: LocalizedStringKey("Erneut versuchen"), perform: $0) }
            case .switchServer: switchTo.map { (title: LocalizedStringKey("Server wechseln"), perform: $0) }
            case nil: nil
            }
        }
        let buttons = trouble.buttons(loads: loads, canRetry: retry != nil, canSwitch: switchTo != nil)
        // The pointer's page carries a glyph in front of the main button (a key for a refused sign-in, else the arrow).
        let glyph: String? = SwiftlyStatusSize.platform == .desktop
            ? (trouble.primary == .signInAgain ? "lock" : "arrow.clockwise") : nil
        return SwiftlyStatusPage(trouble == .unreachable ? .offline : .error, symbol: trouble.symbol,
                                 title: copy.title, text: copy.text, loads: loads,
                                 primary: action(buttons.primary), quiet: action(buttons.quiet), primaryGlyph: glyph)
    }
}

/// **A disturbed section *within* a page.** The counterpart to "nothing here": it says "I don't know, the server did not
/// answer". Same words as the whole page (`Trouble.copy`); the page header already stands there, so no disc.
struct DisturbHint: View {
    /// `nil` on sign-in pages, where there is no server yet: then `address` says who.
    var model: AppModel?
    /// Where there is something to repeat, the button is there. Where the section is reloaded with the whole page, it is
    /// missing: a button that loads the page twice is worse than none.
    var retry: (() -> Void)?
    /// 40 below an empty hint, 0 below a row heading that already brings its spacing.
    var spacingTop: CGFloat = 40
    /// Who did not answer. Without a value, the own Jellyfin server; on a Seerr page it is Seerr.
    var address: String?
    /// A retry is on its way: the button waits instead of vanishing, so the block keeps its height.
    var loads = false
    /// Why it failed: words, icon and the sign-in button follow the cause, as on the whole page.
    var trouble: Trouble = .unreachable

    var body: some View {
        let copy = trouble.copy(server: address ?? model?.serverAddress ?? String(localized: "Der Server"),
                                at: address == nil ? model?.session?.serverURL : nil)
        let signIn = trouble.primary == .signInAgain && model != nil
        SwiftlyStatusPage(trouble.locked ? .error : .offline, placement: .inline,
                          symbol: trouble.locked ? trouble.symbol : "externaldrive.badge.xmark",
                          title: copy.title, text: copy.text, loads: loads,
                          primary: signIn ? (title: "Neu anmelden", perform: { model?.signInAgainFromPage() })
                                          : retry.map { (title: LocalizedStringKey("Erneut versuchen"), perform: $0) },
                          top: spacingTop)
    }
}

extension SwiftlySkeleton {
    /// A placeholder in the app's grey (`Theme.area`).
    init(corner: CGFloat = Theme.cornerTile) { self.init(corner: corner, fill: Theme.area) }
}
