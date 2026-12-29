#if targetEnvironment(macCatalyst)
import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **The small menu under the profile picture** (Mac): who is signed in here, add an account, the settings, sign out. The picture
/// in any page's top row opens it, so the one state lives here; `MainView` lays the menu over the window.
@MainActor @Observable final class MacProfileMenu {
    static let shared = MacProfileMenu()
    private(set) var isOpen = false
    /// The picture that was pressed, in global coordinates.
    private(set) var anchor: CGRect = .zero
    /// The menu is built from its first opening on.
    private(set) var built = false

    func toggle(from picture: CGRect) {
        if isOpen { close(); return }
        anchor = picture
        built = true
        isOpen = true
    }

    func close() { isOpen = false }
}

/// The menu itself, in the app's one menu family (`SwiftlyMenuPresenter`): it grows out of the picture and shrinks back into it.
struct MacProfileLayer: View {
    let model: AppModel
    let addAccount: () -> Void
    let openSettings: () -> Void

    @State private var navigator = SwiftlyMenuNavigator()
    @State private var signOutSheet = false
    @Environment(\.swiftlyGlobalScale) private var scale
    private var menu: MacProfileMenu { .shared }

    var body: some View {
        ZStack {
            if menu.built {
                GeometryReader { geo in
                    let frame = inLayout(menu.anchor, origin: geo.frame(in: .global).origin)
                    SwiftlyMenuPresenter(isOpen: menu.isOpen, anchor: frame, navigator: navigator, close: { menu.close() },
                                         // The picture stays pressable: a second press closes the menu.
                                         passThrough: [frame], contentKey: "profile",
                                         root: { MacProfileContent(model: model, act: act) }, pushed: { _ in EmptyView() })
                        .appMenuLook()
                }
                .background { if menu.isOpen { Color.clear.swiftlyEscapeLayer(card: true) { menu.close() } } }
                .accessibilityHidden(!menu.isOpen)
            }
            SwiftlySheet(opened: $signOutSheet,
                         title: String(localized: "Von \(model.session?.userName ?? "") abmelden?"),
                         actions: [TitleAction(symbol: "rectangle.portrait.and.arrow.right", text: "Abmelden",
                                               cautionary: true) { model.signOut() }],
                         note: "Du kannst dich jederzeit wieder anmelden.")
        }
        #if DEBUG
        // Proof hook: `-SwiftlyProofProfileMenu half` closes the menu 80 ms after it began to open and opens it again 80 ms later.
        .onChange(of: menu.isOpen) { _, open in
            guard open, !Self.proved, UserDefaults.standard.string(forKey: "SwiftlyProofProfileMenu") == "half" else { return }
            Self.proved = true
            let from = menu.anchor
            Task {
                try? await Task.sleep(for: .milliseconds(80)); menu.close()
                try? await Task.sleep(for: .milliseconds(80)); menu.toggle(from: from)
            }
        }
        #endif
    }
    #if DEBUG
    private static var proved = false
    #endif

    /// The presenter places its box in layout points under a frame it subtracts its own global origin from; the Mac's global
    /// frames are drawn ones (`MacScale`).
    private func inLayout(_ frame: CGRect, origin: CGPoint) -> CGRect {
        CGRect(x: origin.x + (frame.minX - origin.x) / scale, y: origin.y + (frame.minY - origin.y) / scale,
               width: frame.width / scale, height: frame.height / scale)
    }

    private func act(_ action: SwiftlyMenuAction?) {
        menu.close()
        guard case .select(let id)? = action else { return }
        switch id {
        case "add": addAccount()
        case "settings": openSettings()
        case "signOut": signOutSheet = true
        default: break
        }
    }
}

/// The people of this Mac, then the menu's three rows. Many people scroll above the rows, which stay in sight.
private struct MacProfileContent: View {
    let model: AppModel
    /// `nil`: a person was picked, which only closes the menu.
    let act: (SwiftlyMenuAction?) -> Void
    @State private var peopleHeight: CGFloat = 0
    @Environment(\.swiftlyMenuMaxHeight) private var maxHeight
    @Environment(\.swiftlyMenuRowHeight) private var rowHeight

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                AccountSwitchList(model: model, picked: { act(nil) })
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { peopleHeight = $0 }
            }
            .frame(height: min(peopleHeight, max(rowHeight, maxHeight - rowHeight * 4)))
            .scrollBounceBehavior(.basedOnSize)
            .swiftlySheetListFade()
            SwiftlyMenuLevelView(spec: SwiftlyMenuLevelSpec(id: "profile", rows: [
                .divider,
                .action(id: "add", label: String(localized: "Konto hinzufügen"), symbol: "plus"),
                .action(id: "settings", label: String(localized: "Einstellungen"), symbol: "gearshape"),
                .divider,
                .action(id: "signOut", label: String(localized: "Abmelden"), symbol: "rectangle.portrait.and.arrow.right"),
            ])) { act($0) }
        }
    }
}
#endif
