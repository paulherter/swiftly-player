import JellyfinKit
import SwiftlyDesign
import SwiftUI
#if os(iOS)
import UIKit
#endif

/// The page a title opens: series, playlist, collection, an episode's season, or the film page.
struct TitlePage: View {
    let model: AppModel
    let item: Item
    /// Display only (``FirstOpenPrewarm``): the series branch draws the stand-in series without a core.
    var prewarm = false

    var body: some View {
        if item.type == "Series" {
            if prewarm { SeriesDetailView(prewarmModel: model) } else { SeriesDetailView(model: model, series: item) }
        } else if item.type == "Playlist" {
            PlaylistView(model: model, playlist: item, art: nil)
        } else if item.opensCollection {
            // A collection from search or watchlist: no section, so everything in it.
            CollectionView(model: model, collection: item, art: nil)
        } else if item.type == "Episode" {
            // Episodes get no page of their own; they lead to their season. A page
            // for a single episode would carry nothing the list does not already show.
            SeasonTarget(model: model, episode: item)
        } else {
            ItemDetailView(model: model, item: item)
        }
    }
}

#if os(iOS)
/// **What `MainView` draws over its pages, once more over a page presented above them** (title cover, profile and
/// watchlist): "Gemeinsam schauen" with its strip and messages, what a tile menu ordered, and "Server wechseln". Drawn by the root alone
/// they stood unseen behind the presented page until it was closed (F-602, F-603).
struct CoverFlows: ViewModifier {
    let model: AppModel
    /// The stand-in cover of the prewarm shows none of it.
    var off = false
    @Environment(TakeoverModel.self) private var takeover: TakeoverModel?
    @State private var gemeinsam = SharedModel.shared

    func body(content: Content) -> some View {
        content
            // As in `MainView`: while a card is up, only its rows are in the VoiceOver order.
            .accessibilityHidden(!off && gemeinsam.pagesCardOpen)
            .overlay {
                if !off {
                    ZStack {
                        SharedFlows(takeover: takeover?.offerings ?? [],
                                    continueWatching: { takeover?.continueHere = $0 })
                        TileRequestLayer(model: model)
                    }
                }
            }
            .overlay(alignment: .topTrailing) { if !off { SwitchServerSheet(model: model) } }
    }
}

/// The question behind "Server wechseln" on an offline page (`AppModel.switchServerAsked`), over the root and over every
/// page presented above it (``CoverFlows``).
// lint-components: allow (host of the package's sheet, no look of its own)
struct SwitchServerSheet: View {
    let model: AppModel

    var body: some View {
        SwiftlySheet(opened: Binding(get: { model.switchServerAsked }, set: { model.switchServerAsked = $0 }),
                     title: String(localized: "Server wechseln"),
                     actions: [
            TitleAction(symbol: "rectangle.portrait.and.arrow.right",
                        text: "Abmelden", cautionary: true) { model.signOut() },
        ], note: "Du kannst dich jederzeit wieder anmelden.")
    }
}

extension View {
    /// The cover a section's root stack opens titles in. It runs its own stack, so a season, an episode, a person or a
    /// similar title opens inside it as before; the player is presented from the topmost controller, so from here too.
    func titleCover(model: AppModel, item: Binding<Item?>, seerr: Binding<SeerrHit?> = .constant(nil)) -> some View {
        swiftlySystemCover(item: item) { title in
            TitlePage.cover(model: model, title: title)
        }
        // A Seerr title (not on the server) opens the same way: the zoom out of its tile.
        .swiftlySystemCover(item: seerr) { hit in
            TitlePage.seerrCover(model: model, hit: hit)
        }
    }
}

extension TitlePage {
    /// What a title cover shows: the page in its own stack with every destination. One function for the cover and for
    /// its prewarm, so both are the same view type.
    @MainActor
    static func cover(model: AppModel, title: Item, prewarm: Bool = false) -> some View {
        NavigationStack {
            TitlePage(model: model, item: title, prewarm: prewarm)
                .targetPlace(model: model)
                .onDisappear { if !prewarm { AppLog.writeOut("[Zoom] Seite verschwunden \(title.id)") } }
                #if DEBUG || DEVLOG
                .onAppear { if !prewarm { TurnReport.lockLine("Titel offen") } }
                .onDisappear { if !prewarm { TurnReport.lockLine("Titel zu") } }
                #endif
        }
        .modifier(CoverFlows(model: model, off: prewarm))
        .environment(\.titleOpener, nil)
        // A title opened from a place sheet is its own page: no X of the sheet in its headers.
        .environment(\.placeClose, nil)
        .environment(\.closeOverColumn, false)
        .swiftlyZoomDestination(id: title.id)
    }

    /// The Seerr page of a title the own server does not have, in a cover like ``cover(model:title:prewarm:)``.
    @MainActor
    static func seerrCover(model: AppModel, hit: SeerrHit) -> some View {
        NavigationStack {
            SeerrDetailView(model: model, hit: hit)
                .targetPlace(model: model)
                #if DEBUG || DEVLOG
                .onAppear { TurnReport.lockLine("Seerr-Titel offen") }
                .onDisappear { TurnReport.lockLine("Seerr-Titel zu") }
                #endif
        }
        .modifier(CoverFlows(model: model))
        .environment(\.titleOpener, nil)
        .environment(\.placeClose, nil)
        .environment(\.closeOverColumn, false)
        .swiftlyZoomDestination(id: "\(hit.art)-\(hit.id)")
    }

    /// **The series page for ``FirstOpenPrewarm``, with the cover's type made once.** The first open of a series page held
    /// one frame for 384-450 ms (warm 186-200): besides the page's own view types, the runtime demangled the opaque type of
    /// the cover's `NavigationStack { TitlePage.targetPlace }` (59 ms, first use only). The cover itself cannot be rendered
    /// off screen (`ImageRenderer` traps tearing down a NavigationStack's platform child), so its type metadata is only
    /// instantiated here; the core-less stand-in series is what gets rendered.
    @MainActor
    static func prewarmCover(model: AppModel) -> some View {
        let standIn = cover(model: model, title: Item(id: "prewarm", name: "", type: "Series"), prewarm: true)
        touchType(standIn)
        hostOnce(standIn)
        return SeriesDetailView(prewarmModel: model)
    }

    /// **The cover's stack, built once in a real host.** After the type prewarm the first open still held 286 ms, 110 of
    /// its 259 main-thread samples in first-use conformance scans; the largest share (38) was the stack's
    /// `NavigationDestinationResolver` casting each of the ten destination types of `targetPlace`, then the property
    /// caches of the cover's views (18). ImageRenderer cannot build a NavigationStack, so the stand-in cover is laid out
    /// once in a hosting controller inside the key window, fully transparent, without touches or accessibility, and
    /// removed in the same main-thread turn: nothing is drawn, the runtime's answers stay cached.
    @MainActor
    private static func hostOnce(_ view: some View) {
        guard let window = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene })
            .flatMap(\.windows).first(where: \.isKeyWindow) else { return }
        let host = UIHostingController(rootView: view)
        host.view.frame = window.bounds
        host.view.alpha = 0
        host.view.isUserInteractionEnabled = false
        host.view.accessibilityElementsHidden = true
        window.addSubview(host.view)
        host.view.layoutIfNeeded()
        host.view.removeFromSuperview()
    }

    /// Asks the runtime for `V`'s metadata (and its `View` witness), which resolves every opaque type inside it once.
    private static func touchType<V: View>(_ view: V) {
        _ = V.self
        _ = V.Body.self
    }
}
#endif
