import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

// **The player menus' model side**: which menu is open (`PlayerMenuSession`), what the host gives the core (`PlayerMenuHost`)
// and the conversion of the core's pages into `MenuLevelSpec`s (`PlayerMenuSpecs`). Shared by iPhone/iPad and Apple TV;
// the core builds every level, this file owns no list of options.

/// `folgen` is the episode box (episodes, or the chapters of a film): content the host draws, but it is a menu of this session like
/// the others, so one menu turns into it (and back) with the same box motion.
enum PlayerMenuKind: Hashable { case tracks, settings, seasons, handoff, folgen }

extension PlayerMenuSystem {
    /// The system this app runs on: the core offers only the player actions it can do.
    static var here: PlayerMenuSystem {
        #if os(tvOS)
        .appleTv
        #else
        .apple
        #endif
    }
}

/// What the host does for the menus; set by `PlayerOptionsLayer` on every draw.
struct PlayerMenuHost {
    var inputs: () -> PlayerMenusInputs = {
        PlayerMenusInputs(language: "de", techBadge: false, group: nil, look: SubtitleLook.standard.info, seasons: [],
                          shownSeason: nil, handoff: .devices(devices: []), system: .here)
    }
    var perform: (PlayerMenuAction) -> Void = { _ in }
    /// A quality choice: the screen files it and reloads at the position.
    var quality: (Int64?) -> Void = { _ in }
    var fill: (Bool) -> Void = { _ in }
    var picture: (PlayerPictureMode) -> Void = { _ in }
    /// After any player action: what the core asked of the screen (reload for a subtitle, a quality switch).
    var afterPlayerAction: () -> Void = {}
    /// The core's sleep deadline (ms since 1970) while a minutes timer runs; `nil` otherwise. tvOS leaves it unset.
    var sleepDeadlineMs: () -> Int64? = { nil }
    /// The small window (picture in picture), offered as the first row of the "Übergeben an …" box; `nil` where the
    /// screen has none or it is not possible right now.
    var openSmallWindow: (() -> Void)? = nil
}

/// Which menu is mounted and whether it is open. Closing keeps it mounted for the close motion (0.21 s of the sheet).
@Observable @MainActor
final class PlayerMenuSession {
    private(set) var kind: PlayerMenuKind?
    private(set) var isOpen = false
    /// Apple's own hand-over menu (a SwiftUI `Menu`, drawn by iOS) is open. It has no full-screen layer, so `isOpen` stays false
    /// for it; `holdsPlayback` is what the countdowns, the hide timer and the pinch ask.
    private(set) var systemOpen = false
    @ObservationIgnored private var systemOpenedAt = Date.distantPast
    let navigator = MenuNavigator()
    private(set) var model: PlayerMenusModel?
    /// The open tab of "Ton & Untertitel" and of "Zeit anpassen".
    var tab: PlayerMenuTrackTab = .subtitles
    /// The tab the episode box (`.folgen`) opened at: Folgen for a series, Kapitel for a film.
    private(set) var panelTab: PlayerMenuPanelTab = .episodes
    /// The session id of the device the title is being handed to.
    var handoffBusy: String?
    @ObservationIgnored var host = PlayerMenuHost()
    @ObservationIgnored private var player: PlayerModel?
    @ObservationIgnored private var levels: [String: PlayerMenuLevel] = [:]
    @ObservationIgnored private var closing: Task<Void, Never>?

    /// The film's picture has come: from here on an empty list of sound tracks means the film has none.
    var pictureShown: Bool { player?.transport.pictureShown ?? false }

    /// Something covers the picture: our menu or Apple's.
    var holdsPlayback: Bool { isOpen || systemOpen }

    /// The system menu was touched open (`true`) or is known to be gone (`false`). A touch on the player itself ends it, after
    /// half a second, so the touch that opened it does not.
    func systemMenu(open: Bool, fromPlayerTouch: Bool = false) {
        if open { systemOpenedAt = Date() }
        else if fromPlayerTouch, Date().timeIntervalSince(systemOpenedAt) < 0.5 { return }
        if systemOpen != open { systemOpen = open }
    }

    /// The model exists as soon as the player's core does (also for the season button of the episodes panel).
    func prepare(player new: PlayerModel?) {
        guard let new else { return }
        if player !== new {
            player = new
            model = PlayerMenusModel(player: new, inputs: { [unowned self] in self.host.inputs() },
                                     perform: { [unowned self] in self.host.perform($0) })
        }
    }

    func open(_ new: PlayerMenuKind, player: PlayerModel? = nil, panel: PlayerMenuPanelTab = .episodes) {
        closing?.cancel()
        prepare(player: player)
        // Another button while a box is open: the box moves to it and the content cross-fades (one tap, no close first).
        let switching = isOpen && kind != nil && kind != new
        let change = {
            if self.kind != new { self.navigator.reset(); self.levels = [:]; self.tab = .subtitles }
            self.panelTab = panel
            self.model?.open(Self.root(new, panel: panel))
            self.kind = new
            self.isOpen = true
        }
        if switching { withAnimation(SwiftlyMenuMotion.switch) { change() } } else { change() }
    }

    func close() {
        guard isOpen else { return }
        isOpen = false
        model?.close()
        closing = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(240))
            guard !Task.isCancelled, let self, !self.isOpen else { return }
            self.kind = nil
            self.navigator.reset()
            self.levels = [:]
        }
    }

    static func root(_ kind: PlayerMenuKind, panel: PlayerMenuPanelTab = .episodes) -> PlayerMenuLevel {
        switch kind {
        case .tracks: .tracks(tab: .subtitles)
        case .settings: .options
        case .seasons: .seasons
        case .handoff: .handoff
        case .folgen: .episodes(tab: panel)
        }
    }

    func level(_ id: String) -> PlayerMenuLevel? { levels[id] }

    func back() { navigator.pop(); model?.back() }

    /// A sheet's own step back inside its root (Apple TV's settings: from the choices back to their row). The screen's Back
    /// asks it first; `true` means the press was used.
    @ObservationIgnored var innerBack: (() -> Bool)?

    /// Every press of every row.
    func press(_ action: PlayerMenuAction) {
        guard let model else { return }
        switch action {
        case let .open(level):
            if case let .timeAdjust(tab: target) = level { tab = target }
            if case let .tracks(tab: target) = level { tab = target }
            let id = String(describing: level)
            levels[id] = level
            navigator.push(id)
            model.press(action)
        case let .player(intent):
            switch intent {
            case let .quality(limit): host.quality(limit)
            case let .fill(on): model.press(action); host.fill(on)
            case let .picture(mode): model.press(action); host.picture(mode)
            default: model.press(action)
            }
            host.afterPlayerAction()
        default:
            model.press(action)
        }
    }
}


// MARK: - Core page -> level data

/// A level's data and the core action behind each row id.
struct PlayerMenuBuilt {
    var spec: MenuLevelSpec
    var actions: [String: PlayerMenuAction] = [:]
}

/// Turns the core's pages into `MenuLevelSpec`s. Decides nothing: order, words and selection come from the core.
struct PlayerMenuSpecs {
    let menus: PlayerMenus
    let tab: PlayerMenuTrackTab
    /// "Problem melden" only for an account that may report.
    let canReport: Bool
    /// "Sperren" swallows touches: a device with a pointer and keys has nothing to lock.
    var canLock = true
    /// Live TV has no playback speed: the speed row and group are left out.
    var hidesSpeed = false
    /// The core's sleep deadline; with it the sleep page and the sleep row of the options list show "noch N Min.".
    var sleepDeadlineMs: Int64? = nil
    /// The host offers the small window: its row stands first in the hand-over box (id `pip`, handled by the layer).
    var smallWindow = false
    /// The player sheet (iPhone and iPad, frame A) lays the tracks and options levels out in columns and segment groups (v2);
    /// the boxes and Apple TV keep the lists.
    var sheet = false

    static let smallWindowID = "pip"

    func build(_ level: PlayerMenuLevel, isRoot: Bool) -> PlayerMenuBuilt {
        var out = PlayerMenuBuilt(spec: MenuLevelSpec(id: String(describing: level)))
        var n = 0
        func key(_ action: PlayerMenuAction) -> String { n += 1; let id = "a\(n)"; out.actions[id] = action; return id }
        func back(_ title: String) -> String? { isRoot ? nil : title }

        if sheet, isRoot {
            switch level {
            case .options:
                var extra: [String: PlayerMenuAction] = [:]
                out.spec.layout = optionsLayout(&extra, key)
                out.actions.merge(extra) { $1 }
                return out
            case .tracks:
                var extra: [String: PlayerMenuAction] = [:]
                out.spec.layout = tracksLayout(&extra, key)
                out.actions.merge(extra) { $1 }
                return out
            default: break
            }
        }
        switch level {
        case .options:
            // Design: Geschwindigkeit, Schlafzeit | Bild, Qualität | Gemeinsam schauen, divided by a line after Schlafzeit and Qualität.
            out.spec.rows = menus.options.rows.flatMap { row -> [MenuRowSpec] in
                if hidesSpeed, case .open(.speed) = row.action { return [] }
                let line: Bool = {
                    if case .open(let level) = row.action, level == .sleep || level == .quality { return true } else { return false }
                }()
                let made = MenuRowSpec.value(id: key(row.action), label: row.title.text, value: row.value.text)
                var rows = [made]
                if case .open(let level) = row.action, level == .sleep, let deadline = sleepDeadlineMs {
                    rows.append(.sleepRemaining(deadlineMs: deadline))
                }
                return line ? rows + [.divider] : rows
            }
            out.spec.footer = menus.options.footer.compactMap { row in
                if case .reportProblem = row.action, !canReport { return nil }
                if case .lockScreen = row.action, !canLock { return nil }
                let report: Bool = { if case .reportProblem = row.action { return true } else { return false } }()
                // The phone's footer says "Sperren" (design); the core's longer "Bildschirm sperren" is the row text of the big screens.
                let lock: Bool = { if case .lockScreen = row.action { return true } else { return false } }()
                return MenuFooterButton(id: key(row.action), label: lock ? String(localized: "Sperren") : row.title.text,
                                        symbol: report ? "exclamationmark.triangle" : "lock", quiet: report)
            }
        case .speed:
            out.spec.backTitle = back(menus.speed.title.text)
            out.spec.rows = menus.speed.choices.map { check($0, key) }
        case .picture:
            out.spec.backTitle = back(menus.picture.title.text)
            // One segment with the three choices (Original, Zoomen, Füllen); a pick is the core's own press of that choice.
            let choices = menus.picture.choices
            for (j, choice) in choices.enumerated() { out.actions["picture:\(j)"] = choice.action }
            out.spec.segments = MenuSegmentsSpec(
                items: choices.enumerated().map { MenuCapsule(id: "picture:\($0.offset)", label: $0.element.label.text) },
                selected: choices.firstIndex(where: \.selected).map { "picture:\($0)" } ?? "picture:0")
        case .sleep:
            let page = menus.sleep
            out.spec.backTitle = back(page.title.text)
            out.spec.rows = (sleepDeadlineMs.map { [MenuRowSpec.sleepRemaining(deadlineMs: $0)] } ?? []) + page.choices.map { check($0, key) } + [
                .capsules(id: "minutes", caption: page.minutesTitle.text, items: capsules(page.minutes, "minutes", &out),
                          selected: page.minutes.firstIndex(where: \.selected).map(String.init)),
            ]
        case .quality:
            let page = menus.quality
            out.spec.backTitle = back(page.title.text)
            if page.offered {
                out.spec.rows = [check(page.original, key),
                                 .capsules(id: "bitrate", caption: page.bitrateTitle.text, items: capsules(page.bitrates, "bitrate", &out),
                                           selected: page.bitrates.firstIndex(where: \.selected).map(String.init))]
            }
            out.spec.fixedRows = [.toggle(id: key(page.badgeAction), label: page.badgeTitle.text, isOn: page.badgeOn)]
        case .together:
            guard let page = menus.together else { break }
            out.spec.backTitle = back(page.groupName)
            out.spec.rows = page.members.map { .person(name: $0.name, status: $0.status.text) }
            out.spec.fixedRows = [.action(id: key(page.leave.action), label: page.leave.title.text,
                                          symbol: "rectangle.portrait.and.arrow.right", destructive: true)]
        case .tracks:
            let page = menus.tracks
            let subtitles = tab == .subtitles
            let tabPage = subtitles ? page.subtitles : page.audio
            out.spec.rows = tabPage.rows.map {
                .check(id: key($0.action), label: $0.labelIsKey ? PlayerMenuWords.key(key: $0.label).text : $0.label, selected: $0.selected)
            }
            // **The bar is up before the stream answers**, so this menu can open too: with no audio track known yet, a quiet
            // line says the rows are coming (the same spec rebuilds when the tracks arrive).
            if page.audio.rows.isEmpty { out.spec.rows.append(.hint(String(localized: "Spuren werden geladen …"))) }
            let items = page.tabs.map { MenuCapsule(id: Self.tabID($0), label: ($0 == .subtitles ? page.subtitles : page.audio).title.text) }
            var segments = MenuSegmentsSpec(items: items, selected: Self.tabID(tab))
            if subtitles, let search = page.subtitles.search { out.actions["search"] = search; segments.search = true }
            out.spec.segments = segments
            let time = subtitles ? page.subtitleTime : page.audioTime
            out.spec.fixedRows = [.value(id: key(time.action), label: time.title.text, value: time.value.text)]
            if subtitles {
                out.spec.fixedRows.append(.value(id: key(page.look.action), label: page.look.title.text, value: page.look.value.text))
            }
        case .subtitleLook:
            out.spec.backTitle = back(menus.look.title.text)
            out.spec.rows = menus.look.groups.enumerated().map { index, group in
                for (j, choice) in group.choices.enumerated() { out.actions["g\(index):\(j)"] = choice.action }
                return .capsules(id: "g\(index)", caption: group.title.text,
                                 items: group.choices.enumerated().map { MenuCapsule(id: "\($0.offset)", label: $0.element.label.text) },
                                 selected: group.choices.firstIndex(where: \.selected).map(String.init), compact: true)
            }
        case .timeAdjust:
            let page = menus.time
            out.spec.backTitle = back(page.title.text)
            let items = page.tabs.map { MenuCapsule(id: Self.tabID($0.tab), label: $0.title.text) }
            out.spec.segments = MenuSegmentsSpec(items: items, selected: Self.tabID(tab))
            if let t = page.tabs.first(where: { $0.tab == tab }) ?? page.tabs.first {
                out.actions["earlier"] = t.earlier.action
                out.actions["later"] = t.later.action
                if let reset = t.reset { out.actions["reset"] = reset.action }
                out.spec.step = MenuStepSpec(value: t.value, caption: t.meaning.text, earlierLabel: t.earlier.title.text,
                                             laterLabel: t.later.title.text, earlierMs: -1, laterMs: 1,
                                             resetLabel: t.reset?.title.text ?? "", canReset: t.reset != nil)
            }
        case .seasons, .episodes:
            let page = menus.episodes
            out.spec.backTitle = back(page.seasonsTitle.text)
            out.spec.rows = page.seasons.map { check($0, key) }
        case .handoff:
            let page = menus.handoff
            // The sheet's header already says "Übergeben an" (F-228); the box has no header of its own.
            out.spec.rows = sheet && isRoot ? [] : [.section(page.title.text)]
            if smallWindow {
                out.spec.rows.append(.device(id: Self.smallWindowID, name: String(localized: "Bild im Bild"), kind: "",
                                             loading: false, enabled: true, symbol: "pip.fill"))
            }
            // The AirPlay row does not depend on other devices: it stays in every state (loading, empty, list).
            func deviceRow(_ row: PlayerMenuDeviceRow) -> MenuRowSpec {
                let isAirPlay: Bool = { if case .airPlay = row.action { return true } else { return false } }()
                return .device(id: key(row.action), name: row.name, kind: row.detail ?? "", loading: row.busy,
                               enabled: row.enabled, symbol: isAirPlay ? "airplayvideo" : "tv")
            }
            switch page.state {
            case .list:
                out.spec.rows.append(contentsOf: page.rows.map(deviceRow))
            case .loading, .empty:
                if let text = page.text { out.spec.rows.append(.hint(text.text)) }
            }
            if let airplay = page.airplay { out.spec.rows.append(deviceRow(airplay)) }
            out.spec.rows.append(.divider)
            out.spec.rows.append(.hint(page.note.text))
        }
        return out
    }

    // MARK: The sheet's layouts (v2)

    /// "Untertitel & Ton": Ton | Untertitel, each a list of its own with its adjustments fixed under it (the audio delay under
    /// Ton; the subtitle delay, Aussehen and the search under Untertitel). The columns read the core's pages; nothing is listed here.
    private func tracksLayout(_ extra: inout [String: PlayerMenuAction], _ key: (PlayerMenuAction) -> String) -> SwiftlySheetLayout {
        let page = menus.tracks
        func rows(_ tab: PlayerMenuTrackTabPage) -> [MenuRowSpec] {
            tab.rows.map { .check(id: key($0.action), label: $0.labelIsKey ? PlayerMenuWords.key(key: $0.label).text : $0.label, selected: $0.selected) }
        }
        func value(_ row: PlayerMenuValueRow) -> MenuRowSpec { .value(id: key(row.action), label: row.title.text, value: row.value.text) }
        var ton = rows(page.audio)
        if ton.isEmpty { ton.append(.hint(String(localized: "Spuren werden geladen …"))) }
        var subtitleFixed: [MenuRowSpec] = [value(page.subtitleTime), value(page.look)]
        if let search = page.subtitles.search {
            extra["search"] = search
            subtitleFixed.append(.action(id: "search", label: String(localized: "Untertitel suchen"), symbol: nil))
        }
        return .columns([
            MenuColumn(id: "audio", title: page.audio.title.text, rows: ton, fixedRows: [value(page.audioTime)]),
            MenuColumn(id: "subtitles", title: page.subtitles.title.text, rows: rows(page.subtitles), fixedRows: subtitleFixed),
        ])
    }

    /// "Einstellungen": every single choice is one segment (speed, picture, sleep timer, quality), two per row, the other
    /// rows (Gemeinsam schauen, Problem melden) beneath. Long lists show their handful and the chosen one.
    private func optionsLayout(_ extra: inout [String: PlayerMenuAction], _ key: (PlayerMenuAction) -> String) -> SwiftlySheetLayout {
        func group(_ id: String, _ title: String, _ list: [(String, String, PlayerMenuChoice)], hint: String? = nil) -> MenuGroup {
            for (item, _, choice) in list { extra["\(id):\(item)"] = choice.action }
            return MenuGroup(id: id, title: title, items: list.map { MenuCapsule(id: $0.0, label: $0.1) },
                             selected: list.first(where: { $0.2.selected })?.0, hint: hint)
        }
        let speed = menus.speed.choices.enumerated().map { ("\($0.offset)", $0.element.label.text, $0.element) }
        let picture = menus.picture.choices.enumerated().map { ("\($0.offset)", $0.element.label.text, $0.element) }
        // The hint describes the chosen mode, so it only stands under "Zoomen".
        let zoomChosen = menus.picture.choices.contains { choice in
            if choice.selected, case .player(.picture(.zoom)) = choice.action { return true }
            return false
        }
        let pictureHint = zoomChosen ? String(localized: "Zoomen füllt oben und unten, rechts und links bleibt Rand.") : nil
        // Sleep: Aus, a handful of minutes, the end of the episode.
        let page = menus.sleep
        var sleep: [(String, String, PlayerMenuChoice)] = []
        if let off = page.choices.first { sleep.append(("0", off.label.text, off)) }
        sleep += page.minutes.enumerated().filter { Self.sleepShown.contains(Self.minutes($0.element.label)) || $0.element.selected }
            .map { ("m\($0.offset)", Self.minuteLabel($0.element.label), $0.element) }
        if page.choices.count > 1 { sleep.append(("1", page.choices[1].label.text, page.choices[1])) }
        // Quality: Original, a handful of limits, the chosen one.
        let q = menus.quality
        var quality: [(String, String, PlayerMenuChoice)] = [("o", q.original.label.text, q.original)]
        if q.offered {
            quality += q.bitrates.enumerated().filter { Self.bitrateShown.contains(Self.minutes($0.element.label)) || $0.element.selected }
                .map { ("b\($0.offset)", Self.number($0.element.label), $0.element) }
        }
        // Only the levels the core lists: a channel has no speed and no quality.
        func listed(_ level: PlayerMenuLevel) -> Bool {
            menus.options.rows.contains { if case .open(let open) = $0.action { open == level } else { false } }
        }
        let groups = [hidesSpeed || !listed(.speed) ? nil : group("speed", menus.speed.title.text, speed),
                      listed(.picture) ? group("picture", menus.picture.title.text, picture, hint: pictureHint) : nil,
                      listed(.sleep) ? group("sleep", page.title.text, sleep) : nil,
                      listed(.quality) ? group("quality", q.title.text, quality, hint: q.offered ? q.bitrateTitle.text : nil) : nil].compactMap { $0 }
        let grouped: Set<PlayerMenuLevel> = [.speed, .sleep, .picture, .quality]
        // Gemeinsam schauen is a proper button, not a value row: outside a group it starts one, inside it opens the group.
        var buttons: [MenuFooterButton] = []
        var rest: [MenuRowSpec] = menus.options.rows.compactMap { row in
            if case .open(let level) = row.action, grouped.contains(level) { return nil }
            let together: Bool = {
                switch row.action { case .startTogether, .open(.together): true; default: false }
            }()
            if together {
                buttons.append(MenuFooterButton(id: key(row.action), label: row.title.text, symbol: "person.2.fill"))
                return nil
            }
            return .value(id: key(row.action), label: row.title.text, value: row.value.text)
        }
        for row in menus.options.footer {
            if case .reportProblem = row.action, canReport {
                rest.append(.action(id: key(row.action), label: row.title.text, symbol: nil))
            }
        }
        return .groups(groups, rows: rest, buttons: buttons)
    }

    static let sleepShown: Set<Int> = [15, 30, 60]
    static let bitrateShown: Set<Int> = [40, 20, 8, 4]
    static func minutes(_ words: PlayerMenuWords) -> Int { Int(number(words)) ?? -1 }
    /// "30 Min." / "1 Std." as the segment reads (v2).
    static func minuteLabel(_ words: PlayerMenuWords) -> String {
        let n = minutes(words)
        return n == 60 ? String(localized: "1 Std.") : String(localized: "\(n) Min.")
    }

    private func check(_ choice: PlayerMenuChoice, _ key: (PlayerMenuAction) -> String) -> MenuRowSpec {
        .check(id: key(choice.action), label: choice.label.text, detail: choice.detail?.text, selected: choice.selected)
    }

    private func capsules(_ choices: [PlayerMenuChoice], _ group: String, _ out: inout PlayerMenuBuilt) -> [MenuCapsule] {
        for (j, choice) in choices.enumerated() { out.actions["\(group):\(j)"] = choice.action }
        return choices.enumerated().map { MenuCapsule(id: "\($0.offset)", label: Self.number($0.element.label)) }
    }

    /// A capsule shows the bare number ("15", "40"); the unit sits in the caption.
    static func number(_ words: PlayerMenuWords) -> String {
        if case let .count(_, count) = words { return String(count) }
        return words.text
    }

    static func tabID(_ tab: PlayerMenuTrackTab) -> String { tab == .subtitles ? "subtitles" : "audio" }
}

extension SubtitleLook {
    var info: SubtitleLookInfo {
        SubtitleLookInfo(
            background: background,
            boxOpacity: { switch boxOpacity { case .light: .light; case .medium: .medium; case .strong: .strong } }(),
            colour: { switch colour { case .white: .white; case .yellow: .yellow; case .grey: .grey } }(),
            keepFileStyle: keepFileStyle,
            outline: { switch outline { case .off: .off; case .thin: .thin; case .normal: .normal } }(),
            position: position == .raised ? .raised : .bottom,
            shadow: shadow,
            size: { switch size { case .small: .small; case .normal: .normal; case .large: .large; case .huge: .huge } }(),
            style: style == .system ? .system : .own)
    }

    init(_ info: SubtitleLookInfo) {
        self.init(size: { switch info.size { case .small: .small; case .normal: .normal; case .large: .large; case .huge: .huge } }(),
                  colour: { switch info.colour { case .white: .white; case .yellow: .yellow; case .grey: .grey } }(),
                  outline: { switch info.outline { case .off: .off; case .thin: .thin; case .normal: .normal } }(),
                  shadow: info.shadow, background: info.background,
                  boxOpacity: { switch info.boxOpacity { case .light: .light; case .medium: .medium; case .strong: .strong } }(),
                  position: info.position == .raised ? .raised : .bottom, keepFileStyle: info.keepFileStyle,
                  style: info.style == .system ? .system : .own)
    }
}

/// The seasons of the running series and the open one: shared by the episodes panel and the menus' inputs; a choice
/// from the season box lands in `chosen` and the panel switches.
@Observable @MainActor
final class SeasonPicker {
    var seasons: [Item] = []
    /// Where the season button stands on screen (Apple TV): the season list hangs right under it.
    var buttonFrame: CGRect = .zero
    var selected: Item?
    var chosen: String?

    /// The panel's init runs on every re-evaluation of the screen (it re-reads the cache): it may fill the seasons, but a
    /// season the viewer already chose must stay. Before, the tvOS init reset `selected` to the rule's season each time
    /// the season box closed, so the choice was dropped before its episodes arrived.
    func adopt(seasons new: [Item], rule: Item?) {
        seasons = new
        if let current = selected?.id, new.contains(where: { $0.id == current }) { return }
        selected = rule
    }

    /// A choice from the season box (`chosen`): consumes it and returns the season to switch to, `nil` when there is
    /// nothing to do (unknown id, or already open). The caller then loads that season's episodes.
    func takeChoice(_ id: String?) -> Item? {
        AppLog.writeOut("[Staffel] panel sees choice \(id ?? "-") of \(seasons.count) seasons, open \(selected?.id ?? "-")")
        guard let id, let season = seasons.first(where: { $0.id == id }) else { return nil }
        chosen = nil
        guard season.id != selected?.id else { return nil }
        selected = season
        return season
    }
}
