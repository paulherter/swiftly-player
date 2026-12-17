import SwiftUI

// MARK: - Apple's own presentations, in one place

// Where the design chose the system's own sheet, cover or menu (09.–11.12.: the play button's versions as Apple's menu, Profil
// and Merkliste as a sheet from below, a title's cover), the app asks for it here and nowhere else, so every system
// presentation has one host and looks exactly as Apple draws it.

public extension View {
    /// Apple's sheet for an item (Profil and Merkliste on the phone).
    func swiftlySystemSheet<Item: Identifiable, Content: View>(item: Binding<Item?>, onDismiss: (() -> Void)? = nil,
                                                               @ViewBuilder content: @escaping (Item) -> Content) -> some View {
        sheet(item: item, onDismiss: onDismiss, content: content)
    }

    #if os(iOS) || os(tvOS) || os(visionOS)
    /// Apple's full-screen cover for an item (a title's cover; Profil and Merkliste on iPad).
    func swiftlySystemCover<Item: Identifiable, Content: View>(item: Binding<Item?>, onDismiss: (() -> Void)? = nil,
                                                               @ViewBuilder content: @escaping (Item) -> Content) -> some View {
        fullScreenCover(item: item, onDismiss: onDismiss, content: content)
    }
    #endif
}

/// Apple's menu with a primary action: a tap runs `primaryAction`, a long press lists `content` (the play button's versions).
public struct SwiftlySystemMenu<Content: View, Label: View>: View {
    private let content: Content
    private let label: Label
    private let primaryAction: () -> Void

    public init(@ViewBuilder content: () -> Content, @ViewBuilder label: () -> Label, primaryAction: @escaping () -> Void) {
        self.content = content()
        self.label = label()
        self.primaryAction = primaryAction
    }

    public var body: some View {
        Menu { content } label: { label } primaryAction: { primaryAction() }
    }
}
