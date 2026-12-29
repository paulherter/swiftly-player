import JellyfinKit
import SwiftUI
import SwiftlyDesign

// The iPad's window parts that the Mac uses unchanged: the search field
// with the profile picture at the top of a root page, and the bookmarks under the sidebar rows. Each platform says what a
// tap does (which section opens, which page the profile is); the look is one.

#if os(macOS)
extension EnvironmentValues {
    /// The Mac has one window with one page in front, not a stack of sections (iPad/tvOS set this per section): always active.
    var sectionActive: Bool { true }
}
#endif

/// **What is typed into a root page's top-bar field while the search page opens.** The field typed into keeps the keyboard and its
/// text until the search page's field really has the focus; every key until then (a deletion too) goes through here as the whole word.
@MainActor @Observable final class PadSearchHandoff {
    static let shared = PadSearchHandoff()
    /// The whole word so far.
    private(set) var term = ""
    /// The field that is typed into; `nil` when no word is on its way.
    private(set) var source: UUID?
    var running: Bool { source != nil }
    /// How many words have set out; the search page goes by it when it is in front already.
    private(set) var arrivals = 0

    func type(_ word: String, from field: UUID) { if source == nil { arrivals += 1 }; source = field; term = word }
    /// The search page's field has the keyboard (or never got it): the next key is its own.
    func end() { source = nil; term = "" }
}

/// **iPad (element-18): the search field and the profile at the top of every root page** (`SwiftlyTopSearch`), in place of the iPhone's header
/// targets (the sidebar holds the areas, so these two stand here). The field is the entry to the Search area; typing
/// happens there. Used by the page frame (`TabPage`) on iPad and above the root pages on the Mac.
struct PadTopSearch: View {
    let model: AppModel
    /// The search page's own live field; `nil` on the other root pages, where the field opens search on the first letter.
    var field: AnyView? = nil
    /// The search page's term when this bar *is* its live field (Mac: the field stays in the window's top row); `nil` on
    /// the other root pages, where the first letter opens search.
    var live: Binding<String>? = nil
    /// Raised to put the focus into the live field (⌘F, opening the search area).
    var focusTick = 0
    /// Return in the live field.
    var submit: () -> Void = {}
    /// iPad or Mac; a bar holding the live field is `.search` on both.
    var platform: SwiftlyTopSearchMode = .pad
    /// The way back at the row's start (iPad, Mac); `nil`: a row without one (the Duo's inner display).
    var lead: Lead? = nil
    /// What the page adds before the picture (share).
    var action: AnyView? = nil
    enum Lead {
        /// A root page: nothing behind it, the disc keeps the place.
        case rest
        case back(() -> Void)
    }
    /// Opens the search area; the typed letters wait in `PadSearchHandoff`.
    let openSearch: () -> Void
    let openProfile: () -> Void
    @FocusState private var focus: Bool
    @State private var typed = ""
    @State private var name = UUID()
    /// Where the picture stands, for the Mac's menu under it; a class, so a new place draws nothing anew.
    @State private var place = PicturePlace()
    private final class PicturePlace { var frame: CGRect = .zero }
    @Environment(\.sectionActive) private var sectionActive

    private var text: Binding<String> {
        if let live { return live }
        let front = sectionActive
        return Binding(get: { typed }, set: { new in
            // A field that loses the keyboard writes its text once more: that is no key.
            guard new != typed else { return }
            let handoff = PadSearchHandoff.shared
            if handoff.source == name {
                typed = new
                handoff.type(new, from: name)
            } else if front {
                typed = new
                guard !new.isEmpty else { return }
                handoff.type(new, from: name)
                openSearch()
            }
        })
    }

    private var mode: SwiftlyTopSearchMode { live != nil || field != nil ? .search : platform }

    var body: some View {
        if let lead {
            if let action {
                SwiftlyTopSearch(mode) { entry } picture: { picture(SwiftlyTopRow.height) } lead: { leading(lead) } action: { action }
            } else {
                SwiftlyTopSearch(mode) { entry } picture: { picture(SwiftlyTopRow.height) } lead: { leading(lead) }
            }
        } else {
            SwiftlyTopSearch(mode) { entry } picture: { picture(SwiftlyTopSearch<EmptyView, EmptyView>.avatarTopBar) }
        }
    }

    @ViewBuilder private func leading(_ lead: Lead) -> some View {
        switch lead {
        case .rest: SwiftlyTopBackRest()
        case .back(let back):
            // no-navbar-ok: a part of the page headers; the page that carries it hides the system's bar
            SwiftlyBackButton(topRow: back)
                // The row's place is fixed: a page opened from the sidebar's bookmarks has its way back too.
                .environment(\.swiftlyBackHidden, false)
        }
    }

    @ViewBuilder private var entry: some View {
            if let field {
                field
            } else {
                // A real field that stays on the page it stands on:
                // the first letter carries the text over to the search page, which takes the focus and goes on from there.
                SwiftlySearchField(.floating, text: text, placeholder: Text("Filme, Serien und Folgen"),
                                   clearLabel: Text("Eingabe löschen"),
                                   icon: Image(icon: "magnifyingglass", size: SwiftlyTokens.TypeScale.labelField.size),
                                   clearIcon: Image(icon: "xmark.circle.fill", size: SwiftlyTokens.TypeScale.labelField.size),
                                   focused: $focus)
                    .environment(\.swiftlyTypeface, .app)
                    .accessibilityLabel(Text("Suche"))
                    .onSubmit { submit() }
                    // The word has arrived: this field stands empty again behind the search page.
                    .onChange(of: PadSearchHandoff.shared.source) { before, now in if before == name, now != name { typed = "" } }
                    .onAppear {
                        guard let live else { return }
                        // The letters typed into the field of the page before.
                        if PadSearchHandoff.shared.running { live.wrappedValue = PadSearchHandoff.shared.term; PadSearchHandoff.shared.end() }
                        focus = true
                    }
                    .onChange(of: focusTick) { _, _ in if live != nil { focus = true } }
                    #if DEBUG && os(iOS)
                    .onAppear { if live == nil { LiveRun.typeTopSearch = { term in focus = true; text.wrappedValue = term } } }
                    // Proof hook: `-SwiftlyProofTopSearch <letters>` goes the Mac's search way through the real text fields, with
                    // no pointer or key on the screen: the top field of the page becomes first responder (the click), each
                    // letter is inserted as the keyboard would, and every text field in the window is written to the log.
                    // `-SwiftlyProofTopSearchEvery <ms>`: a fast typist, one letter every so many milliseconds.
                    .task {
                        let args = ProcessInfo.processInfo.arguments
                        guard live == nil, sectionActive, let at = args.firstIndex(of: "-SwiftlyProofTopSearch"), at + 1 < args.count else { return }
                        try? await Task.sleep(for: .seconds(7))
                        let every = args.firstIndex(of: "-SwiftlyProofTopSearchEvery").flatMap { args.indices.contains($0 + 1) ? Double(args[$0 + 1]) : nil }
                        await TopSearchProof.run(letters: args[at + 1], every: every)
                    }
                    // Proof hook: `-SwiftlyProofScroll 0,10,40,0` scrolls the page in front to those distances, one every
                    // `-SwiftlyProofScrollEvery` seconds (default 3), from 7 s after launch: no wheel or finger on the screen.
                    .task {
                        let args = ProcessInfo.processInfo.arguments
                        func number(_ name: String) -> Double? { args.firstIndex(of: name).flatMap { args.indices.contains($0 + 1) ? Double(args[$0 + 1]) : nil } }
                        // `-SwiftlyProofScrollRun <points>` (`-SwiftlyProofScrollSpeed <points per second>`, default 1500): runs the
                        // page down that far and back at a steady speed, frame by frame, and logs how many frames came late.
                        if live == nil, sectionActive, !TopSearchProof.scrolls, let far = number("-SwiftlyProofScrollRun") {
                            TopSearchProof.scrolls = true
                            try? await Task.sleep(for: .seconds(7))
                            ProofScrollRun.start(distance: far, speed: number("-SwiftlyProofScrollSpeed") ?? 1500)
                            return
                        }
                        guard live == nil, sectionActive, !TopSearchProof.scrolls, let at = args.firstIndex(of: "-SwiftlyProofScroll"), at + 1 < args.count else { return }
                        TopSearchProof.scrolls = true
                        let every = number("-SwiftlyProofScrollEvery") ?? 3
                        try? await Task.sleep(for: .seconds(7))
                        for step in args[at + 1].split(separator: ",").compactMap({ Double($0) }) {
                            TopSearchProof.scroll(to: step)
                            try? await Task.sleep(for: .seconds(every))
                        }
                    }
                    #endif
            }
    }

    /// The Mac draws the picture smaller than its place in the row.
    private func drawn(_ size: CGFloat) -> CGFloat {
        #if targetEnvironment(macCatalyst)
        min(size, SwiftlyTopRow.pictureMac)
        #else
        size
        #endif
    }

    private func picture(_ size: CGFloat) -> some View {
            Button {
                #if targetEnvironment(macCatalyst)
                MacProfileMenu.shared.toggle(from: place.frame)
                #else
                openProfile()
                #endif
            } label: {
                // As tall as the search field beside it, on the same centre line.
                ProfileCharacter(name: model.session?.userName ?? "?", image: model.userImageURL(), size: drawn(size))
                    // „Wer schaut?“ on the Mac: the picked circle flies here and is the one picture until it rests (as the
                    // phone's header, `HeaderTargets`).
                    .opacity(LaunchEntrance.shared.profileHeld ? 0 : 1)
                    .transaction(value: LaunchEntrance.shared.profileHeld) { $0.animation = nil }
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frame in
                        if sectionActive { LaunchEntrance.shared.headerProfile = frame }
                    }
                    .frame(width: size, height: size)
                    .contentShape(Rectangle())
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { place.frame = $0 }
            }
            .buttonStyle(Theme.PressButton())
            .accessibilityLabel(Text("Profil"))
    }
}

/// **The sidebar's bookmarks** (iPad element-18, the Mac the same): heading "Merkliste" opens the whole list, then the
/// newest titles as library rows with their covers.
/// Which sidebar bookmark's page is open (set by `MainView.openTitle`, cleared when that page is closed): its row stands marked.
@MainActor @Observable final class SidebarMark {
    static let shared = SidebarMark()
    var itemID: String?
}

struct SidebarBookmarks: View {
    let model: AppModel
    let openList: () -> Void
    /// What a tap on a bookmark does; it gets the cover's frame in the window, so the page can grow out of it.
    let openTitle: (Item, CGRect) -> Void

    @State private var bookmarks = WatchlistModel()
    @State private var coverFrames: [String: CGRect] = [:]

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button { openList() } label: {
                HStack {
                    Text("Merkliste").font(.appScaled(size: SwiftlyTokens.TypeScale.labelGroup.size, weight: .semibold))
                        .lineLimit(1).dynamicTypeSize(...DynamicTypeSize.accessibility1)  // the row keeps its height
                    Spacer(minLength: 0)
                    Image(icon: "chevron.right", size: Theme.chevronSize)
                        .flipsForRightToLeftLayoutDirection(true)
                }
                .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                .frame(height: SwiftlyTokens.Size.controlHeight)
                .contentShape(Rectangle())
            }
            // The same light surface under press and pointer as the bookmark rows below it.
            .buttonStyle(SwiftlyTabRowStyle(hover: true))
            .accessibilityIdentifier("sidebar-watchlist")
            .padding(.top, SwiftlyTokens.Spacing.md)
            // One quiet line, only once the server said the list is empty. Without an answer it would be untrue (F-402);
            // the page beside it already says that the server is away.
            if bookmarks.items.isEmpty && bookmarks.phase == .empty {
                Text("Noch nichts gemerkt")
                    .font(.app(size: SwiftlyTokens.TypeScale.labelGroup.size, weight: .regular))
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                    .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                    .padding(.top, SwiftlyTokens.Spacing.xs)
            }
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(bookmarks.items.prefix(12)) { item in
                        SwiftlyLibraryRow(title: item.name, line: Text(verbatim: line(for: item)), marked: SidebarMark.shared.itemID == item.id, look: .app, action: { openTitle(item, coverFrames[item.id] ?? .zero) }) {
                            NetworkImage(url: model.imageURL(for: item, maxHeight: 160, portrait: true), symbolText: item.coverSymbol)
                                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { coverFrames[item.id] = $0 }
                        }
                    }
                }
            }
            .scrollIndicators(.hidden)
            .pointerCalm()
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.sm)
        .task(id: "\(model.session?.accountKey ?? "")|\(model.accountSwitch)|\(model.listenRefresh)") { await bookmarks.load(model) }
        #if DEBUG
        .onChange(of: bookmarks.items.first?.id, initial: true) { _, _ in
            LiveRun.tapBookmark = { if let first = bookmarks.items.first { openTitle(first, coverFrames[first.id] ?? .zero) } }
        }
        #endif
    }

    private func line(for item: Item) -> String {
        let kind: String
        switch item.kind {
        case .series: kind = String(localized: "Serie")
        case .season: kind = String(localized: "Staffel")
        case .episode: kind = String(localized: "Folge")
        case .collection: kind = String(localized: "Sammlung")
        case .playlist: kind = String(localized: "Playlist")
        default: kind = String(localized: "Film")
        }
        return [kind, item.productionYear.map(String.init)].compactMap { $0 }.joined(separator: " · ")
    }
}

extension Item {
    /// The symbol where the cover is missing.
    var coverSymbol: String {
        switch kind {
        case .series, .season, .episode: "tv"
        default: "film"
        }
    }
}

#if DEBUG && os(iOS)
/// The proof run of `-SwiftlyProofTopSearch` (see `PadTopSearch`).
@MainActor enum TopSearchProof {
    static var scrolls = false
    /// Scrolls the page in front to `distance` points from its rest: the biggest vertical scroll view that is really drawn
    /// (pages kept behind the front one have scroll views too; they are hidden or clear somewhere up their chain).
    static func scroll(to distance: Double) {
        guard let best = front() else { NSLog("ProofScroll: no scroll view"); return }
        best.setContentOffset(CGPoint(x: best.contentOffset.x, y: -best.adjustedContentInset.top + distance), animated: false)
        NSLog("ProofScroll: %.0f pt, view %.0f x %.0f, content %.0f", distance, best.bounds.width, best.bounds.height, best.contentSize.height)
    }
    static func front() -> UIScrollView? {
        func drawn(_ view: UIView) -> Bool {
            var now: UIView? = view
            while let v = now { if v.isHidden || v.layer.opacity < 0.01 { return false }; now = v.superview }
            return true
        }
        var best: UIScrollView?
        func walk(_ view: UIView) {
            if let scroll = view as? UIScrollView, scroll.window != nil, scroll.contentSize.height > scroll.bounds.height + 1, drawn(scroll),
               scroll.bounds.width * scroll.bounds.height >= (best.map { $0.bounds.width * $0.bounds.height } ?? 0) { best = scroll }
            view.subviews.forEach(walk)
        }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes { scene.windows.forEach(walk) }
        return best
    }
    static func fields() -> [UITextField] {
        var found: [UITextField] = []
        func walk(_ view: UIView) {
            if let field = view as? UITextField { found.append(field) }
            view.subviews.forEach(walk)
        }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes { scene.windows.forEach(walk) }
        return found
    }

    /// A field counts as on screen when nothing above it hides it.
    static func shown(_ field: UITextField) -> Bool {
        var at: UIView? = field
        while let view = at { if view.isHidden || view.alpha < 0.05 { return false }; at = view.superview }
        return field.window != nil
    }

    static func report(_ tag: String) {
        for field in fields() {
            let middle = field.convert(CGPoint(x: field.bounds.midX, y: field.bounds.midY), to: nil)
            let hit = field.window?.hitTest(middle, with: nil)
            let onField = hit.map { $0 === field || $0.isDescendant(of: field) } ?? false
            NSLog("SearchProof %@: field text '%@' first %d shown %d frame %@ click lands on field %d (%@)", tag, field.text ?? "",
                  field.isFirstResponder ? 1 : 0, shown(field) ? 1 : 0, NSCoder.string(for: field.convert(field.bounds, to: nil).integral),
                  onField ? 1 : 0, hit.map { "\(type(of: $0))" } ?? "nothing")
        }
    }

    static func run(letters: String, every: Double? = nil) async {
        report("rest")
        guard let top = fields().first(where: shown) else { NSLog("SearchProof: no field"); return }
        NSLog("SearchProof: click into the top field -> %d", top.becomeFirstResponder() ? 1 : 0)
        try? await Task.sleep(for: .milliseconds(600))
        for (index, letter) in letters.enumerated() {
            // The letter goes to whichever field holds the keyboard now, as a key press would.
            let holder = fields().first(where: { $0.isFirstResponder })
            NSLog("SearchProof: key '%@' goes to %@", String(letter), holder.map { "field with '\($0.text ?? "")'" } ?? "no field")
            holder?.insertText(String(letter))
            if let every { try? await Task.sleep(for: .milliseconds(every)); continue }
            try? await Task.sleep(for: .seconds(index == 0 ? 2.5 : 1.2))
            report("after '\(letter)'")
        }
        if every != nil {
            try? await Task.sleep(for: .seconds(2.5))
            report("after all")
        }
        // A click into the field that is on screen now.
        if let field = fields().first(where: shown) {
            NSLog("SearchProof: click into the shown field -> %d", field.becomeFirstResponder() ? 1 : 0)
            try? await Task.sleep(for: .milliseconds(600))
            report("after click")
        }
    }
}
#endif

#if DEBUG && os(iOS)
/// Proof (`-SwiftlyProofScrollRun`): the front page runs down and back at a steady speed, one step per frame of the display
/// link, and the log says how many frames came later than one and a half frame times. Late frames here are the main
/// thread's (rows being built, pictures decoded, layout); the render server's own drops do not show in it.
@MainActor final class ProofScrollRun: NSObject {
    private static var now: ProofScrollRun?
    private let view: UIScrollView
    private let rest: CGFloat, distance: Double, speed: Double
    private var began: CFTimeInterval = 0, last: CFTimeInterval = 0
    private var frames = 0, late = 0, worst = 0.0, nominal = 0.0, lates: [Int] = []

    static func start(distance: Double, speed: Double) {
        guard let view = TopSearchProof.front() else { NSLog("ProofScrollRun: no scroll view"); return }
        let run = ProofScrollRun(view: view, distance: min(distance, Double(view.contentSize.height - view.bounds.height)), speed: max(speed, 1))
        now = run
        let link = CADisplayLink(target: run, selector: #selector(tick(_:)))
        link.add(to: .main, forMode: .common)
    }

    private init(view: UIScrollView, distance: Double, speed: Double) {
        self.view = view; self.distance = distance; self.speed = speed
        rest = view.contentOffset.y
    }

    @objc private func tick(_ link: CADisplayLink) {
        if began == 0 {
            began = link.timestamp; last = link.timestamp; nominal = (link.targetTimestamp - link.timestamp) * 1000
            return
        }
        let gap = (link.timestamp - last) * 1000
        last = link.timestamp
        frames += 1
        worst = max(worst, gap)
        if gap > nominal * 1.5 { late += 1; if lates.count < 16 { lates.append(Int(gap.rounded())) } }
        let time = link.targetTimestamp - began, way = distance / speed
        let at = time <= way ? time * speed : max(0, distance - (time - way) * speed)
        view.contentOffset.y = rest + at
        guard time >= way * 2 else { return }
        link.invalidate()
        NSLog("ProofScrollRun: %.0f pt down and back at %.0f pt/s, frame time %.1f ms, %d frames, %d late, worst %.0f ms, late ones %@",
              distance, speed, nominal, frames, late, worst, lates.map(String.init).joined(separator: " "))
        Self.now = nil
    }
}
#endif
