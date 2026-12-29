import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **The player in the state "läuft auf <device>"** (GLEICHHEIT-GERAETE.md row "Kapsel angetippt", DESIGN-REGELN B9): a tap
/// on the mini player of another device's playback opens the player frame, not playback here. The title's picture, the title with "Läuft auf …" under it, the X; the middle and the timeline steer the other
/// device; "Hier weiterschauen" is the grey glass button in the slot of "Intro überspringen", a second choice.
/// Built from the player's own parts (`BarTop`, `SwiftlyPlayerTransport`, `SwiftlyPlayerTimeRow`, `SwiftlyPlayerSkipPill`).
struct RemotePlayerScreen: View {
    let model: AppModel
    let takeover: TakeoverModel
    let sessionID: String
    /// The session as it was when the screen opened: shown until the next poll, and if the session ends.
    let first: RemoteSession
    /// Lowers the sheet back into the bar.
    let close: () -> Void
    #if os(tvOS)
    /// The TV's root owns the hand-over (stop there, fetch the plan, start here, with the stage).
    let here: () -> Void
    #endif

    #if !os(tvOS)
    @Environment(\.verticalSizeClass) private var heightClass
    @Environment(\.wide) private var wide
    private var mass: PlayerMetric { PlayerMetric(pad: false, inWindow: false, portrait: heightClass == .regular) }
    #endif
    /// The state just asked for, until the next poll says it (as in `ElsewhereMini`).
    @State private var asked: Bool?
    /// The position the other side reported and when, so the clock runs between two polls.
    @State private var sample: (spot: Double, at: Date) = (0, .now)
    /// Held while the finger is on the timeline; sent on release.
    @State private var dragged: Double?

    private var session: RemoteSession { takeover.offerings.first { $0.id == sessionID } ?? first }
    private var paused: Bool { asked ?? (session.state?.halted ?? false) }
    private var duration: Double { session.running?.runtimeSeconds ?? 0 }

    private func position(at now: Date) -> Double {
        if let dragged { return dragged }
        let run = paused ? 0 : now.timeIntervalSince(sample.at)
        return min(max(sample.spot + run, 0), duration > 0 ? duration : .infinity)
    }

    private var title: String {
        guard let item = session.running else { return session.titleLine }
        return item.seriesName?.isEmpty == false ? (item.seriesName ?? item.name) : item.name
    }

    #if os(tvOS)
    private var mac: Bool { false }
    private var playerIcon: SwiftlyPlayerIcon { { Image(icon: $0, size: $1) } }
    private var mass: (page: CGFloat, head: CGFloat) { (0, 0) }
    /// **The Apple TV frame** of the same screen (Apple Music's now-playing layout): the film's cover on the left, title,
    /// "Läuft auf …", the timeline and the transport on the right, "Hier weiterschauen" as the second choice. Menu closes it.
    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            NetworkImage(url: session.running.flatMap { model.imageURL(for: $0, maxHeight: 900, portrait: true) })
                .scaledToFill().blur(radius: 80).opacity(0.35).ignoresSafeArea()
            TimelineView(.periodic(from: .now, by: 1)) { context in
                let now = position(at: context.date)
                HStack(alignment: .center, spacing: TVSpec.edgePage) {
                    cover
                    VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xl) {
                        header
                        footer(now)
                        transport(now)
                        Button { continueHere() } label: {
                            Label(String(localized: "Hier weiterschauen"), icon: "tv")
                        }
                        .buttonStyle(.primary(loading: false))
                        .accessibilityIdentifier("remote-continue-here")
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal, TVSpec.edgePage)
            }
        }
        .environment(\.swiftlyTypeScale, TVSpec.typeScale)
        .preferredColorScheme(.dark)
        .onExitCommand { close() }
        .onAppear { take(first) }
        .onChange(of: session) { _, fresh in take(fresh) }
        .accessibilityIdentifier("remote-player")
    }

    private var cover: some View {
        Color.clear
            .aspectRatio(2 / 3, contentMode: .fit)
            .overlay { NetworkImage(url: session.running.flatMap { model.imageURL(for: $0, maxHeight: 900, portrait: true) }) }
            .clipShape(RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
            .shadow(color: .black.opacity(0.45), radius: 24, y: 12)
            .frame(height: 640)
    }

    /// The title of the screen the device shows (TV size 44, the same on the phone: one reading distance per device).
    private static let titleSize: CGFloat = 44

    private var header: some View {
        VStack(alignment: .leading, spacing: SwiftlyPending.playerTitleGap) {
            Text(verbatim: title).font(.app(size: Self.titleSize, weight: .semibold)).lineLimit(2)
            Label {
                Text("Läuft auf „\(session.deviceName ?? "")“")
            } icon: {
                Image(icon: session.devicesCharacter, size: 24)
            }
            .font(Theme.small).foregroundStyle(Theme.fontQuiet)
        }
        .foregroundStyle(Theme.font)
    }
    #else
    var body: some View {
        ZStack {
            PlayerBackdrop(url: session.running.flatMap { model.playerBackdropURL($0, fallback: model.imageURL(for: $0, maxHeight: 640)) },
                           stand: session.running.map { model.playerBackdropStand($0) } ?? [])
                .ignoresSafeArea()
            Color.black.opacity(0.35).ignoresSafeArea()
            TimelineView(.periodic(from: .now, by: 1)) { context in
                let now = position(at: context.date)
                VStack(spacing: 0) {
                    // The Mac's window is no sheet to pull: no handle, and the title and the buttons stand at the window's
                    // edges like in the player itself, over the centred column.
                    if mac { header } else { grabber }
                    VStack(spacing: 0) {
                        if !mac { header }
                        Spacer(minLength: 0)
                        cover
                        Spacer(minLength: 0)
                        transport(now)
                        Spacer(minLength: 0)
                        footer(now)
                    }
                    // Wide layouts (iPad, Mac window): one centred column of sensible width, not a stretched screen.
                    .frame(maxWidth: wide ? 520 : .infinity)
                    .frame(maxWidth: .infinity)
                }
            }
        }
        #if DEBUG
        .onAppear { RemoteProof.here = { continueHere() } }
        .onDisappear { RemoteProof.here = nil }
        #endif
        // Esc closes it on a keyboard (Mac, iPad with keyboard): as a layer of the app's one Escape command (`EscapeLayers`).
        // A shortcut of its own did not do it: the command has priority and closed the topmost registered layer, which lay
        // under this player (measured on the Mac: a layer closed, the player stayed).
        .swiftlyEscapeLayer(close)
        .background(Theme.reason.ignoresSafeArea())
        .preferredColorScheme(.dark)
        .onAppear { take(first) }
        .onChange(of: session) { _, fresh in take(fresh) }
        .accessibilityIdentifier("remote-player")
    }

    private var mac: Bool { ProcessInfo.processInfo.isMacCatalystApp }

    /// The handle that says "pull me down".
    private var grabber: some View {
        Capsule().fill(Theme.fontQuiet.opacity(0.5)).frame(width: 36, height: 5).padding(.top, SwiftlyTokens.Spacing.sm)
    }

    /// The film's own picture, large, like the cover in a music player.
    private var cover: some View {
        let url = session.running.flatMap { model.imageURL(for: $0, maxHeight: 900, portrait: true) }
        // The frame decides, not the picture: an episode without a poster brings a landscape still, which filled the height
        // and made the whole screen wider than the phone.
        return Color.clear
            .aspectRatio(2 / 3, contentMode: .fit)
            .overlay { NetworkImage(url: url) }
            .clipShape(RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
            .shadow(color: .black.opacity(0.45), radius: 24, y: 12)
            .frame(maxHeight: wide ? 420 : 320)
            .padding(.horizontal, mass.page)
    }
    private var header: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.lg) {
            VStack(alignment: .leading, spacing: SwiftlyPending.playerTitleGap) {
                Text(verbatim: title)
                    .font(.app(size: mass.head, weight: .semibold))
                    .lineLimit(1)
                Label {
                    Text("Läuft auf „\(session.deviceName ?? "")“")
                } icon: {
                    Image(icon: session.devicesCharacter, size: 13)
                }
                .font(Theme.small)
                .foregroundStyle(Theme.fontQuiet)
            }
            .foregroundStyle(Theme.font)
            Spacer(minLength: 0)
            BarTop(close: close) { EmptyView() }
        }
        .padding(.leading, mass.headLeading)
        .padding(.trailing, mass.headTrailing)
        .padding(.top, mass.headTop)
    }

    #endif

    private func take(_ fresh: RemoteSession) {
        asked = nil
        sample = (fresh.state?.spot ?? 0, .now)
    }

    private func transport(_ now: Double) -> some View {
        let back = model.backSeconds, forward = model.forwardSeconds
        func arrow(_ base: String, _ seconds: Int) -> (symbol: String, seconds: Int) {
            AppIcon.asset(for: base) != nil ? (base, seconds) : ("\(base).\(seconds)", 0)
        }
        let b = arrow("gobackward", back), f = arrow("goforward", forward)
        return SwiftlyPlayerTransport(
            mode: .video, compact: true, running: !paused,
            backSymbol: b.symbol, backSeconds: b.seconds, forwardSymbol: f.symbol, forwardSeconds: f.seconds,
            tickBack: 0, tickForward: 0,
            labels: (Text("\(back) Sekunden zurück"), Text("Anhalten"), Text("Abspielen"), Text("\(forward) Sekunden vor")),
            icon: playerIcon,
            onBack: { seek(now - Double(back)) },
            onToggle: toggle,
            onForward: { seek(now + Double(forward)) })
        .appParts()
    }

    #if os(tvOS)
    private var timeRowDevice: SwiftlyDevice { .current }
    #else
    private var timeRowDevice: SwiftlyDevice { .phone }
    #endif

    private func footer(_ now: Double) -> some View {
        VStack(alignment: .leading, spacing: mac ? SwiftlyTokens.Spacing.xl : SwiftlyTokens.Spacing.md) {
            SwiftlyPlayerTimeRow(device: timeRowDevice, elapsed: PlayTime.text(now), held: dragged != nil,
                                 share: duration > 0 ? min(max(now / duration, 0), 1) : 0,
                                 previewImage: nil, chapterName: "", previewTime: PlayTime.text(now)) {
                Text(verbatim: "\u{2212}" + PlayTime.text(max(duration - now, 0))).lineLimit(1)
            } scrubber: {
                SwiftlyPlayerScrubber(
                    position: Binding(get: { dragged ?? now }, set: { dragged = $0 }), duration: max(duration, 1),
                    notches: [], hitTop: 0, accent: Theme.accent, label: Text("Abspielstelle"),
                    // One piece over the whole length: the scrubber draws its bar piece by piece, and with none there was
                    // no bar at all between the two times (seen in the Mac window, 12.12.).
                    spokenValue: PlayTime.text(now), pieces: { _ in [SwiftlyPlayerPiece(from: 0, until: max(duration, 1))] },
                    snap: { _, _ in nil },
                    onActive: { active in
                        if !active, let target = dragged { seek(target); dragged = nil }
                    })
            }
            .appParts()
            #if !os(tvOS)
            // The one clear choice of this screen, a full button.
            Button {
                continueHere()
            } label: {
                Label(String(localized: "Hier weiterschauen"), icon: "iphone")
            }
            .buttonStyle(.primary(loading: false))
            .accessibilityIdentifier("remote-continue-here")
            #endif
        }
        .padding(.horizontal, mass.page)
        .padding(.bottom, mac ? SwiftlyTokens.Spacing.cardGap : SwiftlyTokens.Spacing.lg)
    }

    private func continueHere() {
        #if os(tvOS)
        here()
        return
        #else
        close()
        // After the sheet has gone back into the bar, so the player does not open over a closing cover.
        let session = session
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(600))
            takeover.continueHere = session
        }
        #endif
    }

    private func toggle() {
        let pause = !paused
        asked = pause
        // The clock stops or runs on from where it stands now.
        sample = (position(at: .now), .now)
        let id = sessionID
        Task {
            do { try await takeover.owner?.remoteServer?.foreignCommand(pause ? .halt : .proceed, an: id) }
            catch { asked = nil }
        }
    }

    private func seek(_ seconds: Double) {
        let target = min(max(seconds, 0), duration > 0 ? duration : seconds)
        sample = (target, .now)
        let id = sessionID
        Task { try? await takeover.owner?.remoteServer?.foreignSeek(to: target, an: id) }
    }
}
