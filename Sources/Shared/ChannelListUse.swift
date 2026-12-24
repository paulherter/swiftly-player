import SwiftUI

/// Who passes "a place shows the channels" on to the core: the Live TV store of iPhone, iPad and Mac, the model of Apple TV.
@MainActor protocol ChannelListHost: AnyObject {
    func listInSight(_ place: String, _ on: Bool)
}

extension View {
    /// Tells the core while this view shows channels under the name `place`. The core loads the list again every five minutes
    /// while any place is in sight (F-132). The sections stay built behind the one in front, so appearing alone does not say it.
    func showsChannelList(_ place: String, host: (any ChannelListHost)?) -> some View {
        modifier(ChannelListUse(place: place, host: host))
    }
}

private struct ChannelListUse: ViewModifier {
    let place: String
    let host: (any ChannelListHost)?
    @Environment(\.sectionActive) private var inFront
    @State private var shown = false

    func body(content: Content) -> some View {
        content
            .onAppear { shown = true; host?.listInSight(place, inFront) }
            .onDisappear { shown = false; host?.listInSight(place, false) }
            .onChange(of: inFront) { _, now in if shown { host?.listInSight(place, now) } }
            // The host is made after the first frame.
            .onChange(of: host.map { ObjectIdentifier($0) }) { _, _ in if shown { host?.listInSight(place, inFront) } }
    }
}

#if os(tvOS)
/// Whether this section is the one in front, as `Style.swift` has it for iPhone and iPad (that file is not in this app).
private struct SectionActiveKey: EnvironmentKey { static let defaultValue = true }

extension EnvironmentValues {
    var sectionActive: Bool {
        get { self[SectionActiveKey.self] }
        set { self[SectionActiveKey.self] = newValue }
    }
}
#endif
