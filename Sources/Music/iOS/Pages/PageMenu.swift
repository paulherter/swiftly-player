import SwiftUI
import SwiftlyDesign

/// The state of a page's "…" menu (the Player's menu box under the button): `isOpen` drives the box, `mounted` keeps it
/// in the tree until its close animation ended. The album page keeps the same three values in its own state.
@MainActor
@Observable
final class PageMenuState {
    var isOpen = false
    var mounted = false
    var anchor: CGRect = .zero
    let navigator = SwiftlyMenuNavigator()

    func open() {
        mounted = true
        isOpen = true
    }

    func close() {
        isOpen = false
        Task {
            try? await Task.sleep(for: .milliseconds(350))
            if !isOpen { mounted = false }
        }
    }
}

extension View {
    /// Draws `spec` as the pop-up sheet from below; `select` gets the chosen row's id. Only the action rows of the spec are drawn.
    func pageMenu(_ state: PageMenuState, spec: SwiftlyMenuLevelSpec?, select: @escaping (String) -> Void) -> some View {
        swiftlyActionList(Text(verbatim: ""), isPresented: Binding(get: { state.isOpen && spec != nil },
                                                                  set: { if !$0 { state.close() } }),
                          showsTitle: false) {
            ForEach(Array((spec?.rows ?? []).enumerated()), id: \.offset) { _, row in
                if case let .action(id, label, _, destructive) = row {
                    Button(label, role: destructive ? .destructive : nil) {
                        state.close()
                        select(id)
                    }
                }
            }
        }
    }
}

/// The "…" button of a nav row that tells its menu where it stands.
struct PageMoreButton: View {
    let menu: PageMenuState

    var body: some View {
        PageMore { menu.open() }
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { menu.anchor = $0 }
    }
}
