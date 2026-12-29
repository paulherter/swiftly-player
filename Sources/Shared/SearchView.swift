import JellyfinKit
import SwiftlyDesign
import SwiftUI
#if os(iOS)
import SwiftlyDesign
#endif
#if canImport(SwiftlyCore)
import SwiftlyCore
#endif

/// **The height of the layer the floating search field stands in, with and without the keyboard.**
///
/// The page itself shrinks with the keyboard (a layer in it cannot reach under it), so the height without the keyboard has
/// to be remembered while it is out. It counts only as long as a keyboard is really out. It was the tallest height ever
/// seen: a page laid out once without its safe area (behind a title cover that opens and closes) was taller for a moment,
/// and from then on the difference passed for a keyboard, so the field lay on the tab bar until the next start.
struct FloatingFieldRoom: Equatable {
    /// The layer without the keyboard.
    private(set) var open: CGSize = .zero
    /// The layer now.
    private(set) var now: CGSize = .zero
    /// An on-screen keyboard is out or on its way in or out.
    var keyboardOut = false

    /// How far the keyboard reaches into the page (0 with a hardware keyboard or none).
    var reach: CGFloat { max(open.height - now.height, 0) }

    /// The layer has a new size. `onKeyboard` is what a field on the keyboard stands lower over its layer's end.
    mutating func laidOut(_ size: CGSize, onKeyboard: CGFloat) {
        if size.width == open.width {
            open.height = max(size.height, open.height)
        } else {
            // A new width (rotation, split view) with the keyboard up: the layer is already short and the keyboard's new
            // height is unknown. The reference adds just enough for the field to sit on the keyboard.
            open = CGSize(width: size.width, height: size.height + (keyboardOut && reach > 0 ? onKeyboard : 0))
        }
        now = size
    }

    /// Without a keyboard the layer as it stands is the whole layer.
    mutating func settle() {
        if !keyboardOut { open = now }
    }
}

/// Full-text search across movies, series and episodes.
struct SearchView: View {
    /// Space above the spinner while the first hits load.
    private static let spinnerTop: CGFloat = 96
    let model: AppModel
    /// The area is currently open. The tab persists after the first visit, so
    /// `onAppear` is not enough - the field would only get focus the very first time.
    var active: Bool = true

    init(model: AppModel, active: Bool = true) {
        self.model = model
        self.active = active
        _seerr = State(initialValue: SeerrSearchFlow(model: model))
        #if DEBUG
        // Gate cells: the page stands in one state without a server round trip (`SearchDebug`).
        if let gate = SearchDebug.gate {
            let typed = gate == "empty" ? "Qx" : "Ga"
            _word = State(initialValue: SearchWord(typed))
            _shown = State(initialValue: typed)
            if ["typing", "results", "offline"].contains(gate) { _hit = State(initialValue: SearchDebug.hits) }
            if gate == "error" { _disrupted = State(initialValue: true) }
            if gate == "loading" { _hunts = State(initialValue: true) }
        }
        #endif
    }

    /// **The field holds the typed text itself** (`SearchWord`), so a keystroke redraws the field and nothing else.
    /// The page draws `shown`, which follows after a short pause; tiles read the word only when tapped.
    @State private var word = SearchWord()
    @State private var shown = ""
    @State private var shownTask: Task<Void, Never>?
    private var term: String {
        get { word.text }
        nonmutating set { word.text = newValue }
    }
    private var termBinding: Binding<String> {
        let word = word
        return Binding(get: { word.text }, set: { word.text = $0 })
    }
    @State private var hit: [Item] = []
    @State private var hunts = false
    /// **The fetch failed - not "nothing found".**
    ///
    /// The two looked the same: `search` returned an empty list on every network
    /// error, and the page then said "Nothing on your server for this". That is a
    /// false statement, and the most expensive kind - it sends you to the server
    /// instead of the Wi-Fi.
    @State private var disrupted = false
    @State private var task: Task<Void, Never>?
    /// What Seerr knows and the own server does not have: rails, the merged block, offline. Own object,
    /// own task: if Seerr answers late or not at all, what the own server has still shows at once.
    @State private var seerr: SeerrSearchFlow
    @State private var seerrTask: Task<Void, Never>?
    /// The Seerr answer for the typed word is on its way.
    @State private var seerrPending = false
    #if os(iOS)
    /// Live TV channels join the results (decision 02.12.: Live TV has no search of its own).
    @State private var liveStore: LiveStore?
    #endif
    @FocusState private var inField: Bool

    /// **The page is in search state - header gone, field on top, exit on the right.**
    ///
    /// Separate from ``inField``, and that is the point: the keyboard closes on any
    /// tap into the void, the search state does not. Someone who typed something
    /// and dismisses the keyboard wants to look at the results - if the page
    /// rearranges again, everything under the thumb moves away. The way back is
    /// the exit on the right, and nothing else.
    @State private var searchMode = false
    /// A word was handed over from the top bar: the field's next focus puts the caret behind it (see the hand-over).
    @State private var caretToEnd = false
    @State private var accountSwitch = false

    /// **What was searched last - the last eight, newest first.**
    ///
    /// Remembered on submit, not on typing: someone typing "Ga", "Gam", "Game"
    /// searched once, not three times.
    ///
    /// **Per account** (`SearchHistory.key(account:)`): the kids profile saw the
    /// parent profile's searches after a switch. The old shared entry is assigned
    /// to the active account on first use.
    @State private var lastRaw = ""

    @Environment(\.wide) private var wide
    @Environment(\.windowButtons) private var windowButtons
    /// The second tap on the already open tab - see `MainView`.
    @Environment(\.tabStillTimes) private var anotherTime

    private var last: [String] { SearchHistory.list(lastRaw) }

    /// Narrow iPhone layout: the field floats at the bottom instead of sitting in the header (wide layouts keep the header field).
    private var floating: Bool {
        #if os(iOS)
        !wide
        #else
        false
        #endif
    }

    /// The keyboard is up (or the gate stands in for it): the bar steps aside and the field sits on the keyboard.
    private var raised: Bool {
        #if DEBUG
        if SearchDebug.gate == "typing" { return true }
        #endif
        return inField
    }

    /// The rules are in `SearchHistory`, the storage in `SearchHistoryStore` - the TV shows the same list.
    // CORE-GAP: `SearchModel.recents` / `pick` / `clearRecents` export the same history (same
    // `letzteSuchen.<account>` strings); the view still keeps its own copy for the TV, which shares it.
    private func historyLoad() {
        lastRaw = SearchHistoryStore.load(account: model.session?.accountKey)
    }

    private func historySet(_ new: String) {
        lastRaw = new
        SearchHistoryStore.save(new, account: model.session?.accountKey)
    }

    private func remember(_ word: String) {
        historySet(SearchHistory.remember(word, in: lastRaw))
    }

    /// The gate's "typing" cell has no keyboard in the simulator: the field is lifted by a keyboard's height instead.
    private var keyboardStandIn: CGFloat {
        #if DEBUG
        SearchDebug.gate == "typing" ? SearchDebug.keyboardHeight : 0
        #else
        0
        #endif
    }

    /// The field layer's height with and without the keyboard (`FloatingFieldRoom`).
    @State private var fieldRoom = FloatingFieldRoom()

    /// Room under the floating field in a layer `height` tall that stops at the keyboard: `float-gap` over the bar, or `sm`
    /// over the keyboard, whichever is higher - one continuous value of how far the keyboard reaches.
    private func fieldRest(height: CGFloat) -> CGFloat {
        #if DEBUG
        if SearchDebug.gate == "typing" { return SwiftlyTokens.Spacing.sm }
        #endif
        let keyboard = max(fieldRoom.open.height - height, 0)
        return max(Theme.stripHeight + SwiftlyTokens.Spacing.floatGap - keyboard, SwiftlyTokens.Spacing.sm)
    }

    /// Scroll clearance under the content: bar, gap, field, gap - so the last row is never behind the capsule
    /// nor in the bar's veil, which reaches past it.
    private var floatingClearance: CGFloat {
        #if os(iOS)
        max(Theme.stripHeight + SwiftlyTokens.Size.searchField + 2 * SwiftlyTokens.Spacing.floatGap, Theme.scrollRoom())
        #else
        0
        #endif
    }

    // MARK: Header

    /// **The field row of the search state** (A5). Title row, rest height, fade and motion belong to the frame
    /// (``TabPage`` with ``TabSearch``); the page brings only the field and its exit.
    private var fieldRow: some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            // iPad: the field stands in the top row beside the profile picture and spans it (element-18 „Suche“), in the
            // phone search's glass capsule.
            SearchEntry(text: termBinding, atTap: $inField,
                     submit: { remember(term) }, mode: wide ? .floating : .filled)
                .frame(maxWidth: .infinity, alignment: .leading)

            // **The exit sits next to the field, not inside it.** The clear button is
            // already in the field and clears only the word; this one closes the keyboard.
            // Two crosses next to each other would be two meanings in one glyph.
            // Wide as well as narrow: the exit belongs to the search state, not the
            // window size. Without it you could not leave search on iPad at all - there
            // is no swipe-back gesture there that would catch it when narrow.
            if searchMode {
                // The exit clears the page: word gone, keyboard closed, header back (see `SearchCloseEntry`).
                SearchCloseEntry {
                    term = ""
                    inField = false
                    searchMode = false
                }
            }

        }
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()

            GeometryReader { frameRect in
            // **The animation sits on the header, not on the column around the scroll view.**
            //
            // It sat on this whole column, and then the scroll view's safe-area inset (the
            // header's height) was animated too: when the title row went away the top
            // `contentInsets` dived from 194 to ~1 and sprang back to 142 in the last frame, while
            // the offset moved the other way (measured per frame). The inset layer of the scroll
            // view followed that curve, which matches the grey layer reported on the page: a layer
            // that runs down and vanishes at the end. Without an animation there the inset does not
            // dive; title, field and exit button still move because the animation hangs on the
            // header itself, and the header keeps its height so the inset does not change at all
            // (see `header`).
            VStack(spacing: 0) {
                // **A header on the search page after all.**
                //
                // There was none, and the reasoning was the search field: the page's only
                // control, wanting to go edge to edge; an icon next to it would turn a field
                // into a row with an appendage.
                //
                // The flaw is assuming the icon must sit **next to** the field. It now sits
                // above, in the same row as the page title - like Downloads and Library.
                //
                // **And in `BlurHeader`, not in its own row.** With its own spacing it
                // sat eight points lower than on the three other root pages; you see exactly
                // that when switching tabs. The component brings size, tracking and both
                // spacings - the same rule as everywhere: one role, one component.
                //
                // **The title exists wide and narrow, the header targets only narrow.** It
                // first existed only narrow - which made search on iPad what it had been on
                // iPhone before: the only root page without a title while Movies and Series
                // carry one. The header targets live wide in the sidebar, where they would
                // be a duplicate.
                TabPage(Text("Suche"), model: model,
                        search: floating ? nil : TabSearch(active: searchMode, typed: !shown.isEmpty, field: AnyView(fieldRow)),
                        bottom: floating ? floatingClearance : nil,
                        glowImage: hit.first.flatMap { model.gridTileImageURL($0) } ?? StartGlow.image) {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        // Below two letters nothing is asked, so nothing can be missing: the page stays what it was, as on the
                        // Apple TV, instead of saying "Nichts gefunden" after the first letter (F-407).
                        if !DisplayRules.searchTermFits(shown.trimmingCharacters(in: .whitespaces)) {
                            // **Connected to Seerr: its genres and rails, never "Zuletzt gesucht"** (decision 02.12.).
                            // Without Seerr (or while it is out of reach) the page is what it always was.
                            if model.seerr.connected, !seerr.unreachable || seerr.railsStand {
                                // Rails only, no genre chips.
                                if seerr.railsStand {
                                    SeerrDiscoverView(model: model, flow: seerr)
                                } else if seerr.ready, seerr.rails != nil { emptyHint }
                                else { SwiftlySpinner().frame(maxWidth: .infinity).padding(.top, Self.spinnerTop) }
                            } else if last.isEmpty { emptyHint } else { recent }
                        } else if hunts || (seerrPending && seerr.found == nil && seerr.ready) || (channelsWait && !disrupted), hit.isEmpty, !outsideShows {
                            // **No spinner.** While nothing is there yet, the grid stays in its shape;
                            // if results are already there, they stay instead of yielding to a spinner.
                            GridPlaceholder(
                                columns: Theme.columns(
                                    usableNow: frameRect.size.width - 2 * Theme.margin(wide: wide),
                                    wide: wide),
                                rails: 2)
                                .padding(.horizontal, Theme.margin(wide: wide))
                                .padding(.top, SwiftlyTokens.Spacing.md)
                                .transition(.opacity)
                        } else if disrupted, hit.isEmpty, !outsideShows {
                            // The same text as in the library, including the server address - one cause,
                            // one diagnosis.
                            SwiftlyStatusPage.serverDived(model, trouble: model.rustScreens.searchTrouble, retry: { searching(term) })
                                .padding(.top, SwiftlyTokens.Spacing.xl)
                        } else if hit.isEmpty, !outsideShows {
                            // **Both empty, not only the library.** The own server has nothing, and Seerr has
                            // nothing either (or is not connected): the one empty state says so.
                            //
                            // **No button.** "Search via Seerr" would be a dummy: Seerr runs along with every
                            // word, so both have been checked already. The exit is the list below.
                            // One state for every width: the status in one short line (Seerr's own "nothing there" line, or
                            // none), and the exit (Funde 2, #26).
                            SwiftlyStatusPage(symbol: "magnifyingglass",
                                        title: "Nichts gefunden",
                                        text: LocalizedStringKey(seerr.nothingLine ?? ""),
                                        quiet: (title: "Suche leeren", perform: { term = "" }))
                                .padding(.top, SwiftlyTokens.Spacing.xl)
                            if seerrOffline { offlineBox.padding(.top, SwiftlyTokens.Spacing.sm) }
                            if !last.isEmpty { recent }
                        } else {
                            // Grouped by kind, like Plex: in the list you read title and kind at a glance.
                            let usableNow = frameRect.size.width - 2 * Theme.margin(wide: wide)
                            let own = ownHeading
                            let outside = seerrTiles
                            // **No heading without Seerr.** Someone who connected nothing should not
                            // read "On your server" and wonder where the other block is. The heading
                            // only counts when something really stands below - otherwise it announces
                            // an empty block.
                            // **It hangs on the connection, not on the answer:** the own hits come first, and a heading that
                            // only arrives with Seerr's block would push them down under the reader's finger.
                            if own > 0, !outside.isEmpty || seerrOffline || model.seerr.connected {
                                blockTitle("Auf deinem Server", own)
                            }
                            group(Text("Serien"), row: "Serien", hit.filter { $0.type == "Series" },
                                   usableNow: usableNow)
                            group(Text("Filme"), row: "Filme", hit.filter { $0.type == "Movie" },
                                   usableNow: usableNow)
                            group(Text("Folgen"), row: "Folgen", hit.filter { $0.type == "Episode" },
                                   usableNow: usableNow)
                            group(Text("Weiteres"), row: "Weiteres", hit.filter {
                                !["Series", "Movie", "Episode"].contains($0.type ?? "")
                            }, usableNow: usableNow)
                            people(usableNow: usableNow)
                            group(Text(verbatim: seerrGroupTitle(.collections)), row: "collections", ownCollections, usableNow: usableNow)
                            channels
                            if !outside.isEmpty {
                                blockTitle(verbatim: seerr.found?.blockTitle ?? "", outside.count)
                                    .padding(.top, SwiftlyTokens.Spacing.sm)
                                seerrGrid(outside, usableNow: usableNow)
                            } else if seerrOffline {
                                blockTitle(verbatim: String(localized: "Noch nicht auf deinem Server"), 0)
                                    .padding(.top, SwiftlyTokens.Spacing.sm)
                                offlineBox
                            }
                        }
                    }
                }
                .scrollIndicators(.hidden)
                // When scrolling through results the keyboard closes, as in the forms (`RootView`).
                .scrollDismissesKeyboard(.interactively)
                // Tapping into the void closes the keyboard - otherwise you could not
                // leave the field at all.
                .simultaneousGesture(TapGesture().onEnded { inField = false })
                .accountSwitchFade(model: model, ready: true, change: $accountSwitch)
                }
            }
            }
            // Above the content, below everything else the page lays on - see `sectionBar()`.
            // The bar steps aside only for an on-screen keyboard: with a hardware keyboard nothing covers it and the field
            // stays on its gap above it. Aside, not hidden: its band still swallows touches while the keyboard rises and
            // falls, so a fast tap where a tab was cannot open a result underneath (`SwiftlyTabBarMode.aside`).
            .sectionBar(aside: floating && raised && (fieldRoom.reach > 0 || keyboardStandIn > 0))
            #if os(iOS)
            if floating {
                Color.clear
                    .onGeometryChange(for: CGSize.self, of: { $0.size }) { room in
                        fieldRoom.laidOut(room, onKeyboard: Theme.stripHeight + SwiftlyTokens.Spacing.floatGap - SwiftlyTokens.Spacing.sm)
                        // Shorter without a keyboard: checked after this turn, because the keyboard may announce itself in it.
                        if fieldRoom.reach > 0 { DispatchQueue.main.async { fieldRoom.settle() } }
                    }
                    .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in
                        fieldRoom.keyboardOut = true
                    }
                    .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidHideNotification)) { _ in
                        fieldRoom.keyboardOut = false
                        fieldRoom.settle()
                    }
                    .allowsHitTesting(false)
                // S4 / B10: the capsule keeps `float-gap` over the bar and rides on the keyboard when it is up.
                //
                // **One driver: the keyboard's safe area.** The bar gap was a second, own animation on `raised` while the
                // keyboard inset moved the layer on the system curve - two curves at once, the field wobbled. Now the room
                // under the field is read from the layer's own height in the same layout pass as the keyboard inset
                // (`fieldRest`), so the bar gap and the keyboard edge change inside the keyboard's own transaction, as one
                // continuous value of the keyboard's height.
                GeometryReader { room in
                    SwiftlySearchField(.floating, text: termBinding, placeholder: Text("Filme, Serien und Folgen"),
                                       clearLabel: Text("Eingabe löschen"),
                                       icon: Image(icon: "magnifyingglass", size: SwiftlyTokens.TypeScale.labelField.size),
                                       clearIcon: Image(icon: "xmark.circle.fill", size: SwiftlyTokens.TypeScale.labelField.size),
                                       focused: $inField, onSubmit: { remember(term) })
                        .environment(\.swiftlyTypeface, .app)
                        .padding(.horizontal, Theme.margin(wide: false))
                        .padding(.bottom, fieldRest(height: room.size.height) + keyboardStandIn)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                }
            }
            #endif
        }
        // **A swipe to the right only closes the keyboard.** Search is a tab of the bar, so no swipe leaves it.
        //
        // Simultaneous, not exclusive: with `.gesture` the list below wins and the
        // swipe never arrived. So the gesture may run along without taking anything
        // from scrolling - it only evaluates what came out in the end.
        .simultaneousGesture(
            DragGesture(minimumDistance: 18)
                .onEnded { gesture in
                    // A quick flick counts too: the farther of the finger's end and where it was heading.
                    guard max(gesture.translation.width, gesture.predictedEndTranslation.width) > 55,
                          abs(gesture.translation.height) < 55 else { return }
                    inField = false
                }
        )
        // **Swipe down closes the search** when nothing is typed (with a word the grid scrolls under the finger).
        .simultaneousGesture(
            DragGesture(minimumDistance: 40)
                .onEnded { gesture in
                    guard searchMode, term.isEmpty,
                          max(gesture.translation.height, gesture.predictedEndTranslation.height) > 90,
                          abs(gesture.translation.width) < gesture.translation.height / 2 else { return }
                    inField = false
                    searchMode = false
                }
        )
        // **The tab no longer opens the keyboard.**
        //
        // It opened by itself on entering the area - so you never landed on the search
        // page but always already in typing, and never saw what else the page offers.
        // Every other app on the device does it the other way: a tap takes you there,
        // you open the field yourself. On leaving, the keyboard still closes, otherwise
        // it would stay above the next area.
        .onChange(of: inField) { _, inside in if inside { searchMode = true } }

        // **On leaving only the keyboard closes, nothing else.**
        //
        // The search state survives the area change. Someone who checks where an
        // episode comes from at a hit and then goes back to Search wants to find their
        // search, not the empty page - otherwise you type the same word twice. It is
        // closed when you press the cross, and never otherwise.
        .onChange(of: active) { _, opened in
            if !opened { inField = false }
            #if os(iOS)
            // The channel search is the page's own: the Live tab shows its list again when this page is left.
            liveStore?.search(opened ? term : "")
            #endif
        }
        #if os(iOS)
        // iPad: the top bar's field is the way in, so arriving here means "type now"; one tap, not two. A task, not `onChange`: the page is built on its first visit, already active, so
        // a change never fired; and a beat later, since in the same update the page is still hidden and the focus dropped.
        // The arrivals too: a letter typed into the row of a page pushed on this area comes while the area is already in front.
        .task(id: "\(active)-\(PadSearchHandoff.shared.arrivals)") {
            guard active, wide else { return }
            // The letters typed into the top bar of the page before (`PadSearchHandoff`).
            let handoff = PadSearchHandoff.shared
            let handed = handoff.running
            if handed { takeOver(); caretToEnd = true }
            try? await Task.sleep(for: .milliseconds(120))
            if !Task.isCancelled { inField = true }
            guard handed else { return }
            // The field before keeps the keyboard until this one begins editing (below). Should the focus be dropped, it is asked for again,
            // and after a second the hand-over is over either way.
            for _ in 0..<8 where handoff.running && !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(120))
                guard handoff.running, !Task.isCancelled else { continue }
                // Asked for but not given: a value that is `true` already asks for nothing.
                if inField { inField = false; await Task.yield() }
                inField = true
            }
            if handoff.running { caretToEnd = false; handoff.end() }
        }
        // What is still typed into the field before while this page opens, deletions too.
        .modifier(FollowsTopSearch { if active, wide { takeOver() } })
        #endif
        // **The second tap on the tab closes an open search, else opens the field.** The first only brings you
        // here - see `tabStillTimes`.
        // A second tap closes the search when it is open, else it opens the field.
        .onChange(of: anotherTime) { _, _ in
            guard active else { return }
            if searchMode { term = ""; inField = false; searchMode = false } else { inField = true }
        }
        #if os(iOS)
        // **The handed-over word keeps its letters.** A field that takes the focus by itself selects its text on the Mac, so
        // the second letter replaced the first (measured: "Ha" arrived as "a"). Once after a hand-over the caret goes behind the word instead.
        .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidBeginEditingNotification)) { note in
            guard caretToEnd, active, let field = note.object as? UITextField else { return }
            caretToEnd = false
            // From here on this field gets the keys itself; the last one may not have been read yet.
            if PadSearchHandoff.shared.running { takeOver(); PadSearchHandoff.shared.end() }
            DispatchQueue.main.async {
                let end = field.endOfDocument
                field.selectedTextRange = field.textRange(from: end, to: end)
            }
        }
        #endif
        #if DEBUG
        // Proof hook: `-SwiftlyKeyboardCycle` opens and closes the keyboard twice, so a recording can measure the field's path.
        .task(id: active) {
            guard active, ProcessInfo.processInfo.arguments.contains("-SwiftlyKeyboardCycle") else { return }
            for _ in 0..<2 {
                try? await Task.sleep(for: .seconds(3))
                inField = true
                try? await Task.sleep(for: .seconds(3))
                inField = false
            }
        }
        // Proof hook: `-SwiftlyProofSearch <term>` (the Mac's flag) types that term once the page stands.
        .task(id: active) {
            let args = ProcessInfo.processInfo.arguments
            guard active, let at = args.firstIndex(of: "-SwiftlyProofSearch"), at + 1 < args.count else { return }
            try? await Task.sleep(for: .seconds(3))
            term = args[at + 1]
        }
        #endif
        // Hits and term belong to the previous account.
        .onChange(of: model.accountSwitch) { _, _ in
            task?.cancel()
            term = ""
            seerrTask?.cancel()
            hit = []
            seerr.reset()
            seerrPending = false
            disrupted = false
            hunts = false
            searchMode = false
            historyLoad()
        }
        .onAppear {
            word.onChange = { wordChanged($0) }
            historyLoad()
        }
        #if os(iOS)
        // Live TV for the "Sender" block: the same shared store the Live tab and Start use.
        .task(id: "\(model.session?.accountKey ?? "")|\(model.liveTvOn)") {
            guard model.liveTvOn else { liveStore?.stopObserving("search"); liveStore?.listInSight("search", false); liveStore = nil; return }
            liveStore = LiveStore.shared(app: model)
            liveStore?.startObserving("search"); liveStore?.open()
        }
        .onDisappear { liveStore?.stopObserving("search") }
        .showsChannelList("search", host: liveStore)
        #endif
        // The field's callback holds this page: drop it when the page goes, or a rebuilt search page keeps the old one alive.
        .onDisappear { word.onChange = nil }
        // The genres and rails of the empty page: read when the page opens and when Seerr is connected or removed. Its session counts too: the connection is set
        // a moment before the sign-in is checked, and a read made in between found no session and was never repeated.
        .task(id: "\(active)-\(model.seerr.connected)-\(model.seerr.carries)") {
            if active { await seerr.loadDiscover() }
        }
        // Watched/bookmark change on a detail page: the tile below should not show
        // the old state. The hits stay until the new ones are there.
        .catchUp(at: model.listenRefresh, front: active) {
            if !term.isEmpty { searching(term) }
        }
    }

    @ViewBuilder
    private func group(_ title: Text, row: String, _ entries: [Item],
                        usableNow: CGFloat) -> some View {
        if !entries.isEmpty {
            // 15 semibold is in the type scale, the raw call is not - and "Series" is
            // not a heading but the label of the tiles below. So list row and not
            // `Theme.group`: the capitals belong to the three blocks, not their parts.
            title
                .growing(Theme.rowTitleSize, .semibold)
                .foregroundStyle(Theme.font)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, Theme.cardGap - 10)
                .padding(.bottom, SwiftlyTokens.Spacing.md)

            // **One grid on every width** (the same part, the column count comes from the width): with Seerr two blocks
            // stand below each other, and a poster tells at a glance whether a title is there.
            // The search rule applies: no hit starts playback, each leads to its page.
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(),
                                                         spacing: Theme.tileSpacing),
                                     count: Theme.columns(usableNow: usableNow, wide: wide)),
                      // 20 as in Library, Watchlist and Genre.
                      alignment: .leading, spacing: Theme.gridRowGap) {
                ForEach(entries) { item in
                    TitleLink(item) {
                        SwiftlyTile(model: model, item: item, width: nil,
                                   inquiry: item.groupedHitInfo, titleOnSurface: true)
                    }
                    .buttonStyle(Theme.PressButton())
                    .swiftlyZoomSource(id: item.id, row: row)
                    // The usual way: open a hit. Only that fills "Recent searches", not just
                    // the Search key.
                    .simultaneousGesture(TapGesture().onEnded { remember(term) })
                    .tileMenu(item, model: model)
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.bottom, SwiftlyTokens.Spacing.railTitle)
        }
    }

    /// **The heading now also says how many.**
    ///
    /// Library and Watchlist carry a count on the right; it answers "am I through
    /// here?". Search lacked it - yet there it matters how much came at all, and
    /// for the second block incidentally how much Seerr has to offer.
    private func blockTitle(_ text: LocalizedStringKey, _ count: Int) -> some View {
        HStack(alignment: .firstTextBaseline) {
            category(text)
            Spacer(minLength: 8)
            if count > 0 { CountMark(count: count) }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.top, SwiftlyTokens.Spacing.lg)
        // 10 as under `Gruppentitel`: the size grew from 11 to 20, and 4 stuck
        // under a 20-size line.
        .padding(.bottom, SwiftlyTokens.Spacing.railTitle)
    }

    private func blockTitle(verbatim text: String, _ count: Int) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(verbatim: text)
                .font(Theme.rail)
                .tracking(Theme.lockRail)
                .foregroundStyle(Theme.font)
            Spacer(minLength: 8)
            if count > 0 { CountMark(count: count) }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.top, SwiftlyTokens.Spacing.lg)
        .padding(.bottom, SwiftlyTokens.Spacing.railTitle)
    }

    /// **The search heading - the same level as every group title.**
    ///
    /// It first used 13 semibold with 0.5 tracking, then 11 capitals from
    /// `Theme.group`. Both were a third version of the same heading: `Gruppentitel`
    /// has carried 20 semibold in sentence case since the rework, and a search
    /// heading has no other role than a settings heading. Tracking applies only to
    /// capitals anyway.
    ///
    /// **Still not the `Gruppentitel` component.** It brings its own page margin;
    /// the rows here already carry it, giving 36 instead of 18. And it stretches
    /// to full width - the count on the right would have no room. Size, weight,
    /// tracking and colour are reused, not the container.
    private func category(_ text: LocalizedStringKey) -> some View {
        Text(text)
            .font(Theme.rail)
            .tracking(Theme.lockRail)
            .foregroundStyle(Theme.font)
    }

    /// The tiles of titles the own server does not have, flat as the design draws them: the capsule says where
    /// each one stands, the line under the title says film or series.
    private func seerrGrid(_ cards: [SeerrCard], usableNow: CGFloat) -> some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(),
                                                     spacing: Theme.tileSpacing),
                                 count: Theme.columns(usableNow: usableNow, wide: wide)),
                  // 20: the same grid row spacing as everywhere else.
                  alignment: .leading, spacing: Theme.gridRowGap) {
            ForEach(cards) { card in
                SeerrTitleLink(card) { SwiftlyTile(card: card) }
                    .buttonStyle(Theme.PressButton())
                    .simultaneousGesture(TapGesture().onEnded { remember(term) })
            }
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.bottom, SwiftlyTokens.Spacing.railTitle)
    }

    // MARK: Seerr part of the results

    /// What the library found by TMDB id is not drawn twice among the Seerr tiles.
    private var knownTmdb: Set<String> { Set(hit.compactMap { $0.providerIds?["Tmdb"] }) }

    /// Titles from Seerr that the own server does not have (the flow decides, shared by every platform).
    private var seerrTiles: [SeerrCard] { seerr.tiles(known: knownTmdb) }

    /// People of the Seerr search that the own server has (they open the person's page).
    private var ownPeople: [(card: SeerrCard, person: Person)] { seerr.ownPeople }

    /// Collections of the Seerr search that the own server has.
    private var ownCollections: [Item] { seerr.ownCollections }

    /// How many entries stand in the own-server block (the number beside its heading).
    private var ownHeading: Int { hit.count + ownPeople.count + ownCollections.count }

    /// The page has something from Seerr to draw: tiles, a person or a collection the library has.
    private var seerrShows: Bool { seerr.shows(known: knownTmdb) }

    /// The Live TV channels the core found for the typed word, best match first: from every group, not only the one chosen on
    /// the Live tab (SP-178, a chosen group hid all other channels here).
    private var liveChannelRows: [LiveChannelRow] {
        #if os(iOS)
        guard let liveStore, !shown.isEmpty else { return [] }
        return liveStore.searchRows
        #else
        return []
        #endif
    }

    /// No channel is found so far, but they are still loading: the page waits instead of saying "Nichts gefunden".
    private var channelsWait: Bool {
        #if os(iOS)
        !shown.isEmpty && liveStore?.hits.waiting == true
        #else
        false
        #endif
    }

    /// Something that is not the library's own list: Seerr's part or a Live TV channel.
    private var outsideShows: Bool { seerrShows || !liveChannelRows.isEmpty }

    /// Seerr is connected but did not answer: the box, not an empty block.
    private var seerrOffline: Bool {
        #if DEBUG
        if SearchDebug.gate == "offline" { return true }
        #endif
        return seerr.offline
    }

    private func seerrGroupTitle(_ kind: SwiftlyCore.SearchGroupKind) -> String { seerr.groupTitle(kind) }

    /// **One calm box, one way out.** The library results above are fine, so the box says so; the button asks
    /// Seerr again for the same word.
    private var offlineBox: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            // X1/X4: a short state line, no explaining sentence.
            SwiftlyNotice(line: floating ? String(localized: "Seerr nicht erreichbar")
                                         : String(localized: "Seerr antwortet gerade nicht. Deine Bibliothek läuft normal."),
                          glyph: Image(icon: "wifi.slash", size: SwiftlyTokens.TypeScale.bodyDefault.size))
                .appParts()
            Button {
                retrySeerr()
            } label: {
                Text("Erneut versuchen")
            }
            .buttonStyle(.secondary())
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.bottom, SwiftlyTokens.Spacing.railTitle)
        .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
    }

    /// The people of the own library that Seerr found: round portraits, as in the cast.
    @ViewBuilder
    private func people(usableNow: CGFloat) -> some View {
        let list = ownPeople
        if !list.isEmpty {
            Text(seerrGroupTitle(.people))
                .growing(Theme.rowTitleSize, .semibold)
                .foregroundStyle(Theme.font)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, Theme.cardGap - 10)
                .padding(.bottom, SwiftlyTokens.Spacing.md)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 84, maximum: 110), spacing: SwiftlyTokens.Spacing.rowPadV)],
                      alignment: .leading, spacing: Theme.gridRowGap) {
                ForEach(list, id: \.card.id) { pair in
                    NavigationLink(value: PersonRoute(person: pair.person, origin: nil)) {
                        SwiftlyTile(person: pair.card.poster.flatMap { URL(string: $0) },
                                 name: pair.card.title, role: nil)
                    }
                    .buttonStyle(Theme.PressButton())
                    .simultaneousGesture(TapGesture().onEnded { remember(term) })
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
            .padding(.bottom, SwiftlyTokens.Spacing.railTitle)
        }
    }

    private func retrySeerr() {
        seerrTask?.cancel()
        let clean = term.trimmingCharacters(in: .whitespaces)
        seerrPending = true
        seerrTask = Task {
            await seerr.search(clean)
            guard !Task.isCancelled else { return }
            seerrPending = false
        }
    }

    /// **What was searched last.**
    ///
    /// The space under the field was empty and carried a sentence explaining what
    /// a search field is. Someone standing here a second time mostly searches the
    /// same again - and a tapped word is faster than ten keystrokes.
    ///
    /// Tapping fills the field, and it then searches by itself. It explicitly does
    /// **not** open the keyboard: someone choosing from the list wants the result,
    /// not to keep typing.
    ///
    /// **It also stands under the empty state.** That gets no button because there
    /// is nothing to press - so the exit must be elsewhere, and a word already
    /// searched once is the shortest.
    private var recent: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The same heading as the two result blocks - the `Gruppentitel` component would have been a second page margin
            // here, but the level is the same.
            RecentSearchesHeader(title: { category("Zuletzt gesucht") }, clear: { historySet("") })
                .padding(.horizontal, Theme.margin(wide: wide))

            ForEach(Array(last.enumerated()), id: \.offset) { spot, word in
                Button {
                    term = word
                    inField = false
                } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        Image(icon: "clock.arrow.circlepath")
                            .font(Theme.body)
                            .foregroundStyle(Theme.font)
                            .frame(width: SwiftlyPartsTheme.rowIconSize)
                            .accessibilityHidden(true)
                        Text(verbatim: word)
                            .growing(SwiftlyTokens.TypeScale.bodyDefault.size, .semibold)
                            .foregroundStyle(Theme.font)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                    // **`minHeight`, not `height`.** The same mistake as once with `Schalter`: a
                    // fixed height on a text line clips the text as soon as someone enlarges the
                    // system font. The measure stays the minimum.
                    .frame(minHeight: SwiftlyTokens.Size.controlHeight)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())

                if spot < last.count - 1 {
                    SeparatorLine().padding(.leading, Theme.separatorInset(wide: wide))
                }
            }
        }
        // The full width of the field above it on the iPad too (element-18 „Suche“: „Löschen“ at the field's right edge).
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// **Live TV channels found by the word**: a "Sender" block of the app's channel rows; a tap tunes the channel.
    @ViewBuilder
    private var channels: some View {
        #if os(iOS)
        if let liveStore, !liveChannelRows.isEmpty {
            Text("Sender")
                .growing(Theme.rowTitleSize, .semibold)
                .foregroundStyle(Theme.font)
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.top, SwiftlyTokens.Spacing.md)
                .padding(.bottom, SwiftlyTokens.Spacing.md)
                .accessibilityAddTraits(.isHeader)
            ForEach(liveChannelRows, id: \.channel.id) { row in
                Button { remember(term); liveStore.select(row.channel.id) } label: {
                    // The row is built for the narrow margin; on a wide page it moves in, so the number stands under the heading.
                    LivePortraitRow(row: row, store: liveStore)
                        .padding(.leading, Theme.margin(wide: wide) - Theme.margin(wide: false))
                }
                .buttonStyle(Theme.PressRow())
            }
        }
        #endif
    }

    /// **A notice, not an empty state - hence no emoji.**
    ///
    /// Nothing went wrong and nothing is empty: nobody has typed yet. A detective
    /// or popcorn would comment on a situation that does not exist. The brand rule:
    /// never, when nothing has been done yet.
    private var emptyHint: some View {
        VStack(spacing: SwiftlyTokens.Spacing.sm) {
            Image(icon: "magnifyingglass", size: SwiftlyPending.emptyGlyph)
                // Used to be 34 in `.light`. That weight no longer exists - three weights,
                // regular is the lightest. And 44 is the size at which `Leerzustand` sets its
                // glyph: two glyphs of the same role, one measure.
                .font(.app(size: SwiftlyPending.emptyGlyph))
                .foregroundStyle(Theme.font)
            Text("Filme, Serien und Folgen durchsuchen")
                .growing(SwiftlyTokens.TypeScale.bodyDefault.size)
                .foregroundStyle(Theme.fontQuiet)
                // A long translation or a large system font wraps: centred and off the screen edge.
                .multilineTextAlignment(.center)
                .padding(.horizontal, Theme.margin(wide: wide))
        }
        // **Centered under the field, not centered in the window.**
        //
        // It sat in the middle of the full width while the field above sat left in its
        // reading width - the hint floated next to what it refers to. Left-aligned
        // was then the other extreme: glyph and sentence stuck to the edge of an empty
        // window. Now it gets the same column as the field and sits in its middle; on the iPad the field spans the
        // top row, so that middle is the page's.
        .frame(maxWidth: .infinity, alignment: .center)
        .padding(.horizontal, wide ? Theme.margin(wide: true) : 0)
        .padding(.top, (SwiftlyTokens.Spacing.xl * 3))
    }


    #if os(iOS)
    /// The word as the top bar of the page before has it now. On the page's first visit this runs before `onAppear` (measured on the
    /// Mac: the callback was not set yet), so the word reached the field but not the page, which went on showing the empty search.
    private func takeOver() {
        word.onChange = { wordChanged($0) }
        term = PadSearchHandoff.shared.term
    }
    #endif

    /// A letter arrived. The first letter and the empty word take effect at once; letters inside a burst of typing
    /// wait 120 ms, so the page below the field is rebuilt once per pause, not once per keystroke.
    private func wordChanged(_ new: String) {
        shownTask?.cancel()
        if new.isEmpty || shown.isEmpty {
            apply(new)
            return
        }
        shownTask = Task {
            try? await Task.sleep(for: .milliseconds(120))
            guard !Task.isCancelled else { return }
            apply(new)
        }
    }

    private func apply(_ new: String) {
        shown = new
        searching(new)
    }

    /// With a delay so not every keystroke triggers a request.
    private func searching(_ term: String) {
        task?.cancel()
        seerrTask?.cancel()
        let clean = term.trimmingCharacters(in: .whitespaces)
        // The old word's Seerr answer leaves the page with the first keystroke, not after the typing pause.
        seerr.expect(clean)
        #if os(iOS)
        liveStore?.searchChannels(DisplayRules.searchTermFits(clean) ? clean : "")
        #endif
        // The threshold lives in the package so it is the same on all six versions -
        // it used to be typed individually everywhere.
        guard DisplayRules.searchTermFits(clean) else {
            hit = []
            seerr.reset()
            seerrPending = false
            // An earlier failure belongs to an earlier search.
            disrupted = false
            hunts = false
            return
        }
        hunts = true
        // **Side by side, not one after the other.** The own server is the reason anyone uses the app; it must
        // not wait for an extra. Seerr runs in its own task and joins the page when it answers.
        seerrPending = true
        seerrTask = Task {
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            await seerr.search(clean)
            guard !Task.isCancelled else { return }
            seerrPending = false
        }
        task = Task {
            #if canImport(SwiftlyCore)
            // The Rust core debounces and searches (`AppModel.coreServes`).
            if model.coreServes {
                if let rustHits = await model.searchRust(clean) {
                    guard !Task.isCancelled else { return }
                    disrupted = false
                    hit = ListRules.withoutDouble(rustHits)
                    hunts = false
                    return
                }
                guard !Task.isCancelled else { return }
                // The core is the only search of this session: its failure is the server out of reach.
                disrupted = true
                hunts = false
                return
            } else {
                // CORE-GAP: the debounce and `model.search` below still serve tvOS/macOS.
                try? await Task.sleep(for: .milliseconds(300))
            }
            #else
            try? await Task.sleep(for: .milliseconds(300))
            #endif
            guard !Task.isCancelled else { return }
            let result = await model.search(clean)
            guard !Task.isCancelled else { return }
            disrupted = result == nil
            // Duplicate IDs make a tap miss.
            hit = ListRules.withoutDouble(result ?? [])
            hunts = false
        }
    }
}

#if DEBUG
/// Set by `Tests/GatesIOS` before it renders a Search cell: typing (field on the keyboard), results, empty, error, offline.
/// `nil` outside the gate.
enum SearchDebug {
    nonisolated(unsafe) static var gate: String?
    static let keyboardHeight: CGFloat = 291
    nonisolated(unsafe) static var hits: [Item] = []
}
#endif

#if os(iOS)
/// Reads the word on its way from the top bar of another page in a place of its own, so a key redraws nothing of the search page.
private struct FollowsTopSearch: ViewModifier {
    let changed: () -> Void
    func body(content: Content) -> some View {
        content.onChange(of: PadSearchHandoff.shared.term) { if PadSearchHandoff.shared.running { changed() } }
    }
}
#endif

/// The text of the search field, held outside the page's state: only the field reads `text` while typing, so the
/// page is not rebuilt per letter. `onChange` tells the page.
@Observable
final class SearchWord {
    var text: String {
        didSet { if text != oldValue { onChange?(text) } }
    }
    @ObservationIgnored var onChange: ((String) -> Void)?

    init(_ text: String = "") { self.text = text }
}
