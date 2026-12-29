import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore

/// The page of a title the own server does not have yet.
///
/// **The same page as usual, just a different action.** Hero, status row, one big button, description, cast
/// and similar titles are the series page's building blocks line by line (the spacing, the hero that
/// measures itself in the "blatt" space, the weak gradient). What deviates: the status stands in the proof
/// row, the big button asks instead of playing, and a series lists its seasons with their state.
///
/// Everything that is a decision (state words, the button, the quota, which seasons can be ticked) comes
/// from the core's `SeerrTitleScreen` through ``SeerrTitleFlow``; this view draws it.
struct SeerrDetailView: View {
    let model: AppModel
    let hit: JellyfinKit.SeerrHit

    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide

    /// Scroll distance lives outside the page, so scrolling rebuilds only the header, not the whole page.
    @State private var distance = ScrollDistance()
    @State private var flow: SeerrTitleFlow?
    @State private var adminBusy: Int64?
    /// A series: the page's tabs as on the library series page ("Staffel N" menu, cast, similar).
    @State private var tab = 0
    @State private var seasonListOpen = false

    private var info: SwiftlyCore.SeerrTitleInfo? { flow?.info }

    var body: some View {
        Group {
            if hit.isSeries { seriesPage } else { filmPage }
        }
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        .background(SwipeBack())
        #endif
        .task { await load() }
    }

    /// **The series page is the library series page's frame** (`SeriesPageFrame`, mode `.seerr`): the same header, share
    /// button, head block, tab row and episode rows. What differs is what the parts hold.
    private var seriesPage: some View {
        SeriesPageFrame(mode: .seerr, title: title, logo: nil, secondaryLine: secondaryLine,
                        headerImage: info?.backdrop.flatMap { URL(string: $0) } ?? hit.backdrop(),
                        distance: distance, back: { back() },
                        share: ShareTitleLink(tmdb: hit.id, series: true, name: title),
                        proof: { proofRow },
                        action: { primaryBlock },
                        description: { description },
                        tabs: { seriesTabRow },
                        content: { seriesContent },
                        foot: {
                            if flow == nil || info?.load == .offline || info?.load == .failed {
                                DisturbHint(model: model, retry: { Task { await retry() } },
                                            address: model.seerr.address, loads: flow?.retrying ?? false)
                            }
                        },
                        over: {
                            if let flow {
                                // The same season menu as the library series page; a season that can be asked for opens the sheet.
                                SeasonPickerHost(opened: $seasonListOpen, library: [], selectedID: nil, seerr: flow.picker,
                                                 selectLibrary: { _ in }, request: { number in
                                                     // A season that cannot be asked for opens no sheet; the menu closes either way
                                                     // (Prüfer #81: the tap on "Staffel 1" left the list open).
                                                     withAnimation(Theme.leap) { seasonListOpen = false }
                                                     flow.pickEpisodeSeason(number)
                                                     flow.open(season: number)
                                                 })
                                RequestSheet(flow: flow).zIndex(20)
                            }
                        })
    }

    /// **The film page is the same frame**: header, colour mesh from the picture, head
    /// block and spacing come from `SeriesPageFrame`; the film's own picture had no colour under it before.
    private var filmPage: some View {
        SeriesPageFrame(mode: .seerr, backdrop: .movie, title: title, logo: nil, secondaryLine: secondaryLine,
                        headerImage: info?.backdrop.flatMap { URL(string: $0) } ?? hit.backdrop(),
                        distance: distance, back: { back() },
                        share: ShareTitleLink(tmdb: hit.id, series: false, name: title),
                        proof: { proofRow },
                        action: { primaryBlock },
                        description: { description },
                        tabs: { EmptyView() },
                        content: {
                            VStack(alignment: .leading, spacing: 0) {
                                cast
                                similarRail
                            }
                        },
                        foot: {
                            if flow == nil || info?.load == .offline || info?.load == .failed {
                                DisturbHint(model: model, retry: { Task { await retry() } },
                                            address: model.seerr.address, loads: flow?.retrying ?? false)
                            }
                        },
                        over: {
                            if let flow { RequestSheet(flow: flow).zIndex(20) }
                        })
    }

    private func retry() async {
        if let flow { await flow.retry() } else { await load() }
    }

    private func load() async {
        guard model.seerr.connected else { return }
        await model.seerr.start.wait()
        let made = flow ?? SeerrTitleFlow(hub: model.seerr.hub, art: hit.art, tmdb: Int64(hit.id))
        flow = made
        await made.start()
        #if DEBUG
        // Proof hook (Werkzeuge/sheet-ride-run.sh): `-SwiftlyLiveOpenSheet <season|0>` opens the request sheet once the page rests.
        let args = ProcessInfo.processInfo.arguments
        if let at = args.firstIndex(of: "-SwiftlyLiveOpenSheet"), at + 1 < args.count {
            try? await Task.sleep(for: .seconds(3))
            let season = Int64(args[at + 1]) ?? 0
            // `-SwiftlyLiveOpenSheetViaList`: through the season list, as a click on a season's plus goes (Mac: the pointer
            // stands at the list's button first and at the plus then, `SWIFTLY_PROOF_POINTER`).
            if args.contains("-SwiftlyLiveOpenSheetViaList") {
                SwiftlyPointerSpot.proofPointer(0)
                seasonListOpen = true
                try? await Task.sleep(for: .seconds(3))
                SwiftlyPointerSpot.proofPointer(1)
                withAnimation(Theme.leap) { seasonListOpen = false }
                made.pickEpisodeSeason(season)
                made.open(season: season)
                return
            }
            made.open(season: season > 0 ? season : nil)
        }
        #endif
    }

    // MARK: Parts

    private var title: String {
        guard let name = info?.title, !name.isEmpty else { return hit.title }
        return name
    }

    private var secondaryLine: String {
        if let line = info?.secondaryLine, !line.isEmpty { return line }
        return hit.isSeries ? String(localized: "Serie") : String(localized: "Film")
    }

    /// The state in the app's proof row (the same row as "Direct Play" there), then the stars.
    private var proofRow: some View {
        ProofRow(rating: info?.rating.flatMap { $0 > 0 ? $0 : nil },
                 own: info?.badge.map { (symbol: $0.symbol, word: $0.line, color: $0.kind.tint) })
            .animation(Theme.reveal, value: info?.badge)
    }

    /// **A status is not a button.** What waits or loads says so instead of offering a second request; what is
    /// locked (limit reached) stays a muted button with the reason right under it.
    @ViewBuilder
    private var primaryBlock: some View {
        if let info, info.primary.kind != .hidden {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                Button { flow?.open(season: nil) } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.sm) {
                        if info.primary.kind == .request {
                            Image(icon: "plus", size: 15).font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size, weight: .semibold))
                        } else if info.primary.kind == .requested {
                            Image(icon: "checkmark", size: 15).font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size, weight: .semibold))
                        }
                        Text(verbatim: info.primary.text)
                    }
                }
                .buttonStyle(.primary(stretches: true))
                .disabled(info.primary.kind != .request || !info.primary.enabled)
                .accessibilityIdentifier("seerr-primary")
                if info.primary.kind == .request || info.primary.kind == .locked {
                    QuotaLine(text: flow?.quota, warning: info.primary.kind == .locked)
                }
            }
            .animation(Theme.leap, value: info.primary.kind)
        }
    }

    @ViewBuilder
    private var description: some View {
        if let text = info?.overview, !text.isEmpty {
            CollapsibleText(text: text)
        }
    }

    // MARK: Series tabs

    /// **The library series page's tab row**: "Staffel N" with its chevron (a menu of the seasons), cast, similar.
    /// The rows under "Staffel N" are the episodes of that season, as there.
    @ViewBuilder
    private var seriesTabRow: some View {
        let current = flow?.episodeSeasonRow
        let menu = (flow?.picker.count ?? 0) > 0
        PageTab(title: ["Folgen", "Besetzung", "Ähnliches", "Extras"],
                selected: $tab,
                firstLabel: current?.title ?? (menu ? String(localized: "Staffel") : nil),
                firstChevron: menu,
                chevronOpen: seasonListOpen,
                hiddenTabs: [3],
                onReselect: { _ in
                    if menu { withAnimation(Theme.leap) { seasonListOpen.toggle() } }
                })
    }

    @ViewBuilder
    private var seriesContent: some View {
        switch tab {
        case 0:
            if let flow, flow.episodeSeasonRow != nil {
                SeerrEpisodes(flow: flow, margin: Theme.margin(wide: wide), chrome: false)
                    .readColumn(wide: wide, inset: Theme.margin(wide: wide))
            } else if flow != nil {
                // The page's first answer carries the episodes; without any the area says so instead of standing empty.
                Text("Zu dieser Serie sind noch keine Folgen bekannt.")
                    .growing(15).foregroundStyle(Theme.fontQuiet)
                    .padding(.horizontal, Theme.margin(wide: wide)).padding(.top, SwiftlyTokens.Spacing.md)
            }
        case 1: cast
        default: similarRail
        }
    }

    // MARK: Cast and similar

    /// Word for word as `ItemDetailView.cast`, only with TMDB's heads, limit twelve. A tap opens the person page with
    /// the TMDB id (`PersonRoute(seerrCast:)`), like a library cast tile.
    @ViewBuilder
    private var cast: some View {
        let folks = info?.cast ?? []
        if !folks.isEmpty {
            RailSection(title: "Besetzung", paging: .people(gap: SwiftlyTokens.Spacing.md)) {
                HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.md) {
                    ForEach(Array(folks.prefix(12).enumerated()), id: \.offset) { _, person in
                        NavigationLink(value: PersonRoute(seerrCast: person, origin: info?.title)) {
                            SwiftlyTile(person: person.image.flatMap { URL(string: $0) }, name: person.name, role: person.role)
                        }
                        .buttonStyle(Theme.PressButton())
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
        }
    }

    @ViewBuilder
    private var similarRail: some View {
        let other = info?.similar ?? []
        if !other.isEmpty {
            RailSection(title: "Ähnliche Titel", paging: .posters(wide: wide)) {
                HStack(alignment: .top, spacing: Theme.tileSpacing) {
                    ForEach(other) { card in
                        NavigationLink(value: card.route) {
                            SwiftlyTile(card: card, width: Theme.railsWidth(wide: wide))
                        }
                        .buttonStyle(Theme.PressButton())
                    }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
            }
        }
    }
}
