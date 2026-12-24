import Observation

/// The `@MainActor @Observable` adapter of `LiveChannelsVm` (the Live TV channel list). Same contract as
/// `LibraryModel`: run `observe()` from a `.task`; views read the parts and send intents. The core decides
/// the state (`view`), the groups, the rows, the search hits and every word of a row (`label`).
@MainActor
@Observable
public final class LiveChannelsModel {
    /// Which list state to draw: skeleton, rows, empty group, no channels, all hidden, stale, offline, failed.
    public private(set) var view: LiveListView
    public private(set) var groups: [LiveChannelGroup]
    public private(set) var activeGroup: String
    public private(set) var rows: [LiveChannelRow]
    public private(set) var onNow: [LiveOnNowCard]
    public private(set) var search: LiveSearchHits

    @ObservationIgnored private let vm: LiveChannelsVm
    @ObservationIgnored private let seen: UInt64
    /// Set by the owner: the core asked the host to start a tune, save a list or undo a favourite.
    @ObservationIgnored public var onEffect: (@MainActor (LiveChannelsEffect) -> Void)?

    public init(vm: LiveChannelsVm) {
        self.vm = vm
        self.seen = vm.version()
        self.view = vm.view()
        self.groups = vm.groups()
        self.activeGroup = vm.activeGroup()
        self.rows = []
        self.onNow = vm.onNow()
        self.search = vm.search()
        self.rows = readRows()
    }

    private func readRows() -> [LiveChannelRow] {
        let total = groups.first(where: { $0.id == activeGroup })?.count ?? UInt32(groups.map(\.count).max() ?? 0)
        guard total > 0 else { return [] }
        return vm.rows(start: 0, count: total)
    }

    /// The list opens (first appearance) and closes (the tab is left).
    public func open() { send(.open) }
    public func visible(_ on: Bool) { send(.visible(on: on)) }
    public func refresh() { send(.refresh) }
    public func selectGroup(_ id: String) { send(.group(id: id)) }
    public func toggleFavourite(_ channelId: String) { send(.toggleFavourite(channelId: channelId)) }
    public func hide(_ channelId: String, hidden: Bool) { send(.hide(channelId: channelId, hidden: hidden)) }
    public func setSearch(_ text: String) { send(.search(text: text)) }
    public func hiddenChannels() -> [LiveChannelCard] { vm.hiddenChannels() }
    public func channel(at row: UInt32) -> LiveChannelCard? { rows.indices.contains(Int(row)) ? rows[Int(row)].channel : nil }
    /// The channel the list should offer as "Weiter auf …".
    public func lastChannel() -> LiveChannelCard? { vm.lastChannel() }

    private func send(_ intent: LiveChannelsIntent) {
        vm.send(intent: intent)
        for effect in vm.takeEffects() { onEffect?(effect) }
    }

    public func observe() async {
        let vm = vm
        await observeChanges(from: seen, changed: { try await vm.changed(seen: $0) }) { change in
            for effect in vm.takeEffects() { onEffect?(effect) }
            view = vm.view()
            groups = vm.groups()
            activeGroup = vm.activeGroup()
            rows = readRows()
            onNow = vm.onNow()
            search = vm.search()
        }
    }
}
