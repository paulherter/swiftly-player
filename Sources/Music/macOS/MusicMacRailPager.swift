import SwiftUI
import SwiftlyDesign

/// **Page buttons for a sideways rail.** A trackpad scrolls a rail sideways, a plain mouse wheel does not: without
/// these buttons the tiles past the window edge were out of reach. The pager owns the rail's `ScrollPosition`; the
/// header draws ‹ › while the pointer is over the rail or its header (always with VoiceOver on), the rail reports its
/// geometry back. One page is the visible width minus the page margins, so the next tile starts where the last stood.
@Observable @MainActor
final class MusicMacRailPager {
    var position = ScrollPosition(edge: .leading)
    private(set) var canBack = false
    private(set) var canForward = false
    var hoverRail = false
    var hoverHeader = false

    /// Written on every scroll tick, so kept out of observation (see `LibraryView`'s note on `onScrollGeometryChange`).
    @ObservationIgnored private var offset: CGFloat = 0
    @ObservationIgnored private var visible: CGFloat = 0
    @ObservationIgnored private var content: CGFloat = 0

    var scrolls: Bool { canBack || canForward }

    fileprivate func update(_ geometry: Geometry) {
        offset = geometry.offset
        visible = geometry.visible
        content = geometry.content
        let back = geometry.offset > 1
        let forward = geometry.offset + geometry.visible < geometry.content - 1
        if back != canBack { canBack = back }
        if forward != canForward { canForward = forward }
    }

    func page(_ direction: CGFloat) {
        let step = max(visible / 2, visible - 2 * MusicMacMetric.margin)
        let target = min(max(0, offset + direction * step), max(0, content - visible))
        withAnimation(Theme.motionReduced ? nil : Theme.tokenPage) { position.scrollTo(x: target) }
    }

    fileprivate struct Geometry: Equatable {
        let offset: CGFloat
        let visible: CGFloat
        let content: CGFloat
    }
}

/// Holds one pager for a rail built inside a function (Artist, Search, Library build their rails that way).
struct MusicMacPaged<Content: View>: View {
    @State private var pager = MusicMacRailPager()
    @ViewBuilder let content: (MusicMacRailPager) -> Content

    var body: some View { content(pager) }
}

extension View {
    /// Ties a horizontal `ScrollView` to its pager: position, geometry and hover.
    func musicMacPaging(_ pager: MusicMacRailPager?) -> some View {
        modifier(MusicMacPaging(pager: pager))
    }
}

private struct MusicMacPaging: ViewModifier {
    let pager: MusicMacRailPager?

    func body(content: Content) -> some View {
        if let pager {
            content
                .scrollPosition(Binding(get: { pager.position }, set: { pager.position = $0 }))
                .onScrollGeometryChange(for: MusicMacRailPager.Geometry.self) {
                    .init(offset: $0.contentOffset.x + $0.contentInsets.leading,
                          visible: $0.containerSize.width,
                          content: $0.contentSize.width + $0.contentInsets.leading + $0.contentInsets.trailing)
                } action: { _, new in pager.update(new) }
                .onHover { pager.hoverRail = $0 }
        } else {
            content
        }
    }
}

/// The ‹ › pair at the trailing end of a rail header.
struct MusicMacPageButtons: View {
    let pager: MusicMacRailPager
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    var body: some View {
        let shown = pager.scrolls && (pager.hoverRail || pager.hoverHeader || voiceOver)
        HStack(spacing: SwiftlyTokens.Spacing.xs) {
            button("chevron.left", label: "Zurückblättern", enabled: pager.canBack) { pager.page(-1) }
            button("chevron.right", label: "Weiterblättern", enabled: pager.canForward) { pager.page(1) }
        }
        .opacity(shown ? 1 : 0)
        .allowsHitTesting(shown)
        .accessibilityHidden(!pager.scrolls)
        .animation(Theme.motionReduced ? nil : Theme.tokenQuick, value: shown)
    }

    private func button(_ icon: String, label: LocalizedStringKey, enabled: Bool, action: @escaping () -> Void) -> some View {
        let side = CGFloat(SwiftlyDesignTokens.Desktop.sizeControlHeight)
        return Button(action: action) {
            Image(icon: icon, size: 13)   // token-lint: allow page chevron, as the back chevrons
                .foregroundStyle(enabled ? Theme.font : Theme.fontVeryQuiet)
                .frame(width: side, height: side)
                .background(Theme.area, in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(Theme.PressButton())
        .disabled(!enabled)
        .help(Text(label))
        .accessibilityLabel(Text(label))
    }
}
