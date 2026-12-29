import JellyfinKit
import SwiftUI
import SwiftlyDesign
import enum SwiftlyCore.AskAtLaunchRule

// **"Wer schaut?" as a full screen on the iPad.** The people of the signed-in accounts as round pictures (the package's
// `SwiftlySwitcher(.screen)`, the same part the sign-in page uses), under the title, on the app's own ground. Only at launch
// in a wide window; "Wechseln" on the profile page is the list sheet from below on phone and iPad alike.

#if os(iOS)
/// The question, the server's name and the button leave with the sheet's exit spring (opacity only: no blur, no travel);
/// Reduce Motion: the short fade.
private struct PickFadeOut: ViewModifier {
    let out: Bool
    let reduce: Bool
    func body(content: Content) -> some View {
        content
            .swiftlyFade(!out)
            .animation(reduce ? SwiftlyMotion.reducedFade : SwiftlyMotion.sheetExit.delay(LaunchTiming.leave), value: out)
    }
}

struct WhoWatchesCover: View {
    let model: AppModel
    let close: () -> Void

    /// Names that appear on more than one account: those get the server's name as a second line (like the launch
    /// variant), so two "demo" are told apart (Funde 2, #13).
    private var sameNames: Set<String> {
        var seen: Set<String> = [], twice: Set<String> = []
        for a in model.accounts { if !seen.insert(a.userName).inserted { twice.insert(a.userName) } }
        return twice
    }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            LookGlowLayer(glow: .soft).ignoresSafeArea().allowsHitTesting(false)
            ScrollView {
                VStack(spacing: SwiftlyTokens.Spacing.xl) {
                    Text("Wer schaut?")
                        .font(Theme.title)
                        .foregroundStyle(Theme.font)
                        .accessibilityAddTraits(.isHeader)
                    SwiftlySwitcher(.screen,
                                    people: model.accounts.map { account in
                                        SwiftlySwitcherPerson(id: account.accountKey, name: account.userName,
                                                              under: sameNames.contains(account.userName) ? model.profileServerName(for: account) : nil,
                                                              image: model.userImageURL(for: account),
                                                              picture: model.storedUserImage(for: account),
                                                              active: account.accountKey == model.session?.accountKey)
                                    },
                                    accent: Theme.accent, line: Theme.line,
                                    pick: { key in
                        if key != model.session?.accountKey {
                            Theme.jerk(.medium)
                            model.switchAccount(toward: key)
                        }
                        close()
                    })
                    .appParts()
                }
                .frame(maxWidth: Theme.formWidth * 1.6)
                .padding(.horizontal, SwiftlyTokens.Spacing.page)
                .frame(maxWidth: .infinity, minHeight: 0)
                .containerRelativeFrame(.vertical, alignment: .center)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .closeCorner(area: Theme.scrimButton, top: SwiftlyTokens.Spacing.md, symbolSize: 12) { close() }
        .accessibilityAction(.escape, close)
    }
}

extension View {
    /// The iPad's "Wer schaut?": a full screen instead of the list sheet. `true` while it is the one shown.
    func whoWatchesCover(model: AppModel, isPresented: Binding<Bool>, wide: Bool) -> some View {
        fullScreenCover(isPresented: Binding(get: { wide && isPresented.wrappedValue }, set: { isPresented.wrappedValue = $0 })) {
            WhoWatchesCover(model: model) { isPresented.wrappedValue = false }
        }
    }
}

/// **"Wer schaut?" on the phone**: a calm full screen
/// over the start page, which shows through heavily blurred and darkened (Apple TV's profile picker sits over the page
/// the same way); the question, the server's people as big round pictures two a line (`SwiftlySwitcher(.stage)`), both
/// centred in the room above "Nicht mehr fragen", a pill at the bottom with no caption (a clear button explains itself).
/// More than one server: one page per server, swiped sideways, with dots; it opens on the server in use. Nobody is ringed:
/// nobody is "on" a profile yet.
///
/// **First frame of a cold start**: faces from the device (`ImageCache.hydrateProfilePictures`) and server names from
/// `ServerNameCache`, so nothing pops in or swaps from the domain to the name later.
///
/// **A press** (v3, `Design-Arbeit/player/start-animation/v3`): the question, the button and the other people leave on the
/// sheet's exit spring while the picked circle flies to the header's profile circle as ONE element on ONE spring (0.5 / 0.825),
/// then hands over to it without a jump; Start's parts follow on `LaunchTiming`. The session switch starts at the press and
/// Start loads behind (its rows stand at their places and fill when the answer arrives): no black, no loading phase.
/// Reduce Motion: a plain cross-fade, nothing travels.
private struct LaunchWhoScreen: View {
    let model: AppModel
    /// Leaving without a choice ("Nicht mehr fragen").
    let close: () -> Void
    /// The cold start's flow is over (the picker may leave the tree).
    let finish: () -> Void
    @State private var page: String
    @State private var picked: String?
    /// The cold start as one state machine: entering, choosing, leaving, gone (`ColdStartStage`).
    @State private var stage = ColdStartStage.entering
    /// Title, button and people come in one after another (`LaunchTiming.enter…`).
    @State private var entered = false
    /// The flying circle: who, from where, and how far along (0 at the tile, 1 on the header's circle; one value, one spring).
    @State private var flying: PickFlight?
    @State private var flight = CGFloat.zero
    @State private var screen = CGRect.zero
    @State private var flow: Task<Void, Never>?
    /// Where each person's picture stands (global), for the flight.
    @State private var faces: [String: CGRect] = [:]
    @Environment(\.accessibilityReduceMotion) private var systemReduce
    private var reduce: Bool { Theme.motionReduced || systemReduce }
    private var out: Bool { picked != nil }

    init(model: AppModel, close: @escaping () -> Void, finish: @escaping () -> Void) {
        self.model = model
        self.close = close
        self.finish = finish
        _page = State(initialValue: model.session?.serverURL.absoluteString ?? model.accounts.first?.serverURL.absoluteString ?? "")
        // The faces must stand in the first frame: the stored copies go into memory now, not a pass later.
        ImageCache.shared.hydrateProfilePictures(model.accounts.compactMap { model.userImageURL(for: $0) },
                                                 edge: AppModel.userImageEdge)
    }

    /// The accounts by server, in the order they were added; each server by its last known name, else its address.
    private var servers: [(id: String, name: String, accounts: [Session])] {
        var order: [String] = []
        var byServer: [String: [Session]] = [:]
        for account in model.accounts {
            let key = account.serverURL.absoluteString
            if byServer[key] == nil { order.append(key) }
            byServer[key, default: []].append(account)
        }
        return order.map { key in
            let accounts = byServer[key] ?? []
            let current = accounts.contains { $0.accountKey == model.session?.accountKey }
            let known = accounts.first.map(model.profileServerName(for:)) ?? key
            return (key, current ? (model.serverName ?? known) : known, accounts)
        }
    }

    var body: some View {
        let servers = servers
        let shown = servers.first { $0.id == page } ?? servers.first
        ZStack {
            parts(servers: servers, shown: shown)
            // The picked circle, drawn over everything at the tile's place; it flies to the header's circle and is gone the
            // frame that circle takes over.
            if let flying {
                ProfileFlight(flight: flying, progress: flight)
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
            }
        }
        // After a choice the picker takes no touch away from itself.
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape, close)
        .onDisappear { flow?.cancel() }
        #if DEBUG
        // `-SwiftlyAutoPickProfile <n>`: the proof video presses the n-th person two seconds in (`simctl` cannot tap).
        .task {
            guard let n = LiveRun.value("-SwiftlyAutoPickProfile").flatMap(Int.init),
                  model.accounts.indices.contains(n - 1) else { return }
            try? await Task.sleep(for: .seconds(LiveRun.value("-SwiftlyAutoPickAfter").flatMap(Double.init) ?? 2))
            choose(model.accounts[n - 1].accountKey)
        }
        #endif
    }

    private func parts(servers: [(id: String, name: String, accounts: [Session])],
                       shown: (id: String, name: String, accounts: [Session])?) -> some View {
        VStack(spacing: 0) {
            // Two equal spacers: the question and the people sit in the middle of the room above the button, so one
            // person is not lost at the top (optically a touch above the screen's centre, which is where the eye expects it).
            Spacer(minLength: SwiftlyPartSpacing.WhoWatches.coverGap)
            Text("Wer schaut?")
                .font(.app(size: SwiftlyTokens.TypeScale.titleLarge.size, weight: .bold))
                .foregroundStyle(Theme.font)
                .accessibilityAddTraits(.isHeader)
                .swiftlyFollowsFade()
                .modifier(PickFadeOut(out: out, reduce: reduce))
                .modifier(EnterFade(entered: entered, reduce: reduce, delay: LaunchTiming.enterTitleDelay))
            Text(verbatim: shown?.name ?? "")
                .font(.app(size: SwiftlyTokens.TypeScale.captionDefault.size))
                .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                .lineLimit(1)
                .truncationMode(.middle)
                .contentTransition(.opacity)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: Theme.motionReduced), value: page)
                .padding(.top, SwiftlyTokens.Spacing.xs)
                .padding(.horizontal, SwiftlyTokens.Spacing.page)
                .swiftlyFollowsFade()
                .modifier(PickFadeOut(out: out, reduce: reduce))
                .modifier(EnterFade(entered: entered, reduce: reduce, delay: LaunchTiming.enterTitleDelay))
            // Fits: as before, centred between the spacers. Too many people for a small phone: the people scroll and
            // "Nicht mehr fragen" stays reachable below (Funde 2, #27).
            ViewThatFits(in: .vertical) {
                people(servers)
                ScrollView { people(servers) }.scrollBounceBehavior(.basedOnSize).softScrollEdges()
            }
                .padding(.top, SwiftlyPartSpacing.WhoWatches.coverGap)
                .swiftlyFollowsFade()
                .modifier(EnterFade(entered: entered, reduce: reduce, delay: LaunchTiming.enterPeopleDelay, scales: true))
            Spacer(minLength: SwiftlyTokens.Spacing.xl)
            // On the picture the way out is glass like every other control over an image.
            SwiftlyGlassTextButton(Text("Nicht mehr fragen")) {
                guard stage == .choosing || stage == .entering else { return }
                AskAtLaunchRule.set(false)
                close()
            }
            .padding(.bottom, SwiftlyTokens.Spacing.valueGap)
            .modifier(PickFadeOut(out: out, reduce: reduce))
            .modifier(EnterFade(entered: entered, reduce: reduce, delay: LaunchTiming.enterButtonDelay))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            LaunchGround(model: model, out: out, reduce: reduce, entered: entered)
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { screen = $0 }
        }
        .onAppear {
            // The first frame is the plain ground (the launch screen's colour); the rest comes in from here.
            entered = true
            stage.apply(.entered)
        }
    }

    @ViewBuilder private func people(_ servers: [(id: String, name: String, accounts: [Session])]) -> some View {
        if servers.count > 1 {
            TabView(selection: $page) {
                ForEach(servers, id: \.id) { server in
                    VStack(spacing: 0) {
                        switcher(server.accounts)
                        Spacer(minLength: 0)
                    }
                    .tag(server.id)
                }
            }
            // The dots are our own and leave with the question and the button. The page style never changes after the press:
            // switching `indexDisplayMode` rebuilt the pager mid-flight (a hitch) and the system dots stayed.
            .tabViewStyle(.page(indexDisplayMode: .never))
            .frame(height: height(people: servers.map(\.accounts.count).max() ?? 1) + SwiftlyPartSpacing.WhoWatches.coverGap * 2)
            .overlay(alignment: .bottom) { serverDots(servers.map(\.id)).swiftlyFollowsFade().modifier(PickFadeOut(out: out, reduce: reduce)) }
        } else {
            switcher(servers.first?.accounts ?? [])
        }
    }

    /// The pager's dots: one per server, the shown one in full strength.
    private func serverDots(_ ids: [String]) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            ForEach(ids, id: \.self) { id in
                Button { withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: Theme.motionReduced)) { page = id } } label: {
                    Circle()
                        .fill(Theme.font.opacity(id == page ? 0.9 : 0.3))
                        .frame(width: 7, height: 7)
                        .padding(SwiftlyTokens.Spacing.sm - 1)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.quick, reduceMotion: Theme.motionReduced), value: page)
        .pagerDotsAccessibility(ids: ids, page: $page)
    }

    /// Height of the tallest server's grid, so the dots do not jump when the page changes.
    private func height(people count: Int) -> CGFloat {
        let lines = CGFloat((max(count, 1) + 1) / 2)
        let tile = SwiftlyTokens.Size.avatarStage + SwiftlyTokens.State.focusRing * 4 + SwiftlyTokens.Spacing.sm
            + SwiftlyTokens.TypeScale.labelFieldMedium.lineHeight
        return lines * tile + (lines - 1) * SwiftlyTokens.Spacing.xl
    }

    private func switcher(_ accounts: [Session]) -> some View {
        SwiftlySwitcher(.stage,
                        people: accounts.map { account in
                            let address = model.userImageURL(for: account)
                            return SwiftlySwitcherPerson(id: account.accountKey, name: account.userName,
                                                         image: address,
                                                         picture: address.flatMap { ImageCache.shared.image($0) },
                                                         active: account.accountKey == model.session?.accountKey)
                        },
                        accent: Theme.accent, line: Theme.line, chosen: picked, flies: flying != nil,
                        avatarFrame: { faces[$0] = $1 }, pick: choose)
        .appParts()
    }

    /// **A press**: the others leave (exit spring), the picked circle flies (system spring) and hands over to the header's
    /// circle, the session switch starts now and Start loads behind the flight. Without a place to fly to, or under Reduce
    /// Motion, the picker fades as a whole and Start's parts come in with it.
    private func choose(_ key: String) {
        // One choice; a second press during the flow changes nothing.
        guard picked == nil, stage == .choosing || stage == .entering else { return }
        AccountSwitchTransition.note("wer 0: tipp")
        Theme.jerk(.medium)
        stage.apply(.chose)
        let switching = key != model.session?.accountKey
        let entrance = LaunchEntrance.shared
        let account = model.accounts.first { $0.accountKey == key }
        let from = faces[key] ?? .zero, to = entrance.headerProfile
        if !reduce, let account, from.width > 0, to.width > 0 {
            let address = model.userImageURL(for: account)
            flying = PickFlight(name: account.userName, picture: address.flatMap { ImageCache.shared.image($0) }, from: from, to: to)
            withAnimation(SwiftlyMotion.sheetExit.delay(LaunchTiming.leave)) { picked = key }
            // ONE element on ONE spring: its place and its size are the same value.
            withAnimation(LaunchTiming.flight.delay(LaunchTiming.flightStart)) { flight = 1 }
            // When the spring rests (within 0.1 %: it overshoots by 1 % on the way, so an earlier hand-over would step), the
            // header's own picture takes over in the same frame.
            flow = Task { @MainActor in
                try? await Task.sleep(for: .seconds(LaunchTiming.flightStart + LaunchTiming.flightRest))
                guard !Task.isCancelled, stage == .leaving else { return }
                AccountSwitchTransition.note("wer 4: kreis gelandet")
                var plain = Transaction()
                plain.disablesAnimations = true
                withTransaction(plain) {
                    entrance.handOver()
                    flying = nil
                }
                stage.apply(.gone)
                finish()
            }
            entrance.playStart()
        } else {
            withAnimation(SwiftlyMotion.reducedFade) { picked = key }
            entrance.release(after: 0.05)
            flow = Task { @MainActor in
                try? await Task.sleep(for: .seconds(LaunchTiming.reducedLeave))
                guard !Task.isCancelled else { return }
                stage.apply(.gone)
                finish()
            }
        }
        // No waiting for the motion: the switch starts now and Start loads behind it.
        if switching { model.switchAccount(toward: key) }
        AccountSwitchTransition.note("wer 2: zustand gesetzt, konto \(switching ? "wechselt" : "bleibt")")
    }
}

/// The picked circle in flight: its picture and where it starts and ends.
private struct PickFlight {
    let name: String
    let picture: Image?
    let from: CGRect
    let to: CGRect
}

/// **The lead**: the tile's circle, one view, moved and shrunk to the header's circle by ONE progress value (0...1) that one
/// spring drives. Position, size and the hairline ring all follow that value, so nothing runs on its own curve. At 1 it stands
/// exactly on the header's picture (same place, same size, same ring), so the hand-over changes nothing.
private struct ProfileFlight: View {
    let flight: PickFlight
    let progress: CGFloat

    var body: some View {
        let k = flight.to.width / flight.from.width
        let dx = flight.to.midX - flight.from.midX, dy = flight.to.midY - flight.from.midY
        ZStack(alignment: .topLeading) {
            Color.clear
            SwiftlyAvatar(name: flight.name, picture: flight.picture, size: flight.from.width)
                // The header's picture carries a hairline ring; it comes in on the way, so landing changes nothing.
                .overlay { Circle().strokeBorder(Theme.margin, lineWidth: 1 / k).opacity(min(max(progress, 0), 1)) }
                .scaleEffect(1 + (k - 1) * progress)
                .position(x: flight.from.midX + dx * progress, y: flight.from.midY + dy * progress)
        }
    }
}

/// One part of the picker coming in: fades from nothing after its own delay on the reveal spring (the people also grow from
/// 0.96 on the sheet spring). The first frame is the plain ground.
private struct EnterFade: ViewModifier {
    let entered: Bool
    let reduce: Bool
    let delay: Double
    var scales = false
    func body(content: Content) -> some View {
        content
            .scaleEffect(scales && !entered && !reduce ? LaunchTiming.enterScale : 1)
            .animation(reduce ? nil : SwiftlyMotion.sheet.delay(delay), value: entered)
            .swiftlyFade(entered)
            .animation(reduce ? nil : SwiftlyMotion.standard.delay(delay), value: entered)
    }
}

/// **"Wer schaut?" once at start.** The full screen on the iPad, the calm full screen with pages per server on the phone
/// (shown at once at launch over the start page; after the choice the picked circle flies to the header). Whether it opens is decided once when the process starts (`Launch.asks`), so a switch or a
/// return from the background never brings it up.
struct WhoWatchesAtLaunch: ViewModifier {
    let model: AppModel
    let wide: Bool
    @State private var opened = WhoWatchesAtLaunch.firstFrameOpen
    /// Phone: the question was decided before the first frame (`decideBeforeFirstFrame`), so the picker is in it.
    @MainActor private static var firstFrameOpen = false
    /// Decided once per process, at the first moment the session is ready: at the root's first frame the restored session
    /// may not be there yet, and deciding then never asked on a real cold start.
    @MainActor private static var decided = false

    init(model: AppModel, wide: Bool) {
        self.model = model
        self.wide = wide
    }

    /// **The Mac asks like the phone**, not with the iPad's cover: the calm full screen with „Nicht mehr fragen“, and the picked circle flies to the header's.
    private var cover: Bool { wide && !SwiftlyMacZoom.runs }

    private func decide() {
        guard !Self.decided, model.phase == .ready else { return }
        Self.decided = true
        opened = Self.asks(model)
        if opened {
            // Start's rows wait behind the picker on every width; on iPad and Mac the cover just slides away (no circle flight)
            // and the rows then come in one after another on the launch timing.
            LaunchEntrance.shared.begin()
        }
    }

    /// **On the phone (and the Mac, which asks like it) the picker stands in the first frame.** Decided in `SwiftlyApp.init`, before any view exists: deciding
    /// in `onAppear` left a first frame without it (Start's page, then a hard cut to the picker). The iPad's cover is not
    /// part of this (a cover slides in; it keeps `decide()`).
    @MainActor static func decideBeforeFirstFrame(_ model: AppModel) {
        guard !decided, UIDevice.current.userInterfaceIdiom == .phone || SwiftlyMacZoom.runs, asks(model) else { return }
        decided = true
        firstFrameOpen = true
        LaunchEntrance.shared.begin()
    }

    @Environment(\.scenePhase) private var phase

    /// Leaving the phone's full screen without a choice ("Nicht mehr fragen"): the sheet's exit spring, opacity only.
    private static let fadeOut: Animation = SwiftlyMotion.sheetExit

    /// Signed in, and the one rule (`AskAtLaunchRule`: the setting shared with the tvOS picker and Profile > Konto; every cold
    /// start with more than one person, until "Nicht mehr fragen").
    static func asks(_ model: AppModel) -> Bool {
        guard model.phase == .ready else { return false }
        // Test runs open it directly to picture it (`-SwiftlyOpenWho`).
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyOpenWho") { return true }
        return AskAtLaunchRule.asks(accounts: AskAtLaunchRule.people(names: model.accounts.map(\.userName)))
    }

    func body(content: Content) -> some View {
        content
            .onAppear { Self.firstFrameOpen = false; decide() }
            .onChange(of: model.phase) { _, _ in decide() }
            // "What's new" and the gift wait until somebody is chosen (`GiftFlow`).
            .onChange(of: opened, initial: true) { _, now in GiftFlow.shared.picker(open: now) }
            .onChange(of: opened) { _, now in if !now { LaunchEntrance.shared.ensureReleased() } }
            .onChange(of: phase) { _, now in if now == .background { AskAtLaunchRule.noteClosed() } }
            .whoWatchesCover(model: model, isPresented: $opened, wide: cover)
            .overlay {
                if opened && !cover {
                    LaunchWhoScreen(model: model,
                                    close: {
                                        LaunchEntrance.shared.release(after: 0.05)
                                        withAnimation(Self.fadeOut) { opened = false }
                                    },
                                    finish: {
                                        // Start is up and the picker's parts are gone: it leaves the tree, no second fade.
                                        var plain = Transaction()
                                        plain.disablesAnimations = true
                                        withTransaction(plain) { opened = false }
                                    })
                        .transition(.opacity)
                }
            }
    }
}
#endif

private extension View {
    /// **A soft edge where the list runs on, no hard cut** (on Live TV): the scroll area fades out over 28 pt at the top
    /// and the bottom, each only while there is more to scroll in that direction (so a list that fits has no fade at all).
    func softScrollEdges(length: CGFloat = 28) -> some View { modifier(SoftScrollEdges(length: length)) }
}

private struct SoftScrollEdges: ViewModifier {
    let length: CGFloat
    @State private var above: CGFloat = 0
    @State private var below: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: [CGFloat].self) { g in
                [max(g.contentOffset.y + g.contentInsets.top, 0),
                 max(g.contentSize.height - g.containerSize.height - g.contentOffset.y - g.contentInsets.top, 0)]
            } action: { _, new in
                above = min(new[0] / length, 1); below = min(new[1] / length, 1)
            }
            .mask {
                VStack(spacing: 0) {
                    LinearGradient(colors: [.black.opacity(1 - above), .black], startPoint: .top, endPoint: .bottom).frame(height: length)
                    Rectangle().fill(.black)
                    LinearGradient(colors: [.black, .black.opacity(1 - below)], startPoint: .top, endPoint: .bottom).frame(height: length)
                }
            }
    }
}
