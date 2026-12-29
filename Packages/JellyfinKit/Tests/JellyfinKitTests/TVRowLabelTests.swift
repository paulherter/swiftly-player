import Foundation
import Testing

/// Pick-list rows on Apple TV (`.tvRow()`): the focused row is white, so a label carries no colour of its own except through
/// `tvRowInk`; and a label with its own height asks for a `tall` row, else the rows lie over each other. Reads the sources:
/// the picture itself needs the running app.
@Suite struct TVRowLabelTests {
    private static func source(_ path: String) throws -> String {
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        return try String(contentsOf: root.appendingPathComponent(path), encoding: .utf8)
    }

    private static func body(of start: String, until end: String, in source: String) throws -> String {
        let from = try #require(source.range(of: start), "\(start)")
        let to = try #require(source.range(of: end, range: from.upperBound..<source.endIndex), "\(end)")
        return String(source[from.lowerBound..<to.upperBound])
    }

    @Test func labelsTakeTheirColoursThroughTheRowInk() throws {
        var rows = 0
        for file in ["RootView", "SeerrView", "TVSubtitleLook", "TVLiveGuide", "TVLiveRail", "TVLooks", "ProfilePickerView", "TVManagementAdmin", "TVManagementHub"] {
            let source = try Self.source("Sources/tvOS/\(file).swift")
            for part in source.components(separatedBy: ".buttonStyle(.tvRow(").dropLast() {
                rows += 1
                let start = try #require(part.range(of: "Button", options: .backwards), "\(file)")
                for line in part[start.lowerBound...].split(separator: "\n") where line.contains(".foregroundStyle(") {
                    // `Theme.reason` on the line: it already switches with the focus.
                    #expect(line.contains("Theme.reason"), "\(file): \(line)")
                }
            }
        }
        #expect(rows >= 10)
        let season = try Self.body(of: "func seasonRow(", until: "\n    }\n", in: Self.source("Sources/tvOS/SeerrView.swift"))
        #expect(!season.contains(".foregroundStyle("))
        let episode = try Self.body(of: "private var content: some View", until: "\n    }\n", in: Self.source("Sources/Shared/SeerrEpisodes.swift"))
        #expect(!episode.contains(".foregroundStyle("))
    }

    @Test func labelsWithTheirOwnHeightStandInTallRows() throws {
        let row = try Self.source("Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/Row.swift")
        #expect(row.contains(".padding(.horizontal, tall ? 0 : SwiftlyPartsTheme.rowInsetTV)"))
        #expect(row.contains(".frame(height: tall ? nil : SwiftlyPartsTheme.rowHeightTV)"))
        #expect(try Self.source("Sources/Shared/SeerrEpisodes.swift").contains(".buttonStyle(.tvRow(quiet: true, tall: true))"))
        #expect(try Self.source("Sources/tvOS/TVLiveRail.swift").contains(".buttonStyle(.tvRow(tall: true))"))
    }

    @Test func rowsWithTheirOwnLabelViewsKeepDarkType() throws {
        let hub = try Self.source("Sources/tvOS/TVManagementHub.swift"), admin = try Self.source("Sources/tvOS/TVManagementAdmin.swift")
        #expect(try !Self.body(of: "struct TVRequestEntryView", until: "\n}\n", in: hub).contains(".foregroundStyle("))
        #expect(try !Self.body(of: "struct IssueEntryView", until: "\n}\n", in: admin).contains(".foregroundStyle("))
        let back = try Self.body(of: "func backRow(", until: "\n    }\n", in: Self.source("Sources/tvOS/TVLiveChannelCard.swift"))
        #expect(!back.contains(".foregroundStyle("))
        #expect(try Self.source("Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/Row.swift").contains("onFocusSurface ? look.onFocus : look.accent"))
    }

    /// White means the focus: a chosen tab without it never takes the white fill.
    @Test func onlyTheFocusIsWhiteInTheManagementTabs() throws {
        let style = try Self.body(of: "struct HubTabStyle", until: "\n}\n", in: Self.source("Sources/tvOS/TVManagementHub.swift"))
        #expect(style.contains(".foregroundStyle(focused ? Theme.reason : Theme.font)"))
        #expect(style.contains("fill(focused ? Theme.focusWhite\n"))
    }

    /// Both players on the TV report the top of their bottom controls, or the subtitles stand under them.
    @Test func thePlayersReportTheirBarToTheSubtitles() throws {
        let film = try Self.source("Sources/tvOS/PlayerScreen.swift"), live = try Self.source("Sources/tvOS/TVLivePlayer.swift")
        #expect(film.contains("SubtitleLiftWatch(area: area, controlsShown: controlsPresent, barTop: barTop)"))
        #expect(film.contains("area.setSubtitleLift(controlsTop: top"))
        #expect(live.contains("SubtitleLiftWatch(area: live.surface, controlsShown: controlsShown, barTop: barTop)"))
        for source in [film, live] { #expect(source.contains("action: { barTop = $0 }")) }
    }

    @Test func textAndRowsFitTheirPlace() throws {
        let server = try Self.body(of: "func serverChoice(", until: "\n    }\n", in: Self.source("Sources/tvOS/TVLoginFlow.swift"))
        #expect(server.contains(".padding(.vertical, SwiftlyTokens.TV.Spacing.sm)"))
        #expect(try !Self.source("Sources/tvOS/SearchView.swift").contains("item.hitInfo"))
        #expect(try !Self.source("Sources/tvOS/TVLooks.swift").contains(".frame(width: 164)"))
    }

    @Test func theFactsLineNeverCutsItsBadges() throws {
        let rail = try Self.body(of: "struct DetailsRail<", until: "\n}\n", in: Self.source("Sources/tvOS/TVComponents.swift"))
        let badges = try Self.body(of: "private var badges: some View", until: "\n    }\n", in: rail)
        #expect(badges.contains("        }\n        // **The facts give way") && badges.contains("\n        .fixedSize(horizontal: true, vertical: false)"))
    }

    /// The player's full sheet: white is the focus, the choice without it keeps the lit fill, every other row shows the focus too.
    @Test func thePlayerSheetShowsItsFocus() throws {
        let menu = try Self.source("Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/MenuRows.swift")
        let face = try Self.body(of: "struct MenuCapsuleFace", until: "\n}\n", in: menu)
        #expect(face.contains("if focused { return (SwiftlyTokens.Colors.onLight.color, SwiftlyPartsTheme.tvFocusWhite) }"))
        #expect(face.contains("if on { return (SwiftlyTokens.Colors.textPrimary.color, SwiftlyTokens.Colors.glassPlayerOpen.color) }"))
        #expect(try Self.body(of: "struct MenuPress", until: "\n}\n", in: menu).contains("SheetRowTVStyle("))
        #expect(try Self.body(of: "func stepButton(", until: "\n    }\n", in: menu).contains("SheetRowTVStyle("))
    }

    /// A request with nothing left to decide, or one that cannot be read, still has a button for the focus.
    @Test func aRequestAlwaysHasAButton() throws {
        let card = try Self.source("Sources/Shared/RequestDetailView.swift")
        let verbs = try Self.body(of: "func tvVerbs(", until: "\n    }\n", in: card)
        #expect(verbs.contains("if !(row.canApprove || row.canRetry || row.canDecline || row.canWithdraw) {\n                TVBackHold"))
        // Not readable: "Erneut versuchen" takes the focus (F-345), "Zurück" stands beside it.
        let content = try Self.body(of: "var tvContent: some View", until: "\n    }\n", in: card)
        #expect(content.contains("primary: (\"Erneut versuchen\", { Task { await read() } })"))
        #expect(content.contains("quiet: (\"Zurück\", { back() })"))
    }

    /// F-371: "Zurück" of the loading page stays until a button of the answer has the focus, or the focus falls to the page behind.
    @Test func aLoadedRequestKeepsTheFocus() throws {
        let card = try Self.source("Sources/Shared/RequestDetailView.swift")
        let page = try Self.body(of: "var tvBody: some View", until: "\n    }\n", in: card)
        #expect(page.contains("if !landed {"))
        #expect(!page.contains("if detail == nil, !settled {"))
        #expect(page.contains("if settled, let now, now != .hold { landed = true }"))
    }

    @Test func theProgrammePageKeepsItsButtonOffTheText() throws {
        let page = try Self.body(of: "struct TVLiveDetailPage", until: "\n}\n", in: Self.source("Sources/tvOS/TVLiveGuide.swift"))
        #expect(page.contains(".buttonStyle(.tv())\n                .padding(.top, Theme.spacingAboveButtons)"))
    }

    /// F-387: Menu on a title opened from Search leads back to its tile. The page's task runs again when the title closes, and
    /// its default focus is asked too: both must know the tile, and a rail's tile must have a name.
    @Test func searchGoesBackToTheOpenedTile() throws {
        let search = try Self.source("Sources/tvOS/SearchView.swift")
        #expect(search.contains(".defaultFocus($focused, opened ?? .key(lastKey), priority: .userInitiated)"))
        #expect(search.contains("let back = opened\n") && search.contains("focused = (round < 20 ? back : nil) ?? .key(lastKey)") && search.contains("opened = lastPlace }"))
        #expect(search.contains("railTile(card).focused($focused, equals: .rail("))
    }

    /// F-388: a problem read again after a failure. "Zurück" stays until a button of the answer has the focus, or it falls to the tabs.
    @Test func aProblemReadAgainKeepsTheFocus() throws {
        let admin = try Self.source("Sources/tvOS/TVManagementAdmin.swift")
        let thread = try Self.body(of: "private func thread(", until: "\n    }\n", in: admin)
        #expect(thread.contains("if !landed {") && thread.contains("at: Self.hold"))
        #expect(thread.contains("focusedVerb != Self.hold) { _, there in if there { landed = true } }"))
        #expect(try Self.body(of: "private func read(_ id: Int64)", until: "\n    }\n", in: admin).contains("landed = false"))
    }

    /// F-388: "Erneut versuchen" hands the focus to "Zurück" before its page goes, or Menu leaves the hub while it loads.
    @Test func tryingAProblemAgainKeepsMenuInside() throws {
        let admin = try Self.source("Sources/tvOS/TVManagementAdmin.swift")
        #expect(admin.contains("primary: (\"Erneut versuchen\", { retry(id) })"))
        let retry = try Self.body(of: "private func retry(_ id: Int64)", until: "\n    }\n", in: admin)
        let hold = try #require(retry.range(of: "{ focusedVerb = Self.hold }")), read = try #require(retry.range(of: "await read(id)"))
        #expect(hold.upperBound < read.lowerBound)
    }

    /// F-422: Menu in the hits leads to the keyboard. The root catches Menu before the page does, so the root has to ask it.
    @Test func menuInTheHitsLeadsToTheKeyboard() throws {
        let frame = try Self.source("Sources/tvOS/MainView.swift"), search = try Self.source("Sources/tvOS/SearchView.swift")
        let back = try Self.body(of: "private var backStart", until: "\n    }\n", in: frame)
        let ask = try #require(back.range(of: "if section == .search, SearchBack.press?() == true { return }"))
        let start = try #require(back.range(of: "section = .start"))
        #expect(ask.upperBound < start.lowerBound)
        #expect(search.contains(".onAppear { SearchBack.press = backToKeys }"))
        #expect(try Self.body(of: "private func backToKeys()", until: "\n    }\n", in: search).contains("guard focused != nil, !isKey(focused) else { return false }"))
    }

    /// F-398: Menu on an opened problem leads back to its row.
    @Test func aClosedProblemGivesTheFocusBackToItsRow() throws {
        let admin = try Self.source("Sources/tvOS/TVManagementAdmin.swift")
        #expect(admin.contains(".focused($focusedRow, equals: row.id)"))
        #expect(admin.contains(".defaultFocus($focusedRow, rowToReturn(info.rows), priority: .userInitiated)"))
        #expect(try Self.body(of: "private func closeThread()", until: "\n    }\n", in: admin).contains("closed = openId"))
    }

    /// F-400: the first focus of Start is asked for until a tile has it; one assignment is lost while the rows still fade in.
    @Test func startOpensOnItsFirstTile() throws {
        let home = try Self.source("Sources/tvOS/HomeView.swift")
        #expect(home.contains("await swiftlyTakeFocus(free: { lastAtTitle == nil }) { atTitle = startMark }"))
        #expect(!home.contains("startFocusSet = true\n            atTitle = mark"))
        // A request from before tvOS's first focus pass blocks all later ones for the same tile.
        #expect(home.contains("await TVFocusGuard.firstPass()\n            await swiftlyTakeFocus(free: { lastAtTitle == nil })"))
    }

    /// F-267: the shade under the tabs runs across, and a column at rest does not call for it.
    @Test func theSearchShadeHasNoHardEdge() throws {
        let frame = try Self.source("Sources/tvOS/MainView.swift"), search = try Self.source("Sources/tvOS/SearchView.swift")
        let veil = try Self.body(of: "TVTopVeil(on: anRoot", until: "\n            }\n", in: frame)
        #expect(!veil.contains("SearchLayout"))
        #expect(!search.contains("Color.clear.frame(height: 0).id(top)") && search.contains(".id(top)"))
    }

    @Test func searchHitsEndAtTheBar() throws {
        let search = try Self.source("Sources/tvOS/SearchView.swift")
        #expect(search.contains(".mask { underBar }"))
        // The system's shade over a scrolling column cuts the page's glow at the column's edge.
        #expect(search.contains(".withoutSystemTopEdge()\n            .mask { underBar }") && search.contains("scrollEdgeEffectHidden(true, for: .top)"))
        #expect(search.contains("Color.clear.frame(height: Theme.barBottom - Theme.edgeTop)"))
    }
}
