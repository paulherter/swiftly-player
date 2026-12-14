import Observation

/// **What the player menu views read.** The core builds every level of every sheet (`PlayerModel.menus`); this
/// adapter only keeps the open level (a stack) and hands presses to the core. No option list lives in Swift.
///
/// - `menus` is read by the views; it follows the player (transport, controls, tracks) by itself. When the group, the
///   subtitle look, the season list or the device list change, call `refresh()`.
/// - `open(_:)` shows a sheet at its first level (`.options`, `.tracks(tab:)`, `.episodes(tab:)`); `back()` goes up one
///   level; `level == nil` means no sheet.
/// - `press(_:)` sends any action of any row. Player actions run in the core. `.open` navigates here. The rest goes to
///   `perform`, the host's glue (settings, group, takeover, system); after `.selectSeason` the stack returns to the
///   episodes level.
@MainActor
@Observable
public final class PlayerMenusModel {
    public private(set) var path: [PlayerMenuLevel] = []
    private var revision = 0
    @ObservationIgnored private let player: PlayerModel
    @ObservationIgnored private let inputs: @MainActor () -> PlayerMenusInputs
    @ObservationIgnored private let perform: @MainActor (PlayerMenuAction) -> Void

    /// - Parameters:
    ///   - inputs: what only the host knows (group, look, seasons, device list, AirPlay); asked on every read.
    ///   - perform: carries out `.look`, `.techBadge`, `.leaveGroup`, `.lockScreen`, `.reportProblem`,
    ///     `.searchSubtitles`, `.selectSeason`, `.handoff`, `.airPlay`.
    public init(
        player: PlayerModel,
        inputs: @escaping @MainActor () -> PlayerMenusInputs,
        perform: @escaping @MainActor (PlayerMenuAction) -> Void
    ) {
        self.player = player
        self.inputs = inputs
        self.perform = perform
    }

    /// What the last read was built from, and its pages.
    private struct Built {
        let transport: PlayerTransport
        let controls: PlayerControls
        let tracks: PlayerTracks
        let inputs: PlayerMenusInputs
        let revision: Int
        let menus: PlayerMenus
    }
    @ObservationIgnored private var built: Built?

    /// Every level, built by the core from the player and the host's inputs.
    ///
    /// **Decoded once per state, not per read.** Every body pass of a menu view read this, and each read crossed into the core
    /// and decoded every page of every menu (10.12.: on each open and close, inside the frames that hitched). The pages
    /// only change with the player's parts, the host's inputs or `refresh()`; the transport's clock (position, the
    /// subtitle line on screen) moves several times a second and changes no menu, so it is left out of the key.
    public var menus: PlayerMenus {
        // Reading the parts registers this view with the player's changes.
        var transport = player.transport
        let (controls, tracks) = (player.controls, player.tracks)
        _ = revision
        transport.position = 0
        transport.subtitle = nil
        transport.leap = nil
        let inputs = inputs()
        if let built, built.revision == revision, built.inputs == inputs, built.controls == controls, built.tracks == tracks,
           built.transport == transport {
            return built.menus
        }
        let menus = player.menus(inputs)
        built = Built(transport: transport, controls: controls, tracks: tracks, inputs: inputs, revision: revision, menus: menus)
        return menus
    }

    /// The open level, `nil` when no sheet shows.
    public var level: PlayerMenuLevel? { path.last }
    public var canGoBack: Bool { path.count > 1 }

    /// A host input changed (group, look, seasons, devices): the views read `menus` again.
    public func refresh() { revision += 1 }

    public func open(_ level: PlayerMenuLevel) { path = [level] }
    public func back() { if path.count > 1 { path.removeLast() } }
    public func close() { path = [] }

    public func press(_ action: PlayerMenuAction) {
        // A press can change what the core shows (a choice, a look) before the player's parts report it.
        built = nil
        guard let rest = player.pressMenu(action) else { return }
        switch rest {
        case let .open(level):
            path.append(level)
        case .selectSeason:
            perform(rest)
            path = [.episodes(tab: .episodes)]
        default:
            perform(rest)
        }
    }
}
