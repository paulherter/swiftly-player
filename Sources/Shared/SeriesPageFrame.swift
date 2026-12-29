import SwiftlyDesign
import SwiftUI

/// **The one frame of a title page**: the series the server has, and every Seerr page (series and film).
///
/// The library series page and the Seerr series page are one page. Both pages hand their
/// parts to this frame, so the header (picture, title, share button), the head block (proof row, the big button,
/// description), the tab row and the spacing exist once. The mode says only what differs in the frame itself:
/// the library page steps back under the player; a Seerr page has no player.
struct SeriesPageFrame<Proof: View, Action: View, Description: View, Tabs: View, Content: View, Foot: View, Over: View>: View {
    enum Mode { case library, seerr }

    let mode: Mode
    /// The colour mesh's shape under the hero: `.series` here, `.movie` for a Seerr film (as the library film page).
    var backdrop: SwiftlyBackdropMode = .series
    let title: String
    let logo: URL?
    let secondaryLine: String?
    let headerImage: URL?
    var blur: String? = nil
    var stand: [URL] = []
    let distance: ScrollDistance
    let back: () -> Void
    let share: ShareTitleLink
    var onWidth: (CGFloat) -> Void = { _ in }
    /// A sheet beside the page is up: the page hides for accessibility.
    var hidden = false
    @ViewBuilder let proof: () -> Proof
    /// The big button (and, in the library, the action row under it).
    @ViewBuilder let action: () -> Action
    @ViewBuilder let description: () -> Description
    @ViewBuilder let tabs: () -> Tabs
    @ViewBuilder let content: () -> Content
    @ViewBuilder let foot: () -> Foot
    /// Sheets and menus that hang on the page (between the scroll area and the header).
    @ViewBuilder let over: () -> Over

    @Environment(\.wide) private var wide

    /// The head picture. Proof (DEBUG): `SWIFTLY_PROOF_BACKDROP=<url>` shows that picture on every title page, to look at
    /// the run-out with a picture the fixture does not have (a very bright one).
    private var picture: URL? {
        #if DEBUG
        if let proof = ProcessInfo.processInfo.environment["SWIFTLY_PROOF_BACKDROP"], let url = URL(string: proof) { return url }
        #endif
        return headerImage
    }

    /// The trailing safe area (the Duo's status column; a notch side in landscape): the picture and the colour run under it
    /// to the screen's edge, the text and the buttons stay inside it.
    @State private var trailingSafe: CGFloat = 0

    var body: some View {
        ZStack(alignment: .topLeading) {
            // On the Mac the page opens with a cross-fade: ground and content fade in, the header below stands at once.
            Group {
            Theme.reason.ignoresSafeArea()

            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    hero
                    VStack(alignment: .leading, spacing: Theme.blockGap) {
                        proof()
                        // Button and row are one block, so they sit closer.
                        VStack(alignment: .leading, spacing: Theme.actionGap) { action() }
                            .titleActionBlock(wide: wide)
                            .padding(.bottom, SwiftlyTokens.Spacing.sm)
                        description()
                    }
                    .titleColumn(wide: wide)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.trailing, trailingSafe)
                    .padding(.top, SwiftlyTokens.Spacing.xs)
                    // Room above a tab row; a page without tabs (a film) goes straight on to its rails.
                    .padding(.bottom, Tabs.self == EmptyView.self ? 0 : SwiftlyTokens.Spacing.xl)

                    tabs()
                    content()
                    foot()
                }
                .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
                // **Only the content steps back under the player**; the picture and the colour behind it reach the screen's
                // edges and stay.
                .modifier(RecedesForPlayer(on: mode == .library))
                .background(alignment: .top) {
                    TitleHeroTop(url: picture, blur: blur, stand: stand, part: .picture) { EmptyView() }
                }
                .background(alignment: .top) {
                    SwiftlyPageBackdrop(backdrop, since: Theme.heroHeightValue) {
                        MoodReason(url: picture, blurHash: blur, since: Theme.heroHeightValue)
                    }
                    // Stretches with the hero on overscroll, so no bare strip opens above the colour.
                    .swiftlyBackdropStretch(in: "blatt")
                }
                .environment(\.onImageTint, true)
                .environment(\.imageColorSource, picture)
                .padding(.bottom, SwiftlyPartSpacing.Series.headerBottom)
            }
            .scrollIndicators(.hidden)
            #if DEBUG
            .modifier(LiveScrollHook())
            #endif
            .coordinateSpace(.named("blatt"))
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { onWidth($0) }
            .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in
                distance.setDown(new, until: Theme.heroHeightValue + MoodReason.runOut)
            }
            .pointerCalm()
            .ignoresSafeArea(edges: [.top, .trailing])
            .heroEdgeFree()
            .accessibilityHidden(hidden)

            over()
            }
            .swiftlyMacFadesIn()

            DetailHeaderReader(title: title, distance: distance, back: back) { share }
        }
        #if os(iOS)
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.trailing } action: { trailingSafe = $0 }
        #endif
    }

    private var hero: some View {
        TitleHeroTop(url: picture, blur: blur, stand: stand, part: .title) {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                #if os(iOS)
                TitleMark(title: title, logo: logo)
                #else
                Text(title)
                    #if os(tvOS)
                    .font(.app(size: TVSpec.detailTitle, weight: .bold))
                    .lineLimit(2)
                    #else
                    .font(Theme.title)
                    #endif
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                #endif
                // A blank keeps the line's height until the facts arrive, so the name above does not jump up.
                Text(verbatim: (secondaryLine).flatMap { $0.isEmpty ? nil : $0 } ?? " ")
                    // Year, runtime, genre: one piece of info at 12, growing with the system text size.
                    .growing(SwiftlyPending.metaLine)
                    .foregroundStyle(Theme.fontQuiet)
                    .lineLimit(2)
                    .accessibilityHidden((secondaryLine ?? "").isEmpty)
            }
            .titleColumn(wide: wide)
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.trailing, trailingSafe)
            .padding(.bottom, SwiftlyTokens.Spacing.lg)
        }
    }
}

private struct RecedesForPlayer: ViewModifier {
    let on: Bool
    func body(content: Content) -> some View {
        if on { content.swiftlyRecedesForPlayer() } else { content }
    }
}
