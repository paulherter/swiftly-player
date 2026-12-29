import SwiftUI
import JellyfinKit
import SwiftlyDesign

// **The page frames.** Every page of the app is an instance of one of two frames, and the frame owns everything that
// sits *between* the components: the header and how content fades under it, the look's glow, the header targets, the
// search state, the margins above the tab bar and the scroll to the top. A page only brings its content (and its own
// rows under the title), so it cannot forget one of them or build a second version of it.
//
// - ``TabPage``: a root page of a tab (Start, Search, Downloads as a tab, the libraries).
// - ``Subpage``: every page one level deeper (Downloads from the profile, every sign-in page).
//
// The parts are the ones the pages used before (`BlurHeader`, `lookGlow`, `HeaderTargets`, `SubpageHeader`, the search
// rest height); only where they are put together moved here. Rules A1-A7 of the iPhone design spec.

// MARK: - TabPage

/// The search state of a ``TabPage`` (the Search tab; Live TV next).
///
/// `active`: the page is in search state (title row gone, field on top). `typed`: a word is in the field, so the header
/// may close up to the field. `field`: the field row (the field and, in search state, its close button).
struct TabSearch {
    var active: Bool
    var typed: Bool
    var field: AnyView
    /// `false`: the field shows only in search state; at rest a magnifier in `trailing` opens it (Live TV).
    var shownAtRest = true
}

/// The small title a scrolled root page shows on top . `onSwitch` is set only where the page
/// offers a library switch with more than one library (rule B12): then the title is the button "Filme ⌄", else plain text.
struct CompactTitle {
    var text: Text
    var onSwitch: (() -> Void)? = nil
}

/// **A root page.** The page passes its scroll view as `content`; the frame adds, from the inside out:
/// the scroll to the top (a new `order`, a second tap on the tab), the scroll distance for the header, the bottom margin
/// above the tab bar, the look's glow, the area pull-in, and the header as a safe-area inset of the scroll view itself
/// (the title row with `HeaderTargets`, the page's own rows under it, the search state), with the top veil behind it (``PageTopVeil``).
struct TabPage<Title: View, Trailing: View, Below: View, Content: View>: View {
    let model: AppModel
    /// The page's search state, if it has one.
    var search: TabSearch? = nil
    /// Bottom margin of the scroll content; `nil` is the tab page's own (above the tab bar narrow, 24 wide).
    var bottom: CGFloat? = nil
    /// A change scrolls the content to the top (sort, filter, library).
    var order: String = ""
    /// The list can get much shorter in place: it then never stands past its end (``ScrollInside``).
    var staysInside = false
    /// The header controls do not react (the looks preview of Start).
    var inactive = false
    /// **The page is a path, not a place** (Profile, Watchlist on the phone): it slides in from the right, so the title row
    /// is the subpage header with the back arrow (no profile mark), the system bar stays hidden and the swipe from the
    /// edge goes back. `nil`: a root (the title closure and the header targets).
    var pushed: PushedTitle? = nil
    /// The header stands on an opaque `surface.base` once the page scrolls (under its soft edge): for pages whose content must not show
    /// through the pinned rows (the guide grid scrolls cells under the chips).
    var opaqueHeader = false
    /// iPad: the page has no title of its own (Start); the top row alone stands over its content.
    var titleless = false
    /// The small title ; the plain-title initialisers fill it from their title.
    var compact: CompactTitle? = nil
    /// The page's first picture (first hero or rail image). Without a look glow of its own the top glow takes its
    /// colour from it; `nil`: no glow.
    var glowImage: URL? = nil
    /// The page has failed: the top glow turns to the error colour (`.error` backdrop).
    var glowError = false
    @ViewBuilder var title: () -> Title
    /// Controls before the watchlist and profile marks (narrow, inside `HeaderTargets`); wide they stand alone.
    @ViewBuilder var trailing: () -> Trailing
    /// The page's rows under the title row; they get the scroll distance (0...44) to fade with the finger (A4).
    @ViewBuilder var below: (CGFloat) -> Below
    @ViewBuilder var content: () -> Content

    @Environment(\.wide) private var wide
    /// Room the mini player for another device takes above the bar (`ElsewhereMini`).
    @Environment(\.elsewhereMiniRoom) private var elsewhereMiniRoom
    @Environment(\.statusColumn) private var statusColumn
    /// Room under the last line over the bar at the bottom: past the bar's veil. Beside the Duo's status column no bar and no veil
    /// stand there (`SectionBar`), only the old margin.
    private var barRoom: CGFloat {
        statusColumn > 0 ? Theme.stripHeight + 12 + elsewhereMiniRoom : Theme.scrollRoom(above: elsewhereMiniRoom)
    }
    /// The root of a column of the iPad's profile page: it stands as a page of its own (title, no way back, no top row).
    @Environment(\.screenTopGap) private var screenTopGap
    @Environment(\.padColumnRoot) private var padColumnRoot
    private var pushedNow: PushedTitle? { padColumnRoot ? nil : pushed }
    @Environment(\.windowButtons) private var windowButtons
    @Environment(\.sectionSelection) private var sectionChoice
    @Environment(\.openProfile) private var profileOpener
    /// iPad root page (not the search page, not a pushed page): the search field and the profile stand on top.
    private var padTop: Bool { wide && search == nil && pushedNow == nil && !padColumnRoot }
    /// Way back, field and profile in one row (iPad, Mac); a root page's way back rests.
    private var topRow: Bool {
        #if os(iOS)
        Theme.topRow(wide: wide)
        #else
        false
        #endif
    }
    /// iPad search page (element-18 „Suche“): no title of its own; its live field takes the place of the root pages' search
    /// button in the same top row, beside the profile picture, so Start and Suche share one top row.
    private var padSearchTop: Bool {
        wide && pushedNow == nil && !padColumnRoot && (search?.shownAtRest ?? false)
    }
    @Environment(\.sectionActive) private var sectionActive
    @Environment(\.tabStillTimes) private var anotherTime
    /// Read only by the header, so a scroll step never rebuilds the page.
    @State private var distance = ScrollDistance()
    #if DEBUG
    /// `-SwiftlyHeaderGrow <pt>`: four seconds after the page appears its header gets that much taller (a window mode with a bigger
    /// top margin arriving late); the content must follow, never slide under the field.
    @State private var proofHeaderExtra: CGFloat = 0
    #endif
    /// The finger's whole path (not clamped to 44), read only by the header and the small title .
    @State private var travelled = ScrollDistance()
    /// The height of the wide layouts' own bar row (search field and profile picture) above the header. Only the top
    /// veil reads it (`veilBar`); it feeds nothing else.
    @State private var barRow: CGFloat = 0
    /// **The room this frame keeps above its title row**, for the top veil (`swiftlyTopVeilMeasured(ownBar:)`): the
    /// search row and the gap under it, or the wide header's top margin. The same sums as the header's own `top` in
    /// `TabPageHeader`. Nothing on the phone, whose title row starts right under the status bar.
    private var veilBar: CGFloat {
        if padTop || padSearchTop { return barRow + Theme.padTitleTop }
        return wide ? Theme.headerTop + (windowButtons ? WindowButtons.height : 0) : 0
    }
    /// The height of the header under the wide layouts' bar row: the room between the bar and the content at rest.
    @State private var headerRow: CGFloat = 0
    /// **The top veil comes up once content runs under the bar, not before.** Under the wide layouts' bar row the
    /// content starts lower by the header's height, yet the veil was full after the same 30 pt as on the phone: the top
    /// went dark while nothing was under the bar yet, and the look's colour was gone in one small move. The veil's own distance therefore
    /// starts where the content reaches the bar: after the header's own room and the about 20 pt a root page's first row
    /// keeps above itself (measured on Start: the first row's title meets the field's lower edge after 33 pt, the header is 12).
    /// The phone's title row sits on the content, so nothing changes there.
    @State private var veilDistance = ScrollDistance()
    private var veilLead: CGFloat { padTop || padSearchTop ? (headerHasRows ? 0 : headerRow) + 20 : 0 }
    /// **A wide root page whose header shows its own rows under the bar** (Filme, Serien: the title button and the filter
    /// chips). There the first cover runs under the title after the first row's own 20 pt, long before it reaches the bar,
    /// so the veil starts then and hangs down over those rows.
    private var headerHasRows: Bool { padTop && !titleless }

    /// The header never leaves with the content: a root page's title, profile and rows stay on top under the glass,
    /// so no small
    /// centred title takes over. Subpages keep their pinned way back with the small title (`PushedTitle.stacked`).
    private var scrollsAway: Bool { false }

    var body: some View {
        content()
            // The open Duo: the page's scroll area runs to the screen's right edge, under the status column; the header, a safe-area inset below, stays
            // left of the column.
            .modifier(RunsToTrailingEdge())
            // Only the content steps back under the opening player; header, glow and bar stay still.
            .swiftlyRecedesForPlayer()
            // Winter's snow on the root page of a snowing section (``Region/snows``, set by `MainView`).
            .snowFall(active: sectionActive)
            .toTop(order: order, anotherTime: anotherTime, active: sectionActive, staysInside: staysInside)
            // The finger's path, zero at rest; past 44 pt (value rail, header fade) nothing changes any more.
            .onScrollGeometryChange(for: CGFloat.self) {
                $0.contentOffset.y + $0.contentInsets.top
            } action: { _, new in
                distance.setDown(new, until: Theme.valueRailsDistance)
                veilDistance.setDown(new - veilLead, until: SwiftlyTokens.Backdrop.headerFullScroll)
                if scrollsAway { travelled.setDown(new, until: .greatestFiniteMagnitude) }
                else if pushedNow?.stacked == true { travelled.setDown(new, until: SwiftlyHeaderTheme.stackedTravel) }
            }
            .pointerCalm()
            .contentMargins(.bottom, bottom ?? (wide ? 24 : barRoom), for: .scrollContent)
            // The look's glow, the same on every root page; it goes up with the content (A3).
            // Not in an iPad two-column page (profile): each column glowed on its own, two glows side by side; element-18 shows the profile
            // without one, like every settings subpage.
            .modifier(PageGlow(on: !padColumnRoot, image: glowImage, error: glowError))
            .environment(\.swiftlyPageOwnsErrorGlow, glowError)
            // The system's own shade under the status bar stays off: the top edge is the veil's alone.
            .swiftlyTopEdgeIsOurs()
            // Only the scroll area pulls in on a tab change; the header stays fixed like the bar below.
            .areaContent()
            // **The top veil hangs from the screen's edge, over the content and behind the header** (``PageTopVeil``): the
            // same on every root page and device, whatever rows the header carries.
            .overlay(alignment: .top) {
                PageTopVeil(distance: veilDistance)
                    .transformEnvironment(\.swiftlyTopVeilReach) { if headerHasRows { $0 += headerRow } }
            }
            // **The header is a safe-area inset, not an overlay** (A1): SwiftUI measures it, content runs underneath,
            // and no measured number can feed back into the margin. The reasoning is in `MainView`'s library page.
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(spacing: 0) {
                    #if DEBUG
                    Color.clear.frame(height: proofHeaderExtra)
                    #endif
                    if padTop || padSearchTop {
                        // In the row the title pages' back button stands in (`DetailHeader`: 44 at the top of the safe area,
                        // on the page margin), so the field, the picture and the way back share one line.
                        PadTopSearch(model: model, field: padSearchTop ? search?.field : nil,
                                  lead: topRow ? .rest : nil,
                                  openSearch: { sectionChoice?.wrappedValue = .search }, openProfile: { profileOpener?() })
                            .padding(.horizontal, Theme.margin(wide: wide))
                            .padding(.top, (topRow ? Theme.topRowTop(gap: screenTopGap) : Theme.padRowTop(gap: screenTopGap)) + (windowButtons ? WindowButtons.height : 0))
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { barRow = $0 }
                    }
                    TabPageHeader(model: model, distance: distance, search: padSearchTop ? nil : search, inactive: inactive, pushed: pushedNow,
                              padTop: padTop || padSearchTop, titleless: titleless || padSearchTop, opaque: opaqueHeader, travelled: scrollsAway || pushedNow?.stacked == true ? travelled : nil, compact: compact,
                              title: title, trailing: trailing, below: below)
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { headerRow = $0 }
                }
                // One surface: a click between or around the field and the picture lands here, never on the content
                // scrolled under it. The veil behind the top is the
                // frame's own (``PageTopVeil``), from the screen's edge down like the phone's. It lies behind and reaches up over the Mac's
                // title bar, where the row stands: as the header's own shape it would end at the safe area and cut the row.
                .background { Color.clear.contentShape(Rectangle()).ignoresSafeArea(edges: .top) }
            }
            #if DEBUG
            .task {
                let args = ProcessInfo.processInfo.arguments
                guard let at = args.firstIndex(of: "-SwiftlyHeaderGrow"), at + 1 < args.count, let pt = Double(args[at + 1]) else { return }
                try? await Task.sleep(for: .seconds(4))
                proofHeaderExtra = CGFloat(pt)
            }
            #endif
            // The veils of a page that is not in front are looked after again the moment it comes to the front.
            .environment(\.swiftlyPageInFront, sectionActive)
            // Outside the header's inset: the veil's length follows the bar alone (the system's and the room the frame
            // keeps above its title row), never the header's rows.
            .swiftlyTopVeilMeasured(ownBar: veilBar)
            #if os(iOS)
            .modifier(PushedChrome(pushed: pushedNow != nil))
            #endif
    }
}

/// Only on the Duo (inner display, and the outer one with its status column): the scroll area ignores the trailing safe area.
private struct RunsToTrailingEdge: ViewModifier {
    /// Read so the modifier is evaluated again when the Duo is folded or unfolded (`innerDisplay` alone is no observed state).
    @Environment(\.wide) private var wide
    func body(content: Content) -> some View {
        #if os(iOS)
        if wide && Theme.innerDisplay { content.ignoresSafeArea(.container, edges: .trailing) } else { content }
        #else
        content
        #endif
    }
}

/// The look's glow of a root page, left out in the iPad's two-column pages.
private struct PageGlow: ViewModifier {
    let on: Bool
    let image: URL?
    let error: Bool
    func body(content: Content) -> some View {
        if on { content.lookGlow(image: image, error: error) } else { content }
    }
}

#if os(iOS)

/// A pushed page hides the system bar and leaves by the swipe from the edge; a root page is left as it was.
private struct PushedChrome: ViewModifier {
    let pushed: Bool
    func body(content: Content) -> some View {
        if pushed {
            content.toolbar(.hidden, for: .navigationBar).background(SwipeBack())
        } else {
            content
        }
    }
}
#endif

/// The title of a pushed ``TabPage``: the subpage header's text and the way back.
struct PushedTitle {
    var title: String
    var back: () -> Void
    /// The way back on its own line, the title under it (every titled subpage).
    var stacked = true
    /// **The first page of a place** (Profil, Merkliste): in a place sheet it has no way back, only the X, and its big
    /// title stands left in the button row like a tab page's (`PlaceSheet`).
    var opensPlace = false
}

#if os(iOS)
/// **The window's top row on a page with a way back** (iPad, Mac): the root pages' row, in the same place, with a working arrow. The
/// headers of the pushed pages (`DetailHeader`, `SubpageHeader`) put it where their own bar stood.
struct PageTop: View {
    let back: () -> Void
    var action: AnyView? = nil
    @Environment(\.sectionSelection) private var section
    @Environment(\.openProfile) private var profile
    @Environment(\.screenTopGap) private var screenTopGap
    @Environment(\.windowButtons) private var windowButtons
    @Environment(\.settingsWindow) private var settingsWindow

    var body: some View {
        if settingsWindow {
            // A title opened from the Mac's settings window stands in it: its line holds the way back and the page's own control.
            SettingsWindowHeader(title: "", back: back) { action }
        } else {
            PadTopSearch(model: AppModel.only, lead: .back(back), action: action,
                         openSearch: { section?.wrappedValue = .search }, openProfile: { profile?() })
                .padding(.horizontal, Theme.margin(wide: true))
                .padding(.top, Theme.topRowTop(gap: screenTopGap) + (windowButtons ? WindowButtons.height : 0))
        }
    }
}

extension EnvironmentValues {
    /// A pushed page's header carries the window's top row: set by `MainView` for the pages beside the sidebar, off in covers and sheets.
    @Entry var pushedTopRow = false
}
#endif

// MARK: - Place sheet (PlaceClose and its X live in Style.swift, beside SubpageHeader: every target has that file)

/// **A place of its own** that belongs to the person, not to the content: on the phone it comes from below as a sheet,
/// on the iPad it stays where it is (sidebar, bar).
enum SheetPlace: String, Identifiable {
    case profile, watchlist
    var id: String { rawValue }
}

/// Opens a place sheet; set by `MainView` on the phone only, so elsewhere the header marks push as before.
struct PlaceOpener {
    let open: (SheetPlace) -> Void
}

extension EnvironmentValues {
    @Entry var placeOpener: PlaceOpener? = nil
}

/// The one link to a place (the bookmark and the profile picture at the top right): the sheet where the phone offers it,
/// else the push of its route.
struct PlaceLink<Label: View>: View {
    let place: SheetPlace
    @ViewBuilder let label: () -> Label
    @Environment(\.placeOpener) private var opener
    @Environment(\.looksPreviewing) private var looksOpen

    init(_ place: SheetPlace, @ViewBuilder label: @escaping () -> Label) {
        self.place = place
        self.label = label
    }

    var body: some View {
        if let opener {
            Button { opener.open(place) } label: { label() }
        } else if looksOpen {
            // The looks sheet is on top: a place does not open beneath it.
            Button {} label: { label() }
        } else {
            switch place {
            case .profile: NavigationLink(value: ProfileRoute()) { label() }
            case .watchlist: NavigationLink(value: WatchlistRoute()) { label() }
            }
        }
    }
}

extension TabPage where Title == TabPageTitle {
    /// The plain page title (`Theme.titleLarge`).
    init(_ title: Text, model: AppModel, search: TabSearch? = nil, bottom: CGFloat? = nil, order: String = "", staysInside: Bool = false,
         inactive: Bool = false, pushed: PushedTitle? = nil, opaqueHeader: Bool = false, titleless: Bool = false,
         onSwitch: (() -> Void)? = nil, glowImage: URL? = nil, glowError: Bool = false,
         @ViewBuilder trailing: @escaping () -> Trailing,
         @ViewBuilder below: @escaping (CGFloat) -> Below, @ViewBuilder content: @escaping () -> Content) {
        self.init(model: model, search: search, bottom: bottom, order: order, staysInside: staysInside, inactive: inactive, pushed: pushed,
                  opaqueHeader: opaqueHeader, titleless: titleless, compact: CompactTitle(text: title, onSwitch: onSwitch), glowImage: glowImage, glowError: glowError,
                  title: { TabPageTitle(title) }, trailing: trailing, below: below, content: content)
    }
}

extension TabPage where Title == TabPageTitle, Trailing == EmptyView, Below == EmptyView {
    init(_ title: Text, model: AppModel, search: TabSearch? = nil, bottom: CGFloat? = nil, order: String = "",
         inactive: Bool = false, pushed: PushedTitle? = nil, titleless: Bool = false, glowImage: URL? = nil,
         @ViewBuilder content: @escaping () -> Content) {
        self.init(title, model: model, search: search, bottom: bottom, order: order, inactive: inactive, pushed: pushed,
                  titleless: titleless, glowImage: glowImage, trailing: { EmptyView() }, below: { _ in EmptyView() }, content: content)
    }
}

/// The title of a root page: the header part's large title (`title.large`).
typealias TabPageTitle = SwiftlyHeaderTitle

/// The header of a ``TabPage``. It alone reads the scroll distance; the glass, the titles and the way back are
/// `SwiftlyPageHeader`.
private struct TabPageHeader<Title: View, Trailing: View, Below: View>: View {
    let model: AppModel
    let distance: ScrollDistance
    let search: TabSearch?
    let inactive: Bool
    let pushed: PushedTitle?
    /// iPad: the top row stands above this header (it brings the room above), and `titleless` drops the title line.
    var padTop = false
    var titleless = false
    var opaque = false
    /// Set when the header scrolls away with the content : the whole path of the finger.
    var travelled: ScrollDistance? = nil
    var compact: CompactTitle?
    @ViewBuilder var title: () -> Title
    @ViewBuilder var trailing: () -> Trailing
    @ViewBuilder var below: (CGFloat) -> Below
    @Environment(\.wide) private var wide
    @Environment(\.windowButtons) private var windowButtons
    @Environment(\.screenTopGap) private var screenTopGap
    @Environment(\.placeClose) private var placeClose
    @Environment(\.padColumnRoot) private var padColumnRoot
    @Environment(\.closeOverColumn) private var closeOverColumn
    /// Height of the header content at rest, measured outside the search state (A5).
    @State private var restHeight: CGFloat = 0

    private var searching: Bool { search?.active ?? false }

    private var smallTitle: SwiftlyHeaderCompact? {
        compact.map {
            SwiftlyHeaderCompact($0.text, switchIcon: $0.onSwitch == nil ? nil : Image(icon: "chevron.down", size: Theme.chevronSize),
                                 onSwitch: $0.onSwitch)
        }
    }

    var body: some View {
        // Everything below is built here, without reading the scroll distance, so a scroll step re-renders only
        // `ScrolledPageHeader` and the shade, never this body (profile image lookup, trailing pills, title).
        let margin = Theme.margin(wide: wide)
        // In a place sheet: its first page is a tab-like row (big title left, X right), every deeper page one pinned row.
        let placeRoot = placeClose != nil && pushed?.opensPlace == true
        let placeDeep = placeClose != nil && pushed != nil && !placeRoot
        ScrolledPageHeader(distance: distance, travelled: placeRoot ? nil : travelled, pushed: pushed != nil && !placeRoot, showsRow: pushed != nil || (!searching && !(padTop && titleless)),
                          stacked: pushed?.stacked ?? false, pinned: placeDeep, compact: smallTitle,
                          leadingInset: pushed == nil || placeRoot ? margin : Theme.backInset,
                          trailingInset: pushed == nil ? margin : Theme.backInset,
                          top: padTop ? Theme.padTitleTop
                              : (wide ? Theme.placeHeaderTop(columns: padColumnRoot || closeOverColumn) : 0) + screenTopGap
                                + (windowButtons ? WindowButtons.height : 0)
                                + (placeClose != nil && pushed != nil ? Theme.placeSheetTop : 0),
                          rowBottom: pushed == nil && (search?.shownAtRest ?? false) ? 12 : 0,
                          title: Group {
                              if let pushed {
                                  SwiftlyHeaderTitle(Text(verbatim: pushed.title), style: placeRoot ? .large : .subpage)
                              } else {
                                  title().foregroundStyle(Theme.font).disabled(inactive)
                                      // At a cold start the title comes in with the header's glyphs (`LaunchEntrance`).
                                      .modifier(LaunchChrome(part: .header))
                              }
                          },
                          lead: Group { if let pushed, !placeRoot { SwiftlyBackButton(perform: pushed.back) } },
                          trail: Group {
                              if pushed != nil, let placeClose {
                                  placeClose.button
                              } else if pushed == nil {
                                  Group {
                                      if wide {
                                          trailing()
                                      } else {
                                          HeaderTargets(name: model.session?.userName ?? "?", image: model.userImageURL(), model: model) { trailing() }
                                      }
                                  }
                                  .foregroundStyle(Theme.font).disabled(inactive)
                              }
                          },
                          searchField: Group {
                              if let search, search.shownAtRest || searching {
                                  search.field
                                      .padding(.top, wide ? (searching ? 0 : Theme.headerTop + (windowButtons ? WindowButtons.height : 0))
                                                          : (searching ? 8 : 4))
                                      // The header brings 12 under its content; the field keeps its 16 to the results.
                                      .padding(.bottom, SwiftlyTokens.Spacing.xs)
                              }
                          },
                          below: below)
        // **The header keeps its rest height while the page changes into search state** (A5): the header is the
        // scroll view's inset, so a shrinking header would move the content. Once a word is typed the results
        // replace the content anyway and the header closes up to the field.
        .onGeometryChange(for: CGFloat?.self) { searching || search == nil ? nil : $0.size.height } action: {
            if let height = $0 { restHeight = height }
        }
        // Content (field, title row) changes in the short standard spring; the reserved height itself never animates,
        // so no layout is interpolated while search opens or closes.
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: Theme.motionReduced), value: searching)
        .frame(minHeight: searching && !(search?.typed ?? true) ? restHeight : 0, alignment: .top)
        .transaction(value: searching) { $0.animation = nil }
        // Opaque as soon as something runs under it (30 pt like the soft edge); at rest the look's glow stays visible.
        // A soft edge hangs under the pinned rows then (the rows scroll under a lit edge, not a hard cut): a gradient
        // strip, not a `.shadow` (that re-blurred the whole header on every scroll frame).
        .background { if opaque { ScrolledHeaderShade(distance: distance) } }
    }
}

/// The part of the header that follows the finger: the only view that reads the scroll distance besides the shade.
private struct ScrolledPageHeader<Title: View, Lead: View, Trail: View, Field: View, Below: View>: View {
    let distance: ScrollDistance
    let travelled: ScrollDistance?
    let pushed: Bool
    let showsRow: Bool
    let stacked: Bool
    var pinned = false
    let compact: SwiftlyHeaderCompact?
    let leadingInset: CGFloat
    let trailingInset: CGFloat
    let top: CGFloat
    let rowBottom: CGFloat
    let title: Title
    let lead: Lead
    let trail: Trail
    let searchField: Field
    let below: (CGFloat) -> Below

    var body: some View {
        SwiftlyPageHeader(pushed ? .pushed : .tab, scrolled: (travelled ?? distance).value,
                          away: travelled != nil, glass: false, showsRow: showsRow, stacked: stacked, pinned: pinned, compact: compact,
                          leadingInset: leadingInset, trailingInset: trailingInset, top: top, rowBottom: rowBottom) {
            title
        } lead: {
            lead
        } trail: {
            trail
        } below: {
            VStack(alignment: .leading, spacing: 0) {
                searchField
                below(distance.value)
            }
        }
    }
}

/// Opaque as soon as something runs under it (30 pt like the soft edge); at rest the look's glow stays visible.
/// A soft edge hangs under the pinned rows then: a gradient strip, not a `.shadow` (that re-blurred the whole header on every scroll frame).
private struct ScrolledHeaderShade: View {
    let distance: ScrollDistance

    var body: some View {
        let covered = Double(min(max(distance.value / 30, 0), 1))
        Rectangle().fill(Theme.reason).ignoresSafeArea(edges: [.top, .horizontal])
            .overlay(alignment: .bottom) {
                LinearGradient(colors: [.black.opacity(SwiftlyTokens.Backdrop.headerShadeAlpha), .clear],
                               startPoint: .top, endPoint: .bottom)
                    .frame(height: SwiftlyTokens.Size.headerShadeHeight)
                    .offset(y: SwiftlyTokens.Size.headerShadeHeight)
                    .allowsHitTesting(false)
            }
            .opacity(covered)
    }
}

// MARK: - Subpage

#if os(iOS)
private struct OverAppKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    /// **A deep page is over the app** (rule G11): tab bar and mini player stay away. Set by ``Subpage`` only, read by the
    /// bar (`SectionBar`) and the mini player; no page sets it by hand.
    var overApp: Bool {
        get { self[OverAppKey.self] }
        set { self[OverAppKey.self] = newValue }
    }
}

private extension View {
    /// The one switch: the system tab bar goes too, should a page ever sit in one.
    @ViewBuilder func overApp(_ on: Bool) -> some View {
        self.environment(\.overApp, on).toolbar(on ? .hidden : .automatic, for: .tabBar)
    }
}
#endif

/// How a block stands in the middle of the window and not in the middle of what is left under the header. The iPhone's greeting
/// had no such correction and stood about 26 pt too low (F-32).
enum SubpageMiddle {
    /// The room to add under the block, so both sides of it lose the same.
    static func givenBack(top: CGFloat, bottom: CGFloat) -> CGFloat { max(0, top - bottom) }
}

/// How a form page (`Subpage(form:)`) keeps its end in sight when the room shrinks.
enum FormEnd {
    static let space = "subpage-form", end = "subpage-form-end", firstField = "subpage-form-first-field"
    static let fieldsTop = "subpage-form-fields-top", fieldsEnd = "subpage-form-fields-end"
    /// The air under the fields when the keyboard is right below them.
    static let fieldsAir: CGFloat = SwiftlyTokens.Spacing.md

    enum Travel: Equatable {
        /// Everything fits, or the page has no field of its own.
        case rest
        /// The end is this far out of sight and may come up.
        case end(CGFloat)
        /// More is missing than stands above the first field: the field stays in sight, no further.
        case firstField
    }

    /// - firstField: where the first field starts in the block; `nil` on a page that marks none, which stays where it is.
    static func travel(block: CGFloat, room: CGFloat, firstField: CGFloat?) -> Travel {
        guard let firstField, room > 0 else { return .rest }
        let missing = (block - room).rounded(.up)
        return missing <= 0 ? .rest : missing <= firstField ? .end(missing) : .firstField
    }

    /// Wide: only the fields with their error line have to stay in sight, the buttons under them may go behind the keyboard.
    static func travel(fields: ClosedRange<CGFloat>?, room: CGFloat) -> Travel {
        guard let fields else { return .rest }
        return travel(block: fields.upperBound + fieldsAir, room: room, firstField: fields.lowerBound)
    }

    /// A line under the fields that goes away again (a wrong PIN, until the next digit) does not pull the page back down.
    static func moves(from old: Travel, to new: Travel) -> Bool {
        if case .end(let before) = old, case .end(let now) = new { return now > before }
        return new != .rest
    }
}

private struct FormFirstFieldKey: EnvironmentKey { static let defaultValue: Binding<CGFloat?>? = nil }
extension EnvironmentValues {
    fileprivate var formFirstField: Binding<CGFloat?>? {
        get { self[FormFirstFieldKey.self] }
        set { self[FormFirstFieldKey.self] = newValue }
    }
}
private struct FormFirstField: ViewModifier {
    @Environment(\.formFirstField) private var place
    func body(content: Content) -> some View {
        content
            .id(FormEnd.firstField)
            .onGeometryChange(for: CGFloat.self) { $0.frame(in: .named(FormEnd.space)).minY } action: { place?.wrappedValue = $0 }
    }
}
private struct FormFieldsKey: EnvironmentKey { static let defaultValue: Binding<ClosedRange<CGFloat>?>? = nil }
extension EnvironmentValues {
    fileprivate var formFields: Binding<ClosedRange<CGFloat>?>? {
        get { self[FormFieldsKey.self] }
        set { self[FormFieldsKey.self] = newValue }
    }
}

/// **The fields of a form page and the error line under them.** On wide layouts (iPad) the page keeps this group above the keyboard;
/// the system alone only shows the line of text, so half a PIN cell and the error stayed hidden. Draws nothing of its own.
struct FormFields<Content: View>: View {
    /// `false` while the page has more fields below the group: whoever types there is not pulled back up to it.
    var active = true
    @ViewBuilder var content: () -> Content
    @Environment(\.formFields) private var place
    @State private var stands: ClosedRange<CGFloat>?

    var body: some View {
        VStack(spacing: 0) { content() }
            .id(FormEnd.fieldsTop)
            .overlay(alignment: .bottom) {
                // Hangs under the group without taking room: what is scrolled to, so the air comes along.
                Color.clear.frame(height: FormEnd.fieldsAir)
                    .id(FormEnd.fieldsEnd)
                    .alignmentGuide(.bottom) { $0[.top] }
                    .allowsHitTesting(false)
            }
            .onGeometryChange(for: ClosedRange<CGFloat>.self) {
                let f = $0.frame(in: .named(FormEnd.space))
                return f.minY...max(f.minY, f.maxY)
            } action: { stands = $0; place?.wrappedValue = active ? $0 : nil }
            .onChange(of: active) { _, on in place?.wrappedValue = on ? stands : nil }
            .onDisappear { place?.wrappedValue = nil }
    }
}

extension View {
    /// Marks the first field of a form page: the page then keeps its last line above the buttons while the keyboard is up.
    @ViewBuilder func formFirstField(_ first: Bool = true) -> some View {
        if first { modifier(FormFirstField()) } else { self }
    }

    /// The same mark where it moves between two parts of a page: the parts themselves (focus, what is open) stay as they are.
    func formFirstField(while active: Bool) -> some View {
        overlay(alignment: .top) {
            if active { Color.clear.frame(height: 0).modifier(FormFirstField()).allowsHitTesting(false).accessibilityHidden(true) }
        }
    }
}

/// **A page one level deeper.** The app's back button and the title in `SubpageHeader`, no glow, no system bar (its glass
/// back button would stand above ours), the swipe from the edge goes back.
///
/// Two layouts, one header:
/// - list (`content` is the page's scroll view): content runs under the title and fades there, the header backdrop
/// comes with the scroll distance (A7).
/// - form (the sign-in pages): the frame builds the scroll view around `content`, a glow on top, the buttons in a dock
/// at the bottom; `title == nil` is the first start, where the page is the whole screen and has only the arrow.
struct Subpage<Content: View, Right: View, Dock: View>: View {
    /// `place`: a place beside the iPad sidebar that is no page of its own (the profile's two columns): no header, no
    /// way back, the system bar hidden; its columns are pages and bring their own snow.
    fileprivate enum Layout { case list, form(glow: LookGlow, centered: Bool), place }
    var title: String?
    var back: (() -> Void)?
    /// The first page of a flow opened from Settings: the swipe from the edge leaves the flow like on any subpage.
    var leavesBySwipe = true
    /// A form page without an arrow that keeps the header of the page before it (``SubpageHeader/holdsBackPlace``).
    var holdsBackPlace = false
    /// A form page whose row marked with ``SwiftlyLoginMiddle`` stands in the vertical middle of the screen (Quick Connect code).
    var middleRow = false
    /// The whole block stands in the vertical middle (greeting after sign-in; the Quick Connect page when wide).
    var blockCentred = false
    fileprivate var layout: Layout
    /// `true`: this page covers the app, so the tab bar and the mini player are hidden (rule G11). Deep pages keep the
    /// default; only a page that must show the bar passes `false`.
    var overApp = true
    @ViewBuilder var right: () -> Right
    @ViewBuilder var content: () -> Content
    @ViewBuilder var dock: () -> Dock
    @Environment(\.wide) private var wide
    /// Form: the height of the block on its own, where its first field stands in it, and how far the end is out of sight.
    @State private var formHeight: CGFloat = 0
    @State private var formFirstField: CGFloat?
    @State private var formScroll: Task<Void, Never>?
    /// Form, wide: where the fields with their error line stand in the block (``FormFields``).
    @State private var formFields: ClosedRange<CGFloat>?
    /// Where a sign-in flow sits (its settings title, or none on the first start); a form without its own title uses it.
    @Environment(\.loginChrome) private var chrome
    @Environment(\.closeOverColumn) private var closeOverColumn
    @Environment(\.windowButtons) private var windowButtons

    @Environment(\.settingsWindow) private var settingsWindow

    @ViewBuilder var body: some View {
        if case .place = layout {
            framed
        } else {
            // No snow on subpages: Winter snows only on the root pages of its sections (``Region/snows``).
            framed
            #if os(iOS)
                .overApp(overApp)
            #endif
        }
    }

    /// The whole block stands in the vertical middle: the greeting everywhere, the Quick Connect page when wide.
    private var centredBlock: Bool { blockCentred || (middleRow && wide) }

    @ViewBuilder private var framed: some View {
        switch layout {
        case .place:
            content()
                #if os(iOS)
                .toolbar(.hidden, for: .navigationBar)
                #endif
        case .list:
            content()
                .swiftlyRecedesForPlayer()
                .fadingUnderSubpageHeader(title: title ?? "", back: { back?() }, right: right)
                #if os(iOS)
                .toolbar(.hidden, for: .navigationBar)
                .background { if leavesBySwipe { SwipeBack() } }
                #endif
        case let .form(glow, centered):
            ZStack(alignment: .top) {
                PageGround()
                // The settings window has its own plain ground: under its header the glow would end in a hard edge.
                if !settingsWindow { LookGlowLayer(glow: glow).ignoresSafeArea().allowsHitTesting(false) }
                GeometryReader { geo in
                    ScrollViewReader { reader in
                    ScrollView {
                        VStack(spacing: 0) {
                            content()
                                .environment(\.formFirstField, $formFirstField)
                                .environment(\.formFields, $formFields)
                            // Wide (iPad, Mac window): the buttons belong to the group, right under it, and the group stands in
                            // the middle. Narrow (iPhone) keeps them at the bottom edge, above the keyboard.
                            if wide {
                                VStack(spacing: SwiftlyTokens.Spacing.xs) { dock() }.padding(.top, SwiftlyTokens.Spacing.xl)
                            }
                        }
                            .environment(\.loginFormCentred, centered)
                            .frame(maxWidth: Theme.formWidth)
                            .padding(.horizontal, Theme.margin(wide: wide))
                            // A block that stands in the middle keeps the same air above and below, and the room
                            // the header takes at the top is given back at the bottom: the block's middle is the window's middle,
                            // not the middle of what is left under the header.
                            .padding(.top, centredBlock ? SwiftlyTokens.Spacing.xl : wide ? 96 : SwiftlyTokens.Spacing.sm)
                            .padding(.bottom, SwiftlyTokens.Spacing.xl)
                            .padding(.bottom, centredBlock ? SubpageMiddle.givenBack(top: geo.safeAreaInsets.top, bottom: geo.safeAreaInsets.bottom) : 0)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { formHeight = $0 }
                            .coordinateSpace(.named(FormEnd.space))
                            // One fixed slot from the top on every sign-in page and both device sizes: never centred, so the
                            // title keeps its height from page to page and the keyboard does not move it.
                            .frame(maxWidth: .infinity, minHeight: geo.size.height,
                                   alignment: centredBlock ? .center
                                              : middleRow ? Alignment(horizontal: .center, vertical: .loginMiddle) : .top)
                            .id(FormEnd.end)
                    }
                    .scrollBounceBehavior(.basedOnSize)
                    .scrollDismissesKeyboard(.interactively)
                    // **A form with fields keeps its last line above the buttons** when the keyboard or an error line takes the room:
                    // the page moves up by what is missing. One turn later, once the scroll view has its new insets.
                    // Wide: the fields and their error line, above the keyboard.
                    .onChange(of: wide ? FormEnd.travel(fields: formFields, room: geo.size.height)
                                       : FormEnd.travel(block: formHeight, room: geo.size.height, firstField: formFirstField)) { old, travel in
                        guard wide ? FormEnd.moves(from: old, to: travel) : travel != .rest else { return }
                        formScroll?.cancel()
                        formScroll = Task { @MainActor in
                            func move() {
                                withAnimation(Theme.motionReduced ? nil : SwiftlyMotion.standard) {
                                    if case .firstField = travel { reader.scrollTo(wide ? FormEnd.fieldsTop : FormEnd.firstField, anchor: .top) }
                                    else { reader.scrollTo(wide ? FormEnd.fieldsEnd : FormEnd.end, anchor: .bottom) }
                                }
                            }
                            move()
                            // A part that opens grows frame by frame, and the scroll view goes only as far as it has grown: the scroll
                            // above stops short, and the new fields stayed behind the button. Once it is open the page goes the rest (F-540).
                            guard !wide, (try? await Task.sleep(for: .seconds(SwiftlyTokens.Motion.standard.response))) != nil else { return }
                            move()
                        }
                    }
                    }
                }
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                if let title = title ?? chrome.title {
                    SubpageHeader(title: title, back: back, bottom: 0, holdsBackPlace: holdsBackPlace) { EmptyView() }
                } else if settingsWindow {
                    SubpageHeader(title: "", back: back, bottom: 0) { EmptyView() }
                } else {
                    HStack { if let back { SwiftlyBackButton(perform: back) } else { Color.clear.frame(width: 44, height: 44) }; Spacer() }
                        .padding(.horizontal, Theme.backInset == 2 ? Theme.margin(wide: wide) - 12 : Theme.backInset)  // iOS: the detail pages' place
                        .padding(.top, closeOverColumn ? Theme.placeHeaderTop(columns: true) : windowButtons ? WindowButtons.height : 0)  // on the X's line, as `SubpageHeader`
                }
            }
            #if os(iOS)
            .toolbar(.hidden, for: .navigationBar)
            .background { if leavesBySwipe { SwipeBack() } }
            #endif
            // The iPad as the phone: the form stands at the top
            // in its reading width, its buttons at the bottom edge and with the keyboard, like Apple's sign-in screens.
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if !wide {
                VStack(spacing: SwiftlyTokens.Spacing.xs) { dock() }
                    .frame(maxWidth: Theme.formWidth)
                    .padding(.horizontal, Theme.margin(wide: wide)).padding(.bottom, SwiftlyTokens.Spacing.md)
                    .frame(maxWidth: .infinity)
                    // The buttons stand on the page's own ground: a line scrolled this far fades out above them and never shows
                    // around or behind them.
                    .background {
                        if Dock.self != EmptyView.self {
                            Theme.reason.ignoresSafeArea(edges: .bottom)
                                .overlay(alignment: .top) {
                                    LinearGradient(colors: [Theme.reason.opacity(0), Theme.reason], startPoint: .top, endPoint: .bottom)
                                        .frame(height: SwiftlyTokens.Spacing.md)
                                        .offset(y: -SwiftlyTokens.Spacing.md)
                                        .allowsHitTesting(false)
                                }
                        }
                    }
                }
            }
        }
    }
}

extension Subpage where Dock == EmptyView {
    /// A list subpage: `content` is its scroll view.
    init(title: String, back: @escaping () -> Void, @ViewBuilder right: @escaping () -> Right,
         @ViewBuilder content: @escaping () -> Content) {
        self.init(title: title, back: back, leavesBySwipe: true, layout: .list,
                  right: right, content: content, dock: { EmptyView() })
    }
}

extension Subpage where Dock == EmptyView, Right == EmptyView {
    init(title: String, back: @escaping () -> Void, @ViewBuilder content: @escaping () -> Content) {
        self.init(title: title, back: back, right: { EmptyView() }, content: content)
    }
}

extension Subpage where Dock == EmptyView, Right == EmptyView {
    /// A place beside the iPad sidebar (``Layout/place``): `content` draws everything, the frame only hides the system bar.
    init(place content: @escaping () -> Content) {
        self.init(title: nil, back: nil, leavesBySwipe: false, layout: .place,
                  right: { EmptyView() }, content: content, dock: { EmptyView() })
    }
}

extension Subpage where Right == EmptyView {
    /// A form subpage (sign-in): the frame scrolls `content`, `dock` holds the buttons at the bottom.
    init(form title: String? = nil, glow: LookGlow = .soft, back: (() -> Void)? = nil, leavesBySwipe: Bool = true,
         centered: Bool = false, holdsBackPlace: Bool = false, middleRow: Bool = false, blockCentred: Bool = false,
         @ViewBuilder content: @escaping () -> Content, @ViewBuilder dock: @escaping () -> Dock) {
        self.init(title: title, back: back, leavesBySwipe: leavesBySwipe, holdsBackPlace: holdsBackPlace, layout: .form(glow: glow, centered: centered),
                  right: { EmptyView() }, content: content, dock: dock)
        self.middleRow = middleRow
        self.blockCentred = blockCentred
    }
}

extension EnvironmentValues {
    /// The page stands in the Mac's settings window (`MacSettingsView`).
    @Entry var settingsWindow = false
    /// Leaves the Mac's settings; set on the first page of an area only, which so has no way back.
    @Entry var settingsHome: (() -> Void)? = nil
    /// What an area of the Mac's settings shows over and under its page's own groups.
    @Entry var settingsHead: AnyView? = nil
    @Entry var settingsFoot: AnyView? = nil
}

/// The place of `settingsHead` or `settingsFoot` in a settings page; nothing outside the Mac's settings.
struct SettingsExtra: View {
    enum Place { case head, foot }
    let place: Place
    @Environment(\.settingsHead) private var head
    @Environment(\.settingsFoot) private var foot
    var body: some View { place == .head ? head : foot }
}

/// The ground of a page: the app's, in the Mac's settings window that window's.
struct PageGround: View {
    @Environment(\.settingsWindow) private var settingsWindow
    var body: some View { (settingsWindow ? SwiftlyWindowMetric.ground.color : Theme.reason).ignoresSafeArea() }
}

/// Pulls a settings page's first group up under the header.
struct FirstGroupTrim: ViewModifier {
    @Environment(\.settingsWindow) private var settingsWindow
    func body(content: Content) -> some View {
        content.padding(.top, settingsWindow ? SwiftlyWindowMetric.pageTop - SwiftlyWindowMetric.groupTop : -Theme.firstGroupTrim)
    }
}

#if os(iOS)
/// The top of a page in the Mac's settings window: the way back of a page over an area's own, the title, the page's own control. The
/// window's X stands at the end of this line (`MacSettingsView`).
struct SettingsWindowHeader<Right: View>: View {
    let title: String
    let back: (() -> Void)?
    @ViewBuilder var right: Right
    @Environment(\.settingsHome) private var home

    var body: some View {
        let m = SwiftlyWindowMetric.self
        HStack(spacing: SwiftlyTokens.Spacing.xs) {
            if let back, home == nil {
                // The arrow's ink stands on the title's line: its target reaches past it.
                SwiftlyBackButton(perform: back).padding(.leading, -SwiftlyTokens.Spacing.md)
            }
            Text(verbatim: title).swiftlyText(m.title).foregroundStyle(Theme.font).lineLimit(1)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            right
        }
        .padding(.leading, m.headerLead)
        .padding(.trailing, m.headerTrail + m.round + SwiftlyTokens.Spacing.sm)
        .frame(height: m.header)
        .background { m.ground.color }
    }
}
#endif

private struct PadColumnRootKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    var padColumnRoot: Bool {
        get { self[PadColumnRootKey.self] }
        set { self[PadColumnRootKey.self] = newValue }
    }
}

/// The row a sign-in page puts in the vertical middle of the screen: mark it with `.alignmentGuide(.loginMiddle) { $0[VerticalAlignment.center] }`.
extension VerticalAlignment {
    private enum LoginMiddle: AlignmentID {
        static func defaultValue(in d: ViewDimensions) -> CGFloat { d[VerticalAlignment.center] }
    }
    static let loginMiddle = VerticalAlignment(LoginMiddle.self)
}

extension Theme {
    /// Wide root pages: the air between the bar row (search field, profile) and the header's title row. It was 16 pt, which
    /// left the title button 15 pt under the field while everything below it keeps 20.
    static let padTitleTop: CGFloat = SwiftlyTokens.Spacing.xl
}
