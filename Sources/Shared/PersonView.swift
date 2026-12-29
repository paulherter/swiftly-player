import JellyfinKit
import SwiftlyCore
import SwiftlyDesign
import SwiftUI

/// **A person: who this is, and what exists for them.**
///
/// Tapping a cast member used to lead nowhere. Built like the detail page: a
/// banner on top with image and name at the bottom left, below it the role you
/// came through, and the biography. Then two rows: what the server has, and (only
/// with Seerr) what can be requested. Everything personal comes from the own
/// server; if it is missing there, that part is dropped.
///
/// **The banner cycles** through the backdrops of this person's titles, softly and
/// slowly. With only one, it stays.
///
/// **Nothing jumps in afterwards.** Image and name appear immediately, as they
/// come with the tap. Everything else fades in together once both requests are
/// back; until then the rows stand as placeholders in their shape. Before, birthday,
/// rows and requestable items arrived one after another and the page jerked.
struct PersonView: View {
    let model: AppModel
    let route: PersonRoute

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var core: PersonController?
    /// Scroll distance lives outside the page, so scrolling rebuilds only the header, not the whole page.
    @State private var distance = ScrollDistance()
    /// What the person did that the own server does not have, from Seerr (empty without Seerr).
    @State private var seerrCards: [SeerrCard] = []
    /// The banner stays on the first picture.
    private let bannerPoint = 0

    private var page: SwiftlyCore.PersonPage? { core?.page }
    private var loaded: Bool { page?.loaded ?? false }
    private var disrupted: Bool { page?.disrupted ?? false }
    private var title: [SwiftlyCore.Tile] { page?.titles ?? [] }
    private var requestable: [JellyfinKit.SeerrHit] { page?.seerrHits ?? [] }

    private var person: Person { route.person }
    private var bannerNow: URL? { page?.bannerURL }

    #if os(tvOS)
    #endif

    var body: some View {
        ZStack(alignment: .topLeading) {
            Theme.reason.ignoresSafeArea()

            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    // **One layout, not two.** On wide screens this used `HeroHeader`, the detail
                    // page header with the **square-cornered poster** on the left. For a title that
                    // is right, for a person it is not: iPhone and Mac show a round head, like the
                    // cast tiles, and the iPad alone showed a rectangle. Now all three share the
                    // same head; only its size differs.
                    hero
                    // The role comes with the tap; it waits for nothing.
                    roleRow
                        .padding(.horizontal, Theme.margin(wide: wide))
                        .padding(.top, SwiftlyTokens.Spacing.md)
                    biography
                        .frame(maxWidth: wide ? Theme.readWidth : .infinity,
                               alignment: .leading)
                        .padding(.horizontal, Theme.margin(wide: wide))
                    rails
                }
                // **Never wider than the screen.** A child that is wider (on the first attempt
                // a row of placeholder tiles) made the whole column that wide, and the scroll
                // view centered it: the content stood off the left edge and slid into place on
                // loading.
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.bottom, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm))
                // The controller assigns the page with no transaction; shipping faded the result in.
                .animation(Theme.reveal, value: loaded)
            }
            .scrollIndicators(.hidden)
            #if os(tvOS)
            // The page opens on its first title: it is known only after loading, so then the title tile is asked for focus
            // (the same memory that brings focus back to a tile after Menu).
            .onChange(of: loaded) { _, now in
                guard now, let first = title.first?.id else { return }
                TVFocusMemory.shared.last = first
                TVFocusMemory.shared.returned += 1
            }
            #endif
            #if os(tvOS)
            // Menu: the film page below asks the cast tile this page was opened from for focus again (`origin`).
            .onAppear {
                let last = TVFocusMemory.shared.last ?? ""
                if last.hasPrefix("cast:") { TVFocusMemory.shared.origin = last }
                // Back from a title opened here (Menu): focus returns to that tile, not to the first one.
                else if title.contains(where: { $0.id == last }) { TVFocusMemory.shared.returned += 1 }
            }
            #endif
            .coordinateSpace(.named("blatt"))
            .ignoresSafeArea(edges: .top)
            .heroEdgeFree()
            .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, new in
                distance.setDown(new)
            }
            .pointerCalm()

            DetailHeaderReader(title: person.name, distance: distance, back: { back() })
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task(id: person.id) { await load() }
        // After the player or a changed watched mark the tiles read their marks again, as on Apple TV.
        .catchUp(at: model.pagesRefresh) { Task { await load() } }
        .task(id: "\(person.id)|\(model.seerr.connected)") { await loadSeerrCards() }
        // **The images no longer change on their own.**
        //
        // A loop ran here: the next banner every six seconds with a 1.2 second
        // crossfade while the page was open. That was the only place in the app that
        // moved without input, and section 6 of the reference rules out continuous
        // motion ("Nothing moves decoratively"). It also ignored Reduce Motion, the very
        // setting meant for that.
        //
        // It stays on the first image. Whoever wants more sees the filmography below,
        // which is what the page is for.
    }

    // MARK: Header

    /// **Person B: a large photo on top, the name on the picture** (bottom left). The portrait is the picture; the
    /// banner of the person's titles is only the fallback when there is no portrait.
    private var hero: some View {
        let height = wide ? Theme.heroHeightWide : SwiftlyTokens.Size.personPhoto
        return ZStack {
            HeroImage(url: route.seerr?.portrait ?? model.personImage(person, maxHeight: 900) ?? bannerNow,
                      height: height)
                .id(bannerPoint)
                .transition(.opacity)
        }
        .overlay(alignment: .bottom) { HeroRunOut(since: height) }
        .overlay(alignment: .bottomLeading) {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                Text(verbatim: person.name)
                    .font(Theme.title)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .lineLimit(2)
                    .accessibilityAddTraits(.isHeader)
                // **The two lines have their place from the start** and only fade in, so they do not push the
                // name up mid-slide.
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: birthRow ?? " ")
                    Text(verbatim: place ?? " ")
                }
                .font(Theme.small)
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(2)
                .opacity(loaded ? 1 : 0)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.bottom, SwiftlyTokens.Spacing.lg)
        }
    }

    private var birthRow: String? { page?.bornLine }

    private var place: String? { page?.place }

    @ViewBuilder
    private var roleRow: some View {
        if let line = page?.roleLine {
            Text(verbatim: line)
                // 13 Medium is `Theme.tile`; the number stood here.
                .font(Theme.tile)
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(2)
        }
    }

    /// The same element as on the title pages (`CollapsibleText`): "Mehr" only when the text is really cut, decided
    /// in the first layout pass. While the page loads, grey lines hold its place, so nothing below it jumps when the
    /// words arrive (Funde 2, #6 and #7).
    @ViewBuilder
    private var biography: some View {
        if let text = page?.biography {
            CollapsibleText(text: text)
        } else if page == nil {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                ForEach(0..<3, id: \.self) { i in
                    RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous)
                        .fill(Theme.area)
                        .frame(height: 12)
                        .frame(maxWidth: i == 2 ? 160 : .infinity)
                }
            }
            .accessibilityHidden(true)
        }
    }

    // MARK: Rows

    @ViewBuilder
    private var rails: some View {
        // **Nothing stood in front of `loaded`.** Opening a person showed name and
        // image and below an empty area, the same whether loading, for a person without
        // titles, or for a silent server. Three states, one picture.
        if !loaded {
            // **In the shape of the row that is coming: heading and tiles.** Before, only
            // three tiles stood there without a heading; on arrival the heading pushed
            // everything down by its height. The tiles sit in an area no wider than the
            // screen; see the column above.
            Color.clear
                .frame(height: Theme.railsHeight(wide: wide) + 30)
                .overlay(alignment: .topLeading) { RailsPlaceholder() }
                .clipped()
                .padding(.top, Theme.railsSpacing)
                .transition(.opacity)
        } else {
            if !title.isEmpty {
                RailSection(title: "Auf deinem Server", paging: .ownPosters) {
                    LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                        ForEach(title, id: \.rowKey) { tile in
                            let item = Item(rust: tile)
                            TitleLink(item) {
                                SwiftlyTile(model: model, item: item, coreLook: RustTileLook(tile))
                            }
                            .buttonStyle(Theme.PressButton())
                            .swiftlyZoomSource(id: item.id)
                            .tileMenu(item, model: model)
                            .onAppear { Task { try? await core?.titleVisible(tile.id) } }
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                }
                .transition(.opacity)
            }
            if !seerrCards.isEmpty {
                RailSection(title: "Nicht auf deinem Server", paging: .posters(wide: wide)) {
                    LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                        ForEach(seerrCards) { card in
                            SeerrTitleLink(card) {
                                SwiftlyTile(card: card, width: Theme.railsWidth(wide: wide))
                            }
                            .buttonStyle(Theme.PressButton())
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                }
                .transition(.opacity)
            }
            if disrupted, title.isEmpty {
                // Seerr is not waited for: what the own server says is this page's main
                // answer.
                DisturbHint(model: model, retry: { Task { await load() } },
                             spacingTop: 26)
            } else if let empty = page?.emptyText {
                Text(verbatim: empty)
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .padding(.horizontal, Theme.margin(wide: wide))
                    .padding(.top, SwiftlyTokens.Spacing.xl)
            }
        }
    }

    // MARK: Laden

    /// The person's TMDB id comes from the own server's entry; Seerr then lists what is not on the server.
    private func loadSeerrCards() async {
        guard model.seerr.connected else { seerrCards = []; return }
        let known = (try? await model.client?.item(id: person.id))?.providerIds?["Tmdb"].flatMap(Int64.init)
        guard let tmdb = route.seerr?.tmdb ?? known else { return }
        let cards = await model.seerr.personCards(tmdb: tmdb)
        withAnimation(Theme.reveal) { seerrCards = cards }
    }

    private func load() async {
        if core == nil { core = try? AppCore.shared.person(session: model.session, person: person, origin: route.origin, seerr: route.seerr) }
        await core?.run(app: model)
    }
}
