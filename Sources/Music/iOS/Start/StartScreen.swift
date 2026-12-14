import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore
import os

/// **The Start page on `StartModel`** (draft 7, `start.png`).
///
/// `StartStatus` decides what stands here, one case one picture: loading (placeholders in the rails' shape),
/// content (the rails in the core's order, empty rails are not there at all), empty, offline and failed (a
/// quiet title and one button). The model already holds the stored rails at the first frame, so a relaunch
/// draws them before the server answers.
///
/// Feel (ui-gefuehl): the rails scroll under the mini player and the bar (covers run under the glass), pull to
/// refresh is the system's, a refresh in progress changes nothing visible, tiles press with the Player's
/// `PressButton` scale. Texts come from the core.
struct StartScreen: View {
    private static func shown(_ rails: [Rail]) -> [Rail] {
        #if DEBUG
        let all = WorstCase.rails(HolenProof.patched(rails))
        #else
        let all = rails
        #endif
        // Charts only with a source (DroppedNeedle connected) and ranked rows; never an empty rail.
        let hasSource = AppCore.shared.session.dropped.connected
        return all.filter { $0.kind != .charts || (hasSource && !$0.tiles.isEmpty) }
    }

    let model: StartModel
    /// Space the bar and the mini player take at the bottom; the last rail scrolls clear of it.
    let bottomClearance: CGFloat

    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "start")

    var body: some View {
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .background(Theme.reason.ignoresSafeArea())
            .onChange(of: StateSignature(status: model.status, rails: model.rails.rails.map(\.tiles.count), grid: model.rails.grid.count), initial: true) { _, now in
                // The launch proof reads these lines (time since process start, what is on screen).
                let up = ProcessInfo.processInfo.systemUptime - Self.launched
                Self.log.notice("start frame t=\(up, format: .fixed(precision: 2), privacy: .public)s status=\(String(describing: model.status), privacy: .public) rails=\(now.rails.count, privacy: .public) tiles=\(now.rails.reduce(0, +), privacy: .public) grid=\(now.grid, privacy: .public)")
                print(String(format: "[music-ui] start frame t=%.2fs status=%@ rails=%d tiles=%d grid=%d", up,
                             String(describing: model.status), now.rails.count, now.rails.reduce(0, +), now.grid))
            }
    }

    private struct StateSignature: Equatable {
        let status: StartStatus
        let rails: [Int]
        let grid: Int
    }

    /// Seconds of system uptime at process start (for the log).
    private static let launched: TimeInterval = {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.size
        var mib: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        guard sysctl(&mib, 4, &info, &size, nil, 0) == 0 else { return ProcessInfo.processInfo.systemUptime }
        let start = Date(timeIntervalSince1970: TimeInterval(info.kp_proc.p_un.__p_starttime.tv_sec)
                         + TimeInterval(info.kp_proc.p_un.__p_starttime.tv_usec) / 1_000_000)
        return ProcessInfo.processInfo.systemUptime - Date().timeIntervalSince(start)
    }()

    @ViewBuilder
    private var content: some View {
        switch model.status {
        case .signedOut, .loading:
            if model.rails.rails.isEmpty { page { StartPlaceholders() } } else { rails }
        case .content:
            rails
        case .empty(let title, let hint):
            page { StartMessage(title: title, line: hint, button: nil, action: {}) }
        case .offline(let title, let retryLabel):
            page { StartMessage(title: title, line: nil, button: retryLabel, action: model.retry) }
        case .failed(let message, let retryLabel):
            page { StartMessage(title: message, line: nil, button: retryLabel, action: model.retry) }
        }
    }

    private var rails: some View {
        ScrollViewReader { proxy in
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                StartGrid(items: model.rails.grid)
                ForEach(Self.shown(model.rails.rails), id: \.kind) { rail in
                    StartRail(rail: rail).id(rail.kind)
                }
            }
            .padding(.top, PageHeader.contentGap)
            .padding(.bottom, bottomClearance)
        }
        #if DEBUG
        // Proof run only (`-MusicProofScroll <rail kind>`): scrolls that rail to the top once the rails are there.
        .task {
            guard let name = UserDefaults.standard.string(forKey: "MusicProofScroll") else { return }
            for _ in 0 ..< 200 {
                try? await Task.sleep(for: .milliseconds(300))
                if let rail = model.rails.rails.first(where: { "\($0.kind)" == name }) {
                    try? await Task.sleep(for: .seconds(2))
                    proxy.scrollTo(rail.kind, anchor: .top)
                    return
                }
            }
        }
        #endif
        .pinnedHeader("Start", glowTints: Self.glowTints(model.rails.grid))
        .refreshable { model.refresh() }
        }
    }

    /// The covers Start's top glow takes its colour from: the grid's top row (the first two tiles), else the first cover
    /// of the grid. Lieblingssongs shows a heart, not a cover, so it never colours the glow.
    static func glowTints(_ grid: [StartGridItem]) -> [String] {
        func key(_ item: StartGridItem) -> String? { item.kind == .favourites ? nil : item.tintKey }
        let top = grid.prefix(2).compactMap(key)
        return top.isEmpty ? Array(grid.lazy.compactMap(key).prefix(1)) : top
    }

    private func page<Content: View>(@ViewBuilder _ body: () -> Content) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                body()
            }
            .padding(.top, PageHeader.contentGap)
            .padding(.bottom, bottomClearance)
        }
        .pinnedHeader("Start")
        .pageBounce()
    }
}

/// The account's circle at the right end of a tab root's title line (draft 7: a 34 pt circle on the teal gradient, a 1 pt
/// inner edge); it opens Einstellungen, like the Player's profile circle opens its settings.
struct AccountCircle: View {
    private let session = AppCore.shared.session
    @Environment(\.musicPush) private var push

    var body: some View {
        if let account = session.accounts.rows.first(where: \.active), let initial = account.userName.first {
            Button { push(.settings) } label: {
                ProfileInitial(letter: String(initial).uppercased(), image: account.imageUrl.flatMap(URL.init(string:)))
                    .frame(width: 44, height: 44)   // token-lint: allow hit area of the 34 pt circle
                    .contentShape(Circle())
            }
            .buttonStyle(Theme.PressButton())
            .padding(.trailing, -5)   // token-lint: allow keeps the circle on the draft's right edge
            .accessibilityLabel(Text("Einstellungen"))
        }
    }
}

/// The account's circle (kit `ProfileCharacter`, 34 pt).
/// The user's picture covers it when the server has one; the initial stays under it as the fallback.
private struct ProfileInitial: View {
    let letter: String
    let image: URL?

    var body: some View {
        initial
            .overlay {
                Picture(url: image, width: 34, height: 34, corner: 17) { Color.clear }   // token-lint: allow draft 7 profile circle
                    .clipShape(Circle())
            }
            .accessibilityHidden(true)
    }

    private var initial: some View {
        Text(verbatim: letter)
            .font(.app(size: 13, weight: .semibold))   // token-lint: allow draft 7 initial
            .foregroundStyle(Theme.font)
            .frame(width: 34, height: 34)   // token-lint: allow draft 7 profile circle
            .background(LinearGradient(colors: [Color(red: 0, green: 0.478, blue: 0.498), Color(red: 0, green: 0.290, blue: 0.306)],   // token-lint: allow kit ProfileCharacter #007A7F #004A4E
                                       startPoint: .topLeading, endPoint: .bottomTrailing), in: Circle())
            .overlay { Circle().strokeBorder(Theme.margin, lineWidth: 1) }
            .accessibilityHidden(true)
    }
}

/// The empty, offline and failed pictures: a title, an optional line, an optional button.
private struct StartMessage: View {
    let title: String
    let line: String?
    let button: String?
    let action: () -> Void

    var body: some View {
        VStack(spacing: 8) {   // token-lint: allow title to line, no token yet
            Text(verbatim: title)
                .growing(Theme.categoryLargeStep)
                .foregroundStyle(Theme.font)
                .multilineTextAlignment(.center)
            if let line {
                Text(verbatim: line)
                    .growing(Theme.bodyStep)
                    .foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center)
            }
            if let button {
                Button(action: action) { Text(verbatim: button) }
                    .buttonStyle(PrimaryButtonStyle(stretches: false))
                    .padding(.top, 16)   // token-lint: allow text to button, no token yet
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.top, 120)   // token-lint: allow optical centre of an empty page, no token yet
    }
}

/// Loading: the shape of the first two rails, quiet.
private struct StartPlaceholders: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 28) {   // token-lint: allow rail gap of the placeholders
            StartGridPlaceholder()
            RailsPlaceholder()
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "…"))
    }
}

/// Loading: eight quiet tiles in the shape of the grid.
private struct StartGridPlaceholder: View {
    private static let gap = CGFloat(SwiftlyDesignTokens.Touch.musicStartGridGap)
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var wide: Bool { Theme.isWide(sizeClass) }

    var body: some View {
        // The same columns as the real grid, so the skeleton does not jump when the tiles arrive.
        WidthColumns(wide: wide, margin: Theme.margin(wide: wide), gap: Self.gap, minTile: SwiftlyTokens.Size.gridTileStartMin,
                     compact: 2, regular: 4) { count in
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Self.gap), count: count), spacing: Self.gap) {
                ForEach(0 ..< 8, id: \.self) { _ in
                    SwiftlySkeleton(corner: Theme.cornerSmall, fill: Theme.area)
                        .frame(height: CGFloat(SwiftlyDesignTokens.Touch.musicStartGridTile))
                }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
    }
}
