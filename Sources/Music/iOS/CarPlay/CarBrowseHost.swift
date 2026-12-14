import CarPlay
import Observation
import SwiftlyMusicCore
import UIKit
import os

/// One list template of the car and what it shows: a tab (`isTab`) or a pushed folder. `node` changes when a paging
/// row is opened (the page replaces the rows in place, so paging never deepens the stack).
@MainActor
final class CarScreen {
    let template: CPListTemplate
    let isTab: Bool
    var node: String
    var shown: AutoListView?
    var shownNotice: String?
    /// The header (the core's notice) the sections carry now.
    var header: String?
    /// The rows now on the template, by node id, and their order.
    var items: [String: CPListItem] = [:]
    var nodes: [String: AutoNode] = [:]
    var order: [String] = []
    /// The cover address asked for per row, so a refresh does not ask again.
    var asked: [String: String] = [:]

    init(node: String, title: String, isTab: Bool) {
        self.node = node
        self.isTab = isTab
        template = CPListTemplate(title: title, sections: [])
    }
}

/// **The CarPlay host of the shared browse tree.** The core (`AutoBrowseVm`) owns tabs, lists, paging, texts and the
/// play actions; this class only draws them as `CPTabBarTemplate` / `CPListTemplate` and sends intents back. It tells
/// the core what the car can show (rows, tabs, cover size) before the first list opens, and gives every list state
/// (loading, ready, empty, offline, error) its own look.
@MainActor
final class CarBrowseHost: NSObject {
    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "carplay")

    /// CarPlay allows five templates in the stack for audio apps; one place stays free for Now Playing.
    private static let maxDepth = 5

    /// `nil` only in the DEBUG headless proof: the templates are built and logged, nothing is sent to a car.
    private let interface: CPInterfaceController?
    private let player: PlayerModel
    private let vm: AutoBrowseVm
    private let artwork = CarArtwork()

    private var tabBar: CPTabBarTemplate?
    private var tabs: [CarScreen] = []
    private var pushed: [CarScreen] = []
    private var root: AutoRoot?
    private var limits = AutoLimits(maxTabs: 4, maxItems: 12, artworkPx: 200)
    private var task: Task<Void, Never>?
    private var alive = false
    private var shownTrack: String??
    private var shownOnline: Bool?
    private var nowPlayingReady = false
    /// The tab on screen (the tab bar tells it on every selection).
    private var selectedTab = 0

    init(interface: CPInterfaceController?) {
        self.interface = interface
        // The core and its loops exist even when the phone's window never came up (the car started the app).
        AppCore.shared.startLoops()
        let core = AppCore.shared
        guard let player = core.session.player else { preconditionFailure("the player exists with the core") }
        self.player = player
        vm = core.raw.autoBrowseVm(
            locale: Locale.current.language.languageCode?.identifier ?? "en", player: player.vm)
        super.init()
    }

    // MARK: Life

    func start() {
        alive = true
        interface?.delegate = self
        // The whole app is dark; the car's templates follow.
        interface?.prefersDarkUserInterfaceStyle = true
        artwork.scale = max(interface?.carTraitCollection.displayScale ?? 3, 1)

        // What this car can show, read at run time: never a fixed number.
        let image = CPListItem.maximumImageSize
        limits = AutoLimits(
            maxTabs: UInt32(clamping: CPTabBarTemplate.maximumTabCount),
            maxItems: UInt32(clamping: CPListTemplate.maximumItemCount),
            artworkPx: UInt32(max(image.width, image.height) * artwork.scale))
        Self.log.notice(
            "carplay: limits tabs=\(self.limits.maxTabs) items=\(self.limits.maxItems) sections=\(CPListTemplate.maximumSectionCount) image=\(Int(image.width))x\(Int(image.height))pt scale=\(self.artwork.scale) px=\(self.limits.artworkPx)"
        )
        print("[carplay] limits tabs=\(limits.maxTabs) items=\(limits.maxItems) sections=\(CPListTemplate.maximumSectionCount) px=\(limits.artworkPx)")
        vm.send(intent: .setLimits(limits: limits))
        syncHostState()

        let root = vm.root()
        self.root = root
        let tabBar = makeTabBar(root)
        self.tabBar = tabBar
        interface?.setRootTemplate(tabBar, animated: false) { ok, error in
            Self.log.notice("carplay: root template set ok=\(ok) error=\(String(describing: error), privacy: .public)")
            print("[carplay] root set ok=\(ok) error=\(String(describing: error))")
        }
        setUpNowPlaying()
        followPlayer()
        task = Task { [weak self] in await self?.followTree() }
        #if DEBUG
        if let script = UserDefaults.standard.string(forKey: "MusicCarProof") {
            Task { [weak self] in await self?.runProof(script) }
        }
        #endif
    }

    func stop() {
        alive = false
        task?.cancel()
        task = nil
        tabBar = nil
        tabs = []
        pushed = []
    }

    // MARK: Tabs

    private func makeTabBar(_ root: AutoRoot) -> CPTabBarTemplate {
        let screens = tabScreens(root)
        tabs = screens
        let bar = CPTabBarTemplate(templates: screens.isEmpty ? [placeholder()] : screens.map(\.template))
        bar.delegate = self
        if let first = screens.first { open(first) }
        Self.log.notice("carplay: tabs \(screens.map(\.node).joined(separator: ","), privacy: .public)")
        print("[carplay] tabs \(screens.map(\.node))")
        return bar
    }

    /// A tab that is gone from the root is dropped, the ones that stay keep their screen (and their rows).
    private func tabScreens(_ root: AutoRoot) -> [CarScreen] {
        root.tabs.prefix(max(CPTabBarTemplate.maximumTabCount, 1)).map { tab in
            let screen = tabs.first { $0.node == tab.id } ?? CarScreen(node: tab.id, title: tab.title, isTab: true)
            screen.template.tabTitle = tab.title
            screen.template.tabImage = CarArtwork.icon(Self.symbol(of: tab.icon), template: true) ?? UIImage()
            return screen
        }
    }

    private static func symbol(of icon: AutoTabIcon) -> String {
        switch icon {
        case .start: "house"
        case .library: "books.vertical"
        case .downloaded: "arrow.down.circle"
        }
    }

    /// Only for a core that sends no tab (never seen); a tab bar must not be empty.
    private func placeholder() -> CPListTemplate {
        let template = CPListTemplate(title: "", sections: [])
        template.tabImage = UIImage()
        if #available(iOS 18.4, *) { template.showsSpinnerWhileEmpty = true }
        return template
    }

    // MARK: The core's changes

    private func followTree() async {
        var seen = vm.version()
        while !Task.isCancelled {
            guard let change = try? await vm.changed(seen: seen) else { break }
            seen = change.version
            guard alive else { break }
            refresh()
        }
    }

    /// Draws everything that shows: the tabs when the root changed, then every live list.
    private func refresh() {
        let current = vm.root()
        if current != root {
            let ids = current.tabs.map(\.id)
            let changedTabs = ids != (root?.tabs.map(\.id) ?? [])
            root = current
            if changedTabs, let tabBar {
                let screens = tabScreens(current)
                tabs = screens
                tabBar.updateTemplates(screens.isEmpty ? [placeholder()] : screens.map(\.template))
                if let first = screens.first { open(first) }
                Self.log.notice("carplay: tabs changed to \(ids.joined(separator: ","), privacy: .public)")
            } else {
                for tab in tabs { tab.shownNotice = nil }
                tabs.forEach { tab in tab.template.tabTitle = current.tabs.first { $0.id == tab.node }?.title ?? tab.template.tabTitle }
            }
        }
        for screen in tabs + pushed { render(screen) }
    }

    private func open(_ screen: CarScreen) {
        vm.send(intent: .open(node: screen.node))
        render(screen)
    }

    // MARK: Drawing one list

    private func render(_ screen: CarScreen) {
        let view = vm.list(node: screen.node)
        let notice = screen.isTab ? root?.notice : nil
        guard view != screen.shown || notice != screen.shownNotice else { return }
        screen.shown = view
        screen.shownNotice = notice
        let template = screen.template
        switch view.state {
        case .loading:
            frame(template, title: nil, text: nil, spinner: true)
            rows(screen, [], header: nil)
        case .ready(let nodes, let page, let deviceOnly):
            frame(template, title: nil, text: nil, spinner: false)
            readyRows(screen, nodes: nodes, header: notice)
            Self.log.notice(
                "carplay: list \(view.node, privacy: .public) ready rows=\(nodes.count) page=\(page) deviceOnly=\(deviceOnly)")
            print("[carplay] list \(view.node) '\(view.title)' ready rows=\(nodes.count) page=\(page) first=\(nodes.first?.title ?? "-")")
        case .empty(let title, let text):
            frame(template, title: title, text: text, spinner: false)
            rows(screen, [], header: nil)
            print("[carplay] list \(view.node) empty '\(title)'")
        case .offline(let title, let text, let retry):
            frame(template, title: nil, text: nil, spinner: false)
            rows(screen, [message(title, text), retryRow(screen, retry)], header: notice)
            print("[carplay] list \(view.node) offline '\(title)'")
        case .error(let text, let retry):
            frame(template, title: nil, text: nil, spinner: false)
            rows(screen, [message(text, nil), retryRow(screen, retry)], header: notice)
            print("[carplay] list \(view.node) error '\(text)'")
        }
    }

    /// The empty view of the template: texts from the core, a spinner while loading.
    private func frame(_ template: CPListTemplate, title: String?, text: String?, spinner: Bool) {
        template.emptyViewTitleVariants = title.map { [$0] } ?? []
        template.emptyViewSubtitleVariants = (text?.isEmpty == false) ? [text ?? ""] : []
        if #available(iOS 18.4, *) { template.showsSpinnerWhileEmpty = spinner }
    }

    private func rows(_ screen: CarScreen, _ items: [CPListItem], header: String?) {
        screen.items = [:]
        screen.nodes = [:]
        screen.order = []
        screen.asked = [:]
        apply(screen, items, header: header)
    }

    private func apply(_ screen: CarScreen, _ items: [CPListItem], header: String?) {
        screen.header = header
        guard !items.isEmpty else { screen.template.updateSections([]); return }
        let section = header.map { CPListSection(items: items, header: $0, sectionIndexTitle: nil) } ?? CPListSection(items: items)
        screen.template.updateSections([section])
    }

    /// The rows of a ready list. Rows that stay (same node id, same order) are updated in place, so a playing marker
    /// moving does not rebuild the list or reload the covers.
    private func readyRows(_ screen: CarScreen, nodes: [AutoNode], header: String?) {
        let capped = Array(nodes.prefix(max(Int(CPListTemplate.maximumItemCount), 1)))
        let ids = capped.map(\.id)
        let sameRows = ids == screen.order && header == screen.header && !screen.items.isEmpty
        screen.nodes = Dictionary(capped.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        var built: [CPListItem] = []
        for node in capped {
            let item = screen.items[node.id] ?? CPListItem(text: node.title, detailText: node.subtitle)
            if screen.items[node.id] == nil { screen.items[node.id] = item }
            if item.text != node.title { item.setText(node.title) }
            if item.detailText != node.subtitle { item.setDetailText(node.subtitle) }
            item.accessoryType = node.kind == .folder ? .disclosureIndicator : .none
            item.isExplicitContent = node.explicit
            item.isPlaying = node.playing
            item.playingIndicatorLocation = .trailing
            let id = node.id
            item.handler = { [weak self, weak screen] _, completion in
                Task { @MainActor in
                    if let self, let screen { self.select(id, in: screen) }
                }
                completion()
            }
            setImage(item, for: node, in: screen)
            built.append(item)
        }
        screen.items = screen.items.filter { screen.nodes[$0.key] != nil }
        screen.order = ids
        if !sameRows { apply(screen, built, header: header) }
    }

    private func setImage(_ item: CPListItem, for node: AutoNode, in screen: CarScreen) {
        switch node.kind {
        case .shuffle: item.setImage(CarArtwork.icon("shuffle", template: false))
        case .pageBack: item.setImage(CarArtwork.icon("chevron.left", template: false))
        case .pageNext: item.setImage(CarArtwork.icon("chevron.right", template: false))
        case .folder, .song:
            guard let address = node.artworkUrl else { return }
            if let hit = artwork.cached(address) { item.setImage(hit); return }
            guard screen.asked[node.id] != address else { return }
            screen.asked[node.id] = address
            let px = Int(limits.artworkPx)
            Task { [weak self, weak item, weak screen] in
                guard let picture = await self?.artwork.load(address, px: px), let item, let screen,
                      screen.nodes[node.id]?.artworkUrl == address else { return }
                item.setImage(picture)
            }
        }
    }

    /// A line without an action (the title and text of an offline or failed list).
    private func message(_ title: String, _ text: String?) -> CPListItem {
        let item = CPListItem(text: title, detailText: (text?.isEmpty == false) ? text : nil)
        item.isEnabled = false
        return item
    }

    /// "Erneut versuchen" (the core's text): asks the core to load the list again.
    private func retryRow(_ screen: CarScreen, _ label: String) -> CPListItem {
        let item = CPListItem(text: label, detailText: nil)
        item.setImage(CarArtwork.icon("arrow.clockwise", template: false))
        item.handler = { [weak self, weak screen] _, completion in
            Task { @MainActor in
                guard let self, let screen else { return }
                Self.log.notice("carplay: retry \(screen.node, privacy: .public)")
                self.vm.send(intent: .retry(node: screen.node))
                self.render(screen)
            }
            completion()
        }
        return item
    }

    // MARK: Selecting

    private func select(_ id: String, in screen: CarScreen) {
        guard let node = screen.nodes[id] else { return }
        switch node.kind {
        case .song, .shuffle:
            play(node)
        case .pageBack, .pageNext:
            // The page replaces the rows in place; the template keeps its place in the stack.
            Self.log.notice("carplay: page \(node.id, privacy: .public)")
            screen.node = node.id
            screen.shown = nil
            open(screen)
        case .folder:
            let depth = interface?.templates.count ?? (1 + pushed.count)
            guard depth < Self.maxDepth - 1 else {
                // No room for another list (and Now Playing): play it instead of opening it.
                Self.log.notice("carplay: stack full at \(depth), folder \(node.id, privacy: .public)")
                if node.playable { play(node) }
                return
            }
            let child = CarScreen(node: node.id, title: node.title, isTab: false)
            pushed.append(child)
            open(child)
            Self.log.notice("carplay: open \(node.id, privacy: .public)")
            interface?.pushTemplate(child.template, animated: true) { _, _ in }
        }
    }

    private func play(_ node: AutoNode) {
        Self.log.notice("carplay: play \(node.id, privacy: .public) \(node.title, privacy: .public)")
        print("[carplay] play node=\(node.id) title='\(node.title)'")
        vm.send(intent: .play(node: node.id))
        showNowPlaying()
    }

    private func showNowPlaying() {
        let shared = CPNowPlayingTemplate.shared
        guard let interface else { print("[carplay] now playing template would show here (headless)"); return }
        guard !interface.templates.contains(where: { $0 === shared }) else { return }
        interface.pushTemplate(shared, animated: true) { ok, error in
            Self.log.notice("carplay: now playing pushed ok=\(ok) error=\(String(describing: error), privacy: .public)")
        }
    }

    // MARK: Now Playing and the phone's state

    /// The shared Now Playing template reads the system's now-playing info (`NowPlayingHost`); only its buttons are
    /// ours. Shuffle and repeat show the state the remote commands report.
    private func setUpNowPlaying() {
        guard !nowPlayingReady else { return }
        nowPlayingReady = true
        let player = self.player
        let shuffle = CPNowPlayingShuffleButton { _ in
            Task { @MainActor in player.setShuffle(!player.now.shuffle) }
        }
        let repeatButton = CPNowPlayingRepeatButton { _ in
            Task { @MainActor in player.cycleRepeat() }
        }
        let favourite = CPNowPlayingAddToLibraryButton { _ in
            Task { @MainActor in player.toggleFavourite() }
        }
        CPNowPlayingTemplate.shared.updateNowPlayingButtons([shuffle, repeatButton, favourite])
    }

    /// Re-runs `syncHostState` whenever the player's state or the network changes.
    private func followPlayer() {
        withObservationTracking {
            syncHostState()
        } onChange: { [weak self] in
            Task { @MainActor in
                guard let self, self.alive else { return }
                self.followPlayer()
            }
        }
    }

    /// The playing marker and the network state go to the core; a network change makes the core forget its lists, so
    /// what shows is opened again.
    private func syncHostState() {
        let track = player.now.trackId
        if shownTrack != .some(track) {
            shownTrack = .some(track)
            vm.send(intent: .setPlaying(trackId: track, collection: nil))
        }
        let online = AppCore.shared.session.online
        if shownOnline != online {
            let first = shownOnline == nil
            shownOnline = online
            vm.send(intent: .setOnline(online: online))
            if !first {
                Self.log.notice("carplay: network online=\(online)")
                if let first = tabs.first { open(first) }
                for screen in tabs.dropFirst() + pushed { vm.send(intent: .open(node: screen.node)) }
            }
        }
    }
}

extension CarBrowseHost: CPTabBarTemplateDelegate {
    nonisolated func tabBarTemplate(_ tabBarTemplate: CPTabBarTemplate, didSelect selectedTemplate: CPTemplate) {
        MainActor.assumeIsolated {
            guard let screen = tabs.first(where: { $0.template === selectedTemplate }) else { return }
            Self.log.notice("carplay: tab \(screen.node, privacy: .public)")
            selectedTab = tabs.firstIndex { $0 === screen } ?? 0
            open(screen)
        }
    }
}

extension CarBrowseHost: CPInterfaceControllerDelegate {
    nonisolated func templateDidDisappear(_ aTemplate: CPTemplate, animated: Bool) {
        MainActor.assumeIsolated {
            // A list that left the stack stops being redrawn (one that only has another one on top stays).
            guard pushed.contains(where: { $0.template === aTemplate }) else { return }
            if let interface, !interface.templates.contains(where: { $0 === aTemplate }) {
                pushed.removeAll { $0.template === aTemplate }
            }
        }
    }
}

#if DEBUG
/// DEBUG only: a scripted drive of the car screen for the simulator proof (the CarPlay window takes no touch from a
/// script). `-MusicCarProof "tab:1;row:0;wait:4;row:0;row:1"`: `tab:N` selects tab N, `row:N` selects row N of the list
/// on top (a folder opens, a song or "Zufällig" plays), `wait:S` waits. Every step waits for the top list to be ready
/// and logs a `[carplay] proof SHOT <n>` line for the outside script to take the picture.
extension CarBrowseHost {
    /// `-MusicCarProofHeadless 1`: the simulator's CarPlay window cannot be switched on from a script (the I/O menu needs
    /// Accessibility rights), so the same host runs without a car: real `CPTabBarTemplate`/`CPListTemplate` objects are
    /// built from the core and logged, the scripted selections run, nothing is shown.
    private static var headless: CarBrowseHost?
    static func runHeadlessIfAsked() {
        guard UserDefaults.standard.string(forKey: "MusicCarProofHeadless") != nil, headless == nil else { return }
        let host = CarBrowseHost(interface: nil)
        headless = host
        host.start()
    }

    fileprivate func topScreen() -> CarScreen? {
        if let top = pushed.last { return top }
        return tabs.indices.contains(selectedTab) ? tabs[selectedTab] : tabs.first
    }

    fileprivate func runProof(_ script: String) async {
        var shot = 0
        func ready() async {
            for _ in 0 ..< 100 {
                if let top = topScreen(), case .ready = vm.list(node: top.node).state { return }
                try? await Task.sleep(for: .milliseconds(200))
            }
        }
        try? await Task.sleep(for: .seconds(4))
        for step in script.split(separator: ";").map(String.init) {
            let parts = step.split(separator: ":", maxSplits: 1).map(String.init)
            guard parts.count == 2 else { continue }
            switch parts[0] {
            case "tab":
                let index = Int(parts[1]) ?? 0
                if tabs.indices.contains(index) {
                    selectedTab = index
                    tabBar?.selectTemplate(at: index)
                    open(tabs[index])
                    print("[carplay] proof tab \(tabs[index].node)")
                }
            case "row":
                await ready()
                if let top = topScreen(), let id = top.order[safe: Int(parts[1]) ?? 0] {
                    print("[carplay] proof row \(id) of \(top.node)")
                    select(id, in: top)
                }
            case "wait":
                try? await Task.sleep(for: .seconds(Double(parts[1]) ?? 1))
            default:
                break
            }
            await ready()
            try? await Task.sleep(for: .milliseconds(1500))
            shot += 1
            print("[carplay] proof SHOT \(shot) after \(step)")
            try? await Task.sleep(for: .seconds(3))
        }
        print("[carplay] proof DONE")
    }
}

private extension Array {
    subscript(safe index: Int) -> Element? { indices.contains(index) ? self[index] : nil }
}
#endif
