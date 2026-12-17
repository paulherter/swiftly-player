import SwiftUI

/// **Esc closes exactly the topmost layer, from one place.** A layer (a menu, a sheet or cover, a pushed page, the player) registers
/// while it is on screen; the one key handler of the app (`closeTop`, called by the app delegate for the Escape key) closes the layer
/// that was registered last and nothing else. A plain SwiftUI shortcut per layer did not do this: on the iPad a shortcut without a
/// modifier never arrives, on the Mac one Esc could close a menu and the page under it at once (Pruefer Mac, Esc).
@MainActor
public final class EscapeLayers {
    public static let shared = EscapeLayers()
    private var layers: [(id: UUID, close: () -> Void)] = []

    public func add(_ id: UUID, _ close: @escaping () -> Void) {
        layers.removeAll { $0.id == id }
        layers.append((id, close))
    }

    public func remove(_ id: UUID) { layers.removeAll { $0.id == id } }

    /// Closes the topmost layer; false when none is open.
    @discardableResult
    public func closeTop() -> Bool {
        guard let top = layers.last else { return false }
        top.close()
        return true
    }
}

private struct EscapeLayer: ViewModifier {
    let close: () -> Void
    @State private var id = UUID()
    func body(content: Content) -> some View {
        content
            .onAppear { EscapeLayers.shared.add(id, close) }
            .onDisappear { EscapeLayers.shared.remove(id) }

    }
}

public extension View {
    /// This view is a layer Esc can close (see ``EscapeLayers``): registered while it is on screen.
    func swiftlyEscapeLayer(_ close: @escaping () -> Void) -> some View {
        modifier(EscapeLayer(close: close))
    }
}
