import SwiftUI
import SwiftlyDesign
import JellyfinKit
import SwiftlyCore

/// **The profile's list, one for iPad and Mac.** Funktionen, Einstellungen, the management card and Hilfe, in this order
/// (element 10). Rows open their page through `ProfileLink`, so each platform decides how a page opens: a push on the
/// phone, the column beside the list on the iPad, the navigator on the Mac. The account card, the look card and the
/// version line stay with the page around it.
struct ProfileGroups<Management: View>: View {
    let model: AppModel
    @ViewBuilder var management: Management

    @AppStorage(SeerrArrival.hintKey) private var arrivalOn = true
    @AppStorage(SeerrArrival.requestsKey) private var requestsRailOn = false
    private let feed = SettingsRowsFeed.shared

    var body: some View {
        ProfileFeatures(model: model)
        SettingGroup(title: "Einstellungen") { settings }
        management
        // A normal row in a group like the others (the loose row looked random).
        SettingGroup {
            ProfileLink(value: HilfeRoute()) {
                SwiftlyRow(.navigation, symbol: "lifepreserver", title: Text("Hilfe"))
            }
            .buttonStyle(Theme.PressRow())
        }
    }

    /// "6 Reihen": how many rows the home page shows, counted by the core like on the other platforms.
    private var railsValue: String? {
        // The core counts from the store; these make the row draw again when a row is switched on or off beside it.
        _ = (model.rowOrder, model.startOut, model.startGenres, arrivalOn, requestsRailOn)
        return feed.profileLinkValue("startseite", model)
    }

    /// "Einstellungen": five rows with the value on the right, one row style (the settings rows of the package).
    @ViewBuilder private var settings: some View {
        link(PresentationRoute(), "house", Text("Startseite"), railsValue)
        link(PlaybackRoute(), "play", Text("Wiedergabe"), feed.profileLinkValue("wiedergabe", model))
        link(TilesRoute(), "square.grid.2x2", Text("Aussehen"), nil)
        SwiftlyRow(.navigation, symbol: "paintpalette", title: Text("Looks"), value: LookStore.shared.palette.look.name,
                 action: { GiftFlow.shared.openLooksOnHome() })
        if model.downloadsAn {
            link(DownloadSettingsRoute(), "arrow.down.circle", Text("Downloads"),
                 DownloadRules.size(DownloadRules.allocation(model.downloads.entries).bytes))
        }
        link(ServerSyncRoute(), "server.rack", Text("Server und Abgleich"), model.serverName)
        ProfilePicturesEntry()
    }

    private func link<R: Hashable>(_ route: R, _ symbol: String, _ title: Text, _ value: String?) -> some View {
        ProfileLink(value: route) { SwiftlyRow(.navigation, symbol: symbol, title: title, value: value) }
            .buttonStyle(Theme.PressRow())
    }
}

/// **"Funktionen"**: the Live TV and Downloads switches, then "Anfragen" when Seerr is offered. The Mac's settings show each on the
/// area it belongs to (`part`).
struct ProfileFeatures: View {
    enum Part { case all, downloads, server }
    let model: AppModel
    var part = Part.all
    /// The one switch for requests; the Engine web holds every other request setting.
    @AppStorage("anfragenAn") private var requestsOn = true
    private let feed = SettingsRowsFeed.shared

    private var requests: Bool { part != .downloads && model.can(.seerr) && model.seerr.requestsOffered }
    private var rows: [SwiftlyCore.SettingsRow] {
        (feed.section("Funktionen")?.rows ?? []).filter { row in
            let live = row.key == "liveAktiv"
            // Swiftly Connect belongs to the server, and only one that knows the other devices offers it.
            if row.key == "swiftlyConnect" { return model.remoteServer != nil && part != .downloads }
            // **No dead switch.** A server without Live TV showed the row greyed out with "Kein Live TV" under
            // it; a switch nobody can flip is not information, so the row only stands when there is Live TV.
            if live, !model.liveTvOffered { return false }
            return part == .all || live == (part == .server)
        }
    }

    var body: some View {
        // The list's group always stands (its rows may still load); an area without one of its switches has no group.
        if part == .all || requests || !rows.isEmpty || (DirectMac.on && part == .server) {
            SettingGroup(title: "Funktionen") {
                if feed.section("Funktionen") != nil {
                    ForEach(rows, id: \.key) { row in
                        SwiftlyRow(.toggle, symbol: row.key == "liveAktiv" ? "tv" : SettingsRowsFeed.symbol(row.key), title: row.titleText,
                                   isOn: feed.binding(row.key))
                            .disabled(row.key != "liveAktiv" && !row.enabled)
                    }
                    if requests {
                        SwiftlyRow(.toggle, symbol: SettingsRowsFeed.requestsSymbol, title: Text("Anfragen (Bereich)"), isOn: $requestsOn)
                    }
                    // Only the app outside the store reaches Discord; the same row and word as on Windows and Linux.
                    if DirectMac.on, part != .downloads {
                        SwiftlyRow(.toggle, symbol: "bubble.left.and.bubble.right", title: Text(verbatim: "Discord"),
                                   isOn: Binding { model.discordShow } set: { model.discordShow = $0 })
                    }
                }
            }
        }
    }
}

/// A row "Bilder: … MB · Leeren". A tap empties the stored posters and backgrounds.
struct ProfilePicturesEntry: View {
    /// The stored pictures' size; `nil` until measured.
    @State private var pictureBytes: Int64?

    var body: some View {
        SwiftlyRow(.action, symbol: "trash", title: Text("Bilder"),
                   value: pictureBytes.map { "\(DownloadRules.size($0)) · \(String(localized: "Leeren"))" },
                   action: {
                       Task {
                           await ImageStore.clear()
                           pictureBytes = await Task.detached(priority: .utility) { ImageStore.bytes() }.value
                       }
                   })
            .inWindow(.button(Text("Leeren"), value: Text(verbatim: pictureBytes.map { DownloadRules.size($0) } ?? "…")))
            .task { pictureBytes = await Task.detached(priority: .utility) { ImageStore.bytes() }.value }
    }
}

private struct ProfileDriveKey: EnvironmentKey { nonisolated(unsafe) static var defaultValue: ((any Hashable) -> Void)? = nil }
extension EnvironmentValues {
    /// Set on the iPad's profile list: a row shows its page in the column beside it instead of pushing it over the list.
    var profileDrive: ((any Hashable) -> Void)? {
        get { self[ProfileDriveKey.self] }
        set { self[ProfileDriveKey.self] = newValue }
    }
}

/// A row of the profile that opens a page: a push on the phone, the right column on the iPad, the page the Mac's
/// navigator pushes (the Mac sets `profileDrive`).
struct ProfileLink<Value: Hashable, Label: View>: View {
    let value: Value
    @ViewBuilder var label: () -> Label
    @Environment(\.profileDrive) private var drive
    @Environment(\.profileShown) private var shown

    var body: some View {
        if let drive {
            Button(action: { if !SwiftlyScrollGate.swallowsTap { drive(value) } }, label: label)
                .swiftlyListensForScroll()
                // The row whose page stands in the right column is marked, like the sidebar's chosen area. The whole row, cut by the
                // group's corners (`CardView` clips): rounded at the group's ends, square inside it, and the pointer's
                // highlight the same row, not a capsule of its own.
                .background(shown == AnyHashable(value) ? SwiftlyTokens.Colors.surfaceSelected.color : .clear)
                #if os(iOS)
                .contentShape(.hoverEffect, Rectangle())
                #endif
        } else {
            PlacePushLink(value: value, label: label)
        }
    }
}

/// **A row that pushes a page inside the profile's sheet.** On iOS 18 a `NavigationLink` there also opened while the finger only scrolled
/// (F-455: 7 of 8 scrolls), and asking in the stack's path did not stop it; the rows that are a `Button` and ask
/// `SwiftlyScrollGate` themselves stayed shut (5 of 5). So on iOS 18 this row is such a button. From iOS 26 on, on the Mac and
/// outside the sheet (`placePush` is `nil`) it is the plain `NavigationLink`.
struct PlacePushLink<Value: Hashable, Label: View>: View {
    let value: Value
    @ViewBuilder var label: () -> Label
    @Environment(\.placePush) private var push

    var body: some View {
        if let push {
            Button(action: { if !SwiftlyScrollGate.swallowsTap { push(value) } }, label: label).swiftlyListensForScroll()
        } else {
            NavigationLink(value: value, label: label)
        }
    }
}

/// **A button inside the profile's sheet.** On iOS 18 a finger that only scrolls the sheet also pressed the button under it (F-459, seen on
/// "Wiedergabe stoppen"); this one stays still until the scroll is over. From iOS 26 on, on the Mac and the TV it is a plain `Button`.
struct PlaceButton<Label: View>: View {
    let action: () -> Void
    @ViewBuilder var label: () -> Label

    var body: some View {
        Button(action: { if !SwiftlyScrollGate.swallowsTap { action() } }, label: label).swiftlyListensForScroll()
    }
}

private struct PlacePushKey: EnvironmentKey { nonisolated(unsafe) static var defaultValue: ((any Hashable) -> Void)? = nil }
extension EnvironmentValues {
    /// Pushes a page onto the sheet's own stack; set by `PlaceStack` before iOS 26 only.
    var placePush: ((any Hashable) -> Void)? {
        get { self[PlacePushKey.self] }
        set { self[PlacePushKey.self] = newValue }
    }
}

extension EnvironmentValues {
    /// The route whose page the iPad profile's right column shows.
    @Entry var profileShown: AnyHashable? = nil
}
