import JellyfinKit
import StoreKit
import SwiftlyDesign
import SwiftUI

struct RootView: View {
    @State private var model = AppModel.only
    #if os(iOS)
    /// Apple's own rating prompt. When it appears is decided by
    /// `RatingQuestion` in the package; Apple shows it at most three times a
    /// year.
    @Environment(\.requestReview) private var rate
    #endif
    /// The one-time hint to the Discord, after the fifth title.
    @State private var discordSheet = false

    /// Read only here. Views query `\.wide` so the rule lives in one place
    /// and not in every view.
    @Environment(\.horizontalSizeClass) private var widthClass

    private var wide: Bool { widthClass == .regular && Theme.roomy }

    @State private var windowHeightValue: CGFloat = 0
    #if targetEnvironment(macCatalyst)
    /// **The Mac keeps what the window's size means, not the size.** A window drag reports a new width every few points; a
    /// root that held them re-evaluated its whole body each time. Only the two answers the root needs are kept
    /// (upright or sideways, broad enough for the wide header), so a drag invalidates the root when one of them flips.
    private struct WindowShape: Equatable { var portrait = false; var broad = false }
    @State private var windowShape = WindowShape()
    #endif
    private var windowPortraitNow: Bool {
        #if targetEnvironment(macCatalyst)
        windowShape.portrait
        #else
        windowHeightValue > windowWidthValue
        #endif
    }
    private var windowBroadNow: Bool {
        #if targetEnvironment(macCatalyst)
        windowShape.broad
        #else
        windowWidthValue >= Theme.landscapeHeaderOffWidth
        #endif
    }
    /// Width the system keeps at the right edge (the Duo's status column), measured.
    @State private var trailingInset: CGFloat = 0

    /// Measured window width. The size class alone says nothing about whether
    /// a button row fits side by side.
    @State private var windowWidthValue: CGFloat = 0

    /// The app shares the screen: iPadOS' traffic lights then lie on our top
    /// left corner. See `WindowButtons`.
    private var inWindow: Bool {
        #if targetEnvironment(macCatalyst)
        false   // the Mac's traffic lights sit in the window's own title bar (`WindowButtons.inWindow`)
        #else
        WindowButtons.inWindow(windowWidthValue: windowWidthValue)
        #endif
    }

    /// Which of the three roots stands (the cross-fade's key; names and versions inside a phase do not count).
    private var phaseStage: Int {
        switch model.phase {
        case .disconnected, .connecting: 0
        case .needsLogin: 1
        case .ready: 2
        }
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            // **Start is built under the hello page, which leaves only once Start stands** (Pruefer iPad E18, measured: ~0.4 s
            // of empty ground between "Hallo, <Name>" and Start, the time MainView needs for its first frame). The first-start
            // flow stays one view (so its hello page keeps its state) on top of Start for `handOverHold`, then fades.
            if case let .needsLogin(serverName, version) = model.phase {
                LoginView(model: model, serverName: serverName, version: version)
                    .transition(.opacity)
            }
            if case .ready = model.phase {
                MainView(model: model)
                    .transition(.opacity)
            }
            if phaseStage == 0 || model.handOverHold {
                AccountsUnreadableGate(model: model) { FirstStartView(model: model) }
                    .allowsHitTesting(phaseStage == 0)
                    .transition(.opacity)
                    .zIndex(1)
            }
        }
        #if targetEnvironment(macCatalyst)
        .modifier(MacScale())
        #endif
        .swiftlyAnimation(SwiftlyMotion.standard, value: phaseStage)
        .swiftlyAnimation(SwiftlyMotion.standard, value: model.handOverHold)
        // **Once at the root, not on every tile.** A setting decides which tile
        // shows its progress bar, and the 33 call sites passing `progress:`
        // through should not have to know about it. It is read where the bar is
        // created. See `EnvironmentValues.progressOnTiles`.
        .environment(\.progressOnTiles, model.progressOnTiles)
        .environment(\.swiftlyTileShowsProgress, model.progressOnTiles)
        #if os(iOS)
        .modifier(WhoWatchesAtLaunch(model: model, wide: wide))
        #endif
        .insecureServerAlert(model.insecureAsk) { model.insecureAnswer($0) }
        .environment(\.watchlistShown, model.watchlistShown)
        // How far the big player is open: only the page content recedes under it (`.swiftlyRecedesForPlayer()`).
        .swiftlyPlayerPresentationRoot()
        // The blur veils stay out of the cold start's first frames and come up once the page stands (`SwiftlyVeilGate`).
        .onChange(of: model.phase, initial: true) { _, now in
            switch now {
            case .ready: SwiftlyVeilGate.shared.releaseAfterFirstFrame()
            case .connecting: break
            default: SwiftlyVeilGate.shared.release()
            }
        }
        .environment(\.liveTvShown, model.liveTvInBar)
        #if SWIFTLY_SHARE && os(iOS)
        // Kept until the main page can show it (`MainView`), also when the link started the app.
        .onOpenURL { ScannedCode.shared.came($0) }
        #endif
        #if os(iOS)
        .task(id: model.session?.accountKey) { await model.refreshLiveTv() }
        // **Only after the player, and with a beat of delay.** The prompt comes
        // when someone has just finished watching something, not in the middle
        // of playback and not at launch.
        //
        // **Only once the player is closed.** Switching to the next episode
        // counts the title while the player stays open; before, the prompt then
        // appeared 1.5 s later over the running episode.
        .onChange(of: model.ratingDue && !model.playerOpen) { _, now in
            guard now else { return }
            model.ratingDue = false
            Task {
                try? await Task.sleep(for: .seconds(1.5))
                guard !model.playerOpen else { model.ratingDue = true; return }
                // One big ask per session: after the gift or What's New, not this time.
                guard !GiftFlow.shared.bigAskShown else { return }
                GiftFlow.shared.noteBigAsk()
                rate()
            }
        }
        #endif
        .onChange(of: model.discordHintDue && !model.playerOpen) { _, now in
            guard now else { return }
            model.discordHintDue = false
            Task {
                try? await Task.sleep(for: .seconds(1.5))
                guard !model.playerOpen else { model.discordHintDue = true; return }
                guard !GiftFlow.shared.bigAskShown else { return }
                GiftFlow.shared.noteBigAsk()
                discordSheet = true
            }
        }
        .overlay { DiscordHint(opened: $discordSheet) }
        // "Support Swiftly": the sheet and when to ask, see `SupportPresentation`.
        .supportPresentation(model: model)
        // The Halloween gift and "What's new": one sheet, see `GiftFlow`.
        .giftPresentation(model: model)
        // Connect, sign in, main view is a change of area, not a system default.
        // `.default` was the last motion in the app without a token; now the
        // same curve as every tab switch.
        .animation(Theme.sectionSwitch, value: model.phase)
        // No app-wide cap on the type size: text that flows (descriptions, rows, sheets, page titles) follows the system
        // up to AX5. Parts built on fixed heights (tiles 112 x 168, bar 54, buttons 44) cap themselves at their own root
        // with `swiftlyFixedHeightType()`.
        // Apple TV keeps the cap on the whole app until its screens get the same treatment.
        #if os(tvOS)
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        #endif
        // There is no light theme: the design is built for dark.
        .preferredColorScheme(.dark)
        .tint(Theme.accent)
        #if targetEnvironment(macCatalyst)
        // Pages and sheets that say nothing about their bars: with a mouse the Mac would draw them all the time. A long menu
        // still asks for its own (`MenuBox`).
        .swiftlyNoScrollBars()
        .onGeometryChange(for: WindowShape.self) {
            WindowShape(portrait: $0.size.height > $0.size.width, broad: $0.size.width >= Theme.landscapeHeaderOffWidth)
        } action: { windowShape = $0 }
        #else
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { new in
            windowWidthValue = new
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { new in
            windowHeightValue = new
        }
        #endif
        .environment(\.screenTopGap, windowWidthValue >= 0 ? Theme.outerScreenTopGap : 0)
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.trailing } action: { trailingInset = $0 }
        .environment(\.wide, wide)
        // The status column only exists on the closed Duo (an upright phone); a notched iPhone held sideways has the same
        // trailing inset (the notch side) and must keep the page, not get the bar in it.
        #if os(iOS)
        // The rails run under the status column: closed, they fade out on the veil; open (inner display), they run on to the edge.
        .environment(\.swiftlyRailTrailingRoom, (!wide && trailingInset > 40 && windowPortraitNow) || (wide && Theme.innerDisplay) ? trailingInset : 0)
        .environment(\.swiftlyRailTrailingFade, false)
        #endif
        .environment(\.statusColumn, !wide && trailingInset > 40 && windowPortraitNow ? trailingInset : 0)
        .environment(\.broad, wide && windowBroadNow)
        .environment(\.windowButtons, inWindow)
        .environment(\.windowPortrait, windowPortraitNow)
    }
}

// MARK: - Sign in

/// Second step: who is watching.
///
/// Jellyfin hands out the public users without sign-in. Offering them as
/// images, instead of making people type a name the server already knows,
/// is the real difference from before.
struct LoginView: View {
    let model: AppModel
    let serverName: String
    let version: String
    /// Opened as a sheet from the profile: the same server, one more account.
    /// There is then no way to another server, and the sheet must be able to
    /// close itself.
    var moreAccount = false
    /// No longer needed when adding: the page goes back by itself. Remains for
    /// sign-in at the root, which has no back.
    var done: () -> Void = {}

    @Environment(\.dismiss) private var close

    @State private var user = ""
    @State private var password = ""
    @State private var knownOnes: [PublicUser] = []
    @State private var images: [String: URL] = [:]
    @State private var quickConnect = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                header
                if !knownOnes.isEmpty { choice }
                fields
                if model.can(.quickConnect) { quickConnectDistance }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            .frame(maxWidth: Theme.formWidth)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        // **When adding, the bar carries the way back at the top.**
        //
        // There was "Cancel" at the bottom, needed while the view came as a
        // sheet. As a pushed page it has the same way back at the top as every
        // subpage, and two ways back are one too many. At the root the row stays:
        // there is no back, only the way to another server.
        .safeAreaInset(edge: .top, spacing: 0) {
            if moreAccount {
                SubpageHeader(title: String(localized: "Konto hinzufügen")) {
                    close()
                } right: { EmptyView() }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if !moreAccount {
                Button("Anderer Server") { model.signOut() }
                    .buttonStyle(Theme.PressRow())
                    // 12 Regular from the scale; 13 Regular is not in it.
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .padding(.bottom, SwiftlyTokens.Spacing.xl)
            }
        }
        #if os(iOS)
        // Only when adding: at the root there is no bar to get in the way, and
        // `SwipeBack` would have nothing to swipe back to.
        .toolbar(moreAccount ? .hidden : .automatic, for: .navigationBar)
        #endif
        // **Whoever shows the sheet also closes it.** After adding it would
        // otherwise stay and it looked as if nothing happened.
        //
        // `accountSwitch` rises exactly when someone was already signed in, i.e.
        // when adding and not on first sign-in. And **only without an error
        // message**: otherwise closing swallows it.
        .onChange(of: model.accountSwitch) { _, _ in
            guard moreAccount, model.errorMessage == nil else { return }
            close()
        }
        .task {
            knownOnes = await model.publicUser()
            images = await model.imageAddresses(knownOnes)
            // With exactly one account there is nothing to choose. Making people type
            // the name anyway, and leaving the sign-in button gray until then, is a
            // hurdle without purpose.
            if knownOnes.count == 1, user.isEmpty {
                user = knownOnes[0].name
            }
        }
        // lint-components: allow the quick-connect sign-in is a full-screen flow; the package has no full-screen host
        .fullScreenCover(isPresented: $quickConnect) {
            QuickConnectLogin(model: model)
        }
    }

    /// "Another account" on a connected Emby is this page too; the first sign-in on
    /// this page is always Jellyfin.
    private var kindName: String {
        (moreAccount ? model.session?.serverKindName : nil) ?? ServerKind.jellyfin.displayName
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Circle().fill(Theme.accent).frame(width: 7, height: 7)
                Text("Verbunden · \(kindName) \(version)")
                    // The scale's info grade, 12 Regular. Before it was a literal.
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
            }
            Text(serverName)
                .font(Theme.title)
                .foregroundStyle(Theme.font)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.xl)
    }

    private var choice: some View {
        VStack(alignment: .leading, spacing: 0) {
            GroupsTitle(text: "Wer schaut?")
            ScrollView(.horizontal) {
                HStack(spacing: SwiftlyTokens.Spacing.lg) {
                    ForEach(knownOnes) { person in
                        Button { user = person.name } label: {
                            AccountCharacter(name: person.name,
                                         image: images[person.id],
                                         selected: user == person.name)
                        }
                        .buttonStyle(Theme.PressRow())
                    }
                }
                
            }
            .swiftlyNoScrollBars()
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    private var fields: some View {
        VStack(spacing: SwiftlyTokens.Spacing.sm) {
            SwiftlyField.app(text: $user, symbol: "person",
                             placeholder: "Benutzername", kind: .username)
            SwiftlyField.app(text: $password, symbol: "lock",
                             placeholder: "Passwort", secret: true,
                             kind: .password, onSubmit: signIn)

            // The same reason as above: the button stays.
            do {
                Button(model.isWorking ? "Anmelden…" : "Anmelden", action: signIn)
                    .buttonStyle(.primary())
                    .padding(.top, SwiftlyTokens.Spacing.sm)
                    .disabled(model.isWorking)
                    .disabled(user.isEmpty)
            }

            if let error = model.errorMessage {
                Text(error)
                    .font(Theme.small)
                    .foregroundStyle(Theme.error)
                    .multilineTextAlignment(.center)
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.pageWide)
    }

    /// Equal rank, not hidden: a password with special characters is hard to
    /// type on a glass screen.
    private var quickConnectDistance: some View {
        VStack(spacing: SwiftlyTokens.Spacing.page) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Rectangle().fill(Theme.line).frame(height: 1)
                Text("oder")
                    // The scale's info grade, 12 Regular. Before it was a literal.
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                Rectangle().fill(Theme.line).frame(height: 1)
            }
            Button {
                quickConnect = true
            } label: {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Image(icon: "tv")
                        .accessibilityHidden(true)
                    Text("Mit Quick Connect anmelden")
                }
            }
            .buttonStyle(.secondary(accent: true))
        }
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    private func signIn() {
        guard !user.isEmpty else { return }
        Task { await model.login(username: user, password: password) }
    }
}

// MARK: - Bibliotheken


#if targetEnvironment(macCatalyst)
/// **The Mac's own size step between "Scale to iPad" (77 %) and "Optimize for Mac" (100 %).** 77 % is a bit too
/// small, 100 % too big. The app is laid out in a window `1 / factor` larger and drawn
/// `factor` smaller, so everything (type, tiles, bars) follows by one number. The window's own safe area (the title bar)
/// is handed on in the scaled measure.
struct MacScale: ViewModifier {
    static let factor: CGFloat = 0.88
    @State private var inset = EdgeInsets()
    /// Where the window's content starts on screen: negative in full screen, where the hidden title bar's strip lies above the
    /// visible edge and the page would be cut off there.
    @State private var up: CGFloat = 0
    func body(content: Content) -> some View {
        let f = Self.factor
        ZStack {
            // Measured where the safe area still applies; the scaled copy below ignores it.
            Color.clear.onGeometryChange(for: EdgeInsets.self) { $0.safeAreaInsets } action: { inset = $0 }
            Color.clear.onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { up = $0 }
            MacTopRoom.Probe().allowsHitTesting(false)
            GeometryReader { geo in
                content
                    .environment(\.swiftlyGlobalScale, f)
                    .safeAreaPadding(EdgeInsets(top: inset.top / f, leading: inset.leading / f,
                                                bottom: inset.bottom / f, trailing: inset.trailing / f))
                    // Full screen: the system hides the title bar's strip and reports no room for it; the same 32 pt stay free on top
                    // so the search row and the sidebar stand where they do in the window. A real margin, since the
                    // pages place their top rows by their own safe-area rules.
                    .frame(width: geo.size.width / f, height: geo.size.height / f)
                    .scaleEffect(f, anchor: .topLeading)
                    .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
                    // **Dragging the window's edge is not an animation.** UIKit runs each size step of a Mac window inside an
                    // animation block, so every size-bound part of the page animated toward each new size. The new size is taken at once.
                    .transaction(value: geo.size) { $0.disablesAnimations = true }
            }
            .ignoresSafeArea()
        }
    }
}
#endif

#if targetEnvironment(macCatalyst)
/// **Full screen keeps the title bar's room**. In the window UIKit reports 32 pt of safe area on
/// top (the hidden title bar) and every page's header takes it; in full screen the window starts below the notch and UIKit
/// reports none, so the header stood at the very edge. The root controller gets the same 32 pt as additional safe area:
/// the pages' backgrounds still run to the top, only what respects the safe area (search row, sidebar rows, headers) moves.
enum MacTopRoom {
    /// The hidden title bar's height on screen.
    static let height: CGFloat = 32
    /// The additional room is whatever the system's own top inset lacks to 32 pt, recomputed whenever the safe area changes,
    /// so system plus additional stays 32 pt through the full-screen transition and the header never jumps.
    @MainActor static func apply(_ window: UIWindow?) {
        guard let window, let root = window.rootViewController else { return }
        let want = max(0, height - window.safeAreaInsets.top)
        if root.additionalSafeAreaInsets.top != want { root.additionalSafeAreaInsets.top = want }
    }

    /// A view with no picture that hears every safe-area change of its window and keeps the room right.
    struct Probe: UIViewRepresentable {
        final class Hear: UIView {
            override func safeAreaInsetsDidChange() { super.safeAreaInsetsDidChange(); MacTopRoom.apply(window) }
            override func didMoveToWindow() { super.didMoveToWindow(); MacTopRoom.apply(window) }
            override func layoutSubviews() { super.layoutSubviews(); MacTopRoom.apply(window) }
        }
        func makeUIView(context: Context) -> Hear { let v = Hear(); v.isUserInteractionEnabled = false; return v }
        func updateUIView(_ view: Hear, context: Context) {}
    }
}
#endif
