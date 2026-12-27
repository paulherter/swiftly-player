import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **What the server wants shown before the film** (Jellyfin's `Intros`: prerolls and cinema mode plugins), then the
/// film itself.
///
/// It stands in front of the player instead of inside it: an intro has no timeline, no tracks and no resume position,
/// and the player's surface and reports belong to one title. Whatever goes wrong here leads to the film.
struct IntroStage<Film: View>: View {
    let model: AppModel
    let wish: PlayRequest
    let close: () -> Void
    @ViewBuilder let film: () -> Film

    private enum Phase {
        case asking
        case intro([PlannedIntro], Int)
        case film
    }

    @State private var phase: Phase

    init(model: AppModel, wish: PlayRequest, close: @escaping () -> Void, @ViewBuilder film: @escaping () -> Film) {
        self.model = model
        self.wish = wish
        self.close = close
        self.film = film
        _phase = State(initialValue: model.asksForIntros(wish) ? .asking : .film)
    }

    private var isFilm: Bool { if case .film = phase { true } else { false } }

    var body: some View {
        ZStack {
            switch phase {
            case .asking:
                IntroScreen(clip: nil, skip: { phase = .film }, close: close)
            case .intro(let clips, let index):
                IntroScreen(clip: clips[index], skip: { next(clips, after: index) }, close: close)
                    .id(index)
            case .film:
                film()
            }
        }
        .task {
            guard !isFilm else { return }
            let clips = await model.introClips(before: wish.item.id)
            guard !Task.isCancelled, case .asking = phase else { return }
            phase = clips.isEmpty ? .film : .intro(clips, 0)
        }
        // A slow server must not hold the film back.
        .task {
            try? await Task.sleep(for: .seconds(introWaitSeconds()))
            if !Task.isCancelled, case .asking = phase { phase = .film }
        }
        .onAppear {
            guard !isFilm else { return }
            model.playerOpen = true
            model.remoteCommand = { command in
                switch command {
                case .stop: close()
                case .next: skip()
                default: break
                }
            }
        }
        // The film's player registers and leaves by itself.
        .onDisappear {
            guard !isFilm else { return }
            model.playerOpen = false
            model.remoteCommand = nil
            #if os(tvOS)
            BackWatch.disarm()
            #endif
        }
    }

    private func skip() {
        switch phase {
        case .asking: phase = .film
        case .intro(let clips, let index): next(clips, after: index)
        case .film: break
        }
    }

    private func next(_ clips: [PlannedIntro], after index: Int) {
        phase = clips.indices.contains(index + 1) ? .intro(clips, index + 1) : .film
    }
}

struct PlannedIntro {
    let plan: PlaybackPlan
    let request: EngineRequest?
}

extension AppModel {
    func asksForIntros(_ wish: PlayRequest) -> Bool {
        let shared = HandoffStage.shared.active || SharedModel.shared.belongsGroup(wish.item.id)
        return SwiftlyCore.asksForIntros(startAt: wish.startAt, onDevice: wish.plan.url.isFileURL, shared: shared)
    }

    /// The intros in the server's order, as the core planned them.
    func introClips(before itemID: String) async -> [PlannedIntro] {
        guard let session, let account = core.account(session) else { return [] }
        let bitrate = profileBitrate
        let found = try? await core.raw.introClips(account: account, locale: AppCore.language, itemId: itemID,
                                                   hardwareAv1: HardwareAV1.isSupported, maxBitrate: Int64(bitrate))
        return (found ?? []).compactMap { clip in
            guard case .plan(let plan) = PlanFromCore.outcome(clip.plan, itemID: clip.itemId, maxBitrate: bitrate) else { return nil }
            return PlannedIntro(plan: plan, request: engineRequest(for: clip.itemId, plan: plan))
        }
    }
}

/// One intro over black, or only the black while the server is asked: skip and close, nothing else.
private struct IntroScreen: View {
    let clip: PlannedIntro?
    let skip: () -> Void
    let close: () -> Void

    @State private var surface: VLCPlayerView?
    @State private var failed = false
    #if os(macOS)
    @AppStorage("playerLautstaerke") private var volume = 1.0
    #endif
    #if os(tvOS)
    @Environment(\.scenePhase) private var scene
    @FocusState private var focused: Bool
    #endif

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if let clip {
                IntroSurface(clip: clip) { view in
                    surface = view
                    #if os(macOS)
                    view.volumeSet(Int((volume * 100).rounded()))
                    #endif
                    view.startErrorReported = { _ in failed = true }
                }
                .ignoresSafeArea()
            }
            controls
        }
        .task(id: surface.map(ObjectIdentifier.init)) { await watch() }
        #if os(iOS)
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        #endif
        #if os(tvOS)
        .onAppear { focused = true; BackWatch.arm { close() } }
        .onExitCommand { BackWatch.answered(); close() }
        // The view stays when tvOS puts the app into the background, and its sound with it.
        .onChange(of: scene) { _, now in
            if now == .background { surface?.pause() } else if now == .active { surface?.resume() }
        }
        #endif
    }

    @ViewBuilder private var controls: some View {
        #if os(tvOS)
        VStack {
            Spacer()
            HStack {
                Spacer()
                Button(action: skip) {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                        Image(icon: "forward.end.fill", size: 28)
                        Text(verbatim: JellyfinKit.Segment.Art.introSegment.label)
                    }
                }
                .buttonStyle(PillsStyle())
                .focused($focused)
                .opacity(clip == nil ? 0 : 1)
            }
        }
        #else
        VStack {
            HStack {
                Spacer()
                SwiftlyPlayerCloseButton(label: Text("Player schließen"), icon: { Image(icon: $0, size: $1) }, action: close)
                    .keyboardShortcut(.escape, modifiers: [])
            }
            Spacer()
            HStack {
                Spacer()
                if clip != nil {
                    SwiftlyPlayerSkipPill(label: JellyfinKit.Segment.Art.introSegment.label, startsIn: nil,
                                          icon: { Image(icon: $0, size: $1) }, action: skip)
                }
            }
        }
        .padding(SwiftlyTokens.Spacing.lg)
        #endif
    }

    private func watch() async {
        guard let surface else { return }
        let started = ContinuousClock.now
        let patience = IntroPatience(now: 0)
        while !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(100))
            guard !Task.isCancelled else { return }
            // Before the first picture the clock says nothing about the stream.
            let position = surface.showsImage ? surface.positionSeconds : 0
            let now = Double(started.duration(to: .now).components.seconds)
            let over = patience.isOver(position: position, now: now, held: held)
            if surface.playedOut || failed || over {
                AppLog.writeOut("[Intro] over · played out \(surface.playedOut) · failed \(failed)")
                skip()
                return
            }
        }
    }

    /// iOS and tvOS pause a title that leaves the screen; the Mac keeps playing behind other windows. Asked of the app,
    /// because `scenePhase` does not reach the iPhone's player frame.
    private var held: Bool {
        #if os(macOS)
        false
        #else
        UIApplication.shared.applicationState != .active
        #endif
    }
}

#if os(macOS)
private typealias IntroSurfaceBase = NSViewRepresentable
#else
private typealias IntroSurfaceBase = UIViewRepresentable
#endif

private struct IntroSurface: IntroSurfaceBase {
    let clip: PlannedIntro
    let created: (VLCPlayerView) -> Void

    private func make() -> VLCPlayerView {
        let view = VLCPlayerView()
        // Without `coreStart` the engine plays the file alone: an intro is no title whose progress the server keeps.
        view.trackRequest = .init(audio: "", subtitle: "", automatic: false, source: clip.plan.source, title: nil,
                                  engine: clip.request)
        view.play(url: clip.plan.url, container: clip.plan.container, softwareDecoder: clip.plan.softwareDecoder)
        DispatchQueue.main.async { created(view) }
        return view
    }

    #if os(macOS)
    func makeNSView(context: Context) -> VLCPlayerView { make() }
    func updateNSView(_ view: VLCPlayerView, context: Context) {}
    static func dismantleNSView(_ view: VLCPlayerView, coordinator: ()) { MainActor.assumeIsolated { view.stop() } }
    #else
    func makeUIView(context: Context) -> VLCPlayerView { make() }
    func updateUIView(_ view: VLCPlayerView, context: Context) {}
    static func dismantleUIView(_ view: VLCPlayerView, coordinator: ()) { MainActor.assumeIsolated { view.stop() } }
    #endif
}
