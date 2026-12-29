#if targetEnvironment(macCatalyst)
import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// The areas of the Mac's settings page, in the sidebar's order.
enum MacSettingsArea: Hashable, CaseIterable {
    case account, start, playback, appearance, downloads, server, help

    var title: Text {
        switch self {
        case .account: Text("Konto")
        case .start: Text("Startseite")
        case .playback: Text("Wiedergabe")
        case .appearance: Text("Aussehen")
        case .downloads: Text("Downloads")
        case .server: Text("Server")
        case .help: Text("Hilfe")
        }
    }

    /// The symbols these pages have had in the profile's list.
    var symbol: String {
        switch self {
        case .account: "person"
        case .start: "house"
        case .playback: "play"
        case .appearance: "square.grid.2x2"
        case .downloads: "arrow.down.circle"
        case .server: "server.rack"
        case .help: "lifepreserver"
        }
    }
}

/// **Where the settings page is asked to open**: an area and the pages above its own. Kept here because the profile menu and a
/// scanned code ask before (or while) the page stands.
@MainActor @Observable final class MacSettingsDoor {
    static let shared = MacSettingsDoor()
    struct Request { let area: MacSettingsArea; let path: NavigationPath }
    private(set) var request: Request?

    func ask(_ area: MacSettingsArea, path: NavigationPath = NavigationPath()) { request = Request(area: area, path: path) }
    func take() -> Request? { defer { request = nil }; return request }
}

/// **The settings on the Mac: a window over the app.** The areas stand at the left, the chosen one's page (the same views iPhone and
/// iPad push) at the right, its rows in the window's own size (`SwiftlyRowSize.window`). The app behind it stays as it is. The X, Esc
/// and a click beside the window close it; Esc first closes an open menu, then a page over an area's own. Nothing moves when the
/// area changes.
struct MacSettingsView: View {
    let model: AppModel
    let close: () -> Void

    @State private var area = Self.firstArea
    /// The pages the area starts with over its own; after that its stack goes its own way.
    @State private var start = Self.firstPath
    /// Builds the area's stack anew: another area, or the chosen one again (back to its first page, like a second tap on a tab).
    @State private var visit = 0
    @State private var management = ManagementEntryFlow()
    @Environment(\.macSettingsShown) private var shown
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let feed = SettingsRowsFeed.shared
    private typealias Metric = SwiftlyWindowMetric

    var body: some View {
        GeometryReader { geo in
            ZStack {
                Metric.scrim.color
                    .contentShape(Rectangle())
                    .onTapGesture(perform: close)
                    .accessibilityHidden(true)
                window
                    // A small app window leaves less: the page scrolls, the X stays. The room above also clears the title bar.
                    .frame(width: min(Metric.size.width, geo.size.width - 2 * Metric.margin),
                           height: min(Metric.size.height, geo.size.height - 2 * Self.clearance))
                    .scaleEffect(shown || reduceMotion ? 1 : Metric.enterScale)
                    .animation(SwiftlyMotion.animation(.menu, reduceMotion: reduceMotion, exit: !shown), value: shown)
                    // The support page is a window of nearly the same size: this one would look out above and below it.
                    .opacity(supporting ? 0 : 1)
                    .accessibilityHidden(supporting)
                    .animation(SwiftlyMotion.animation(.menu, reduceMotion: reduceMotion, exit: supporting), value: supporting)
            }
        }
        .ignoresSafeArea()
        // Registered before the pages' own ways back: Esc takes those first.
        .swiftlyEscapeLayer(close)
        .environment(\.seasonSnowAllowed, false)
        .swiftlyRowMenuHost()
        .onChange(of: MacSettingsDoor.shared.request != nil, initial: true) { openAsked() }
        #if SWIFTLY_SHARE
        .onChange(of: ScannedCode.shared.inColumn, initial: true) { openScannedCode() }
        #endif
        // ⌘[ in the menu bar: what the arrow does.
        .onReceive(NotificationCenter.default.publisher(for: Notification.Name("swiftlyMacBack"))) { _ in
            if !model.playerOpen, !EscapeLayers.shared.cardOnTop { EscapeLayers.shared.closeTop() }
        }
        .onChange(of: feed.facts(model), initial: true) { _, new in feed.apply(new, model) }
        .task { UnreadableAccounts.shared.refresh() }
        .task {
            await management.load(model)
            await management.follow(model)
        }
        .onAppear { AccountSwitchTransition.shared.complete() }
    }

    /// The support page lies over the settings; they come back as they were when it closes.
    private var supporting: Bool { SupportModel.shared.presented }

    /// Over and under the window at least the title bar's strip.
    private static let clearance = SwiftlyTokens.Spacing.pageWide + SwiftlyTokens.Spacing.md

    private var window: some View {
        HStack(spacing: 0) {
            SwiftlyWindowSidebar(title: Text("Einstellungen"),
                                 items: MacSettingsArea.allCases.map {
                                     .init(id: $0, title: $0.title, glyph: Image(icon: $0.symbol, size: Metric.areaIcon))
                                 },
                                 selected: area, look: AppRow.look) { show($0) }
            ProfileColumnStack(start: start) {
                root
                    .environment(\.settingsHome, close)
                    .environment(\.settingsHead, head)
                    .environment(\.settingsFoot, foot)
                    .targetPlace(model: model)
                    .navigationDestination(for: ServerRoute.self) { AddServerFlow(model: model, route: $0) }
            }
            .id(visit)
            .environment(\.pushedTopRow, true)
            .environment(\.settingsWindow, true)
            .environment(\.screenTopGap, 0)
            .environment(\.swiftlyRowSize, .window)
            .frame(maxWidth: .infinity)
        }
        .overlay(alignment: .topTrailing) {
            Button(action: close) {
                Image(icon: "xmark", size: Metric.roundGlyph).foregroundStyle(Theme.fontQuiet)
            }
            .buttonStyle(SwiftlyWindowButtonStyle(round: true))
            .accessibilityLabel(Text("Schließen"))
            .frame(height: Metric.header)
            .padding(.trailing, Metric.headerTrail)
        }
        // The window's own surface takes the click, so none reaches the dimmed app behind it.
        .background { Metric.ground.color.contentShape(Rectangle()).onTapGesture {} }
        .clipShape(RoundedRectangle(cornerRadius: Metric.radius, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
    }

    private func show(_ area: MacSettingsArea, path: NavigationPath = NavigationPath()) {
        self.area = area
        start = path
        visit += 1
    }

    private func openAsked() {
        if let asked = MacSettingsDoor.shared.take() { show(asked.area, path: asked.path) }
    }

    #if SWIFTLY_SHARE
    /// "Gerät verbinden" with the scanned code over "Verbundene Geräte".
    private func openScannedCode() {
        guard let route = ScannedCode.shared.inColumn else { return }
        ScannedCode.shared.inColumn = nil
        var path = NavigationPath()
        path.append(ConnectedDevicesRoute())
        path.append(route)
        show(.account, path: path)
    }
    #endif

    @ViewBuilder private var root: some View {
        switch area {
        case .account: KontoView(model: model)
        case .start: PresentationView(model: model, page: .start)
        case .playback: PlaybackSettingsView(model: model)
        case .appearance: PresentationView(model: model, page: .tiles)
        case .downloads: SettingsView(model: model, page: .downloads)
        case .server: SettingsView(model: model, page: .server)
        case .help: HilfeView(model: model)
        }
    }

    // What the profile's list holds besides the links to these pages stands on the area it belongs to.

    private var head: AnyView? {
        switch area {
        case .account:
            AnyView(UnreadableAccountsSection { show(.account, path: NavigationPath([UnreadableAccounts.route(for: $0)])) })
        case .downloads:
            AnyView(ProfileFeatures(model: model, part: .downloads))
        case .server:
            AnyView(ProfileFeatures(model: model, part: .server))
        default: nil
        }
    }

    private var foot: AnyView? {
        switch area {
        case .account:
            AnyView(VStack(spacing: 0) {
                ProfileLookEntry()
                #if SWIFTLY_SHARE
                ProfileDevicesEntry()
                #endif
            })
        case .downloads:
            AnyView(ProfileDownloadsEntry(model: model))
        case .server:
            AnyView(VStack(spacing: 0) {
                if let entry = management.shown(model.session) {
                    CardView { ManagementEntry(entry: entry) }.padding(.top, Theme.cardGap)
                }
                SettingGroup { ProfilePicturesEntry() }
            })
        case .help:
            AnyView(ProfileVersionLine())
        default: nil
        }
    }

    // MARK: Proof hooks

    /// "Konto"; `-SwiftlyOpenSettings <page>` starts on another one, as on the iPad (`PadProfile.firstShown`).
    private static var firstArea: MacSettingsArea {
        #if DEBUG
        switch UserDefaults.standard.string(forKey: "SwiftlyOpenSettings") {
        case "playback", "subtitles": return .playback
        case "presentation": return .start
        case "tiles": return .appearance
        case "downloads", "profiledownloads": return .downloads
        case "server": return .server
        default: break
        }
        #endif
        return .account
    }

    private static var firstPath: NavigationPath {
        #if DEBUG
        switch UserDefaults.standard.string(forKey: "SwiftlyOpenSettings") {
        case "subtitles": return NavigationPath([SubtitleLookRoute()])
        case "profiledownloads": return NavigationPath([DownloadsListRoute()])
        default: break
        }
        #endif
        return NavigationPath()
    }
}

extension EnvironmentValues {
    /// The settings window stands (or comes); false while it goes.
    @Entry fileprivate(set) var macSettingsShown = true
}

/// The settings come with a short fade of the dimmed app while the window grows the last bit into place, and go the same way, faster.
struct MacSettingsTransition: Transition {
    func body(content: Content, phase: TransitionPhase) -> some View {
        content
            .environment(\.macSettingsShown, phase.isIdentity)
            .opacity(phase.isIdentity ? 1 : 0)
            // A window that goes takes no click any more.
            .allowsHitTesting(phase != .didDisappear)
    }
}
#endif
