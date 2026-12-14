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

    private var wide: Bool { widthClass == .regular && Theme.roomy && !openedUpright }

    /// Duo opened and held upright: the phone layout with the bar at the bottom.
    /// Landscape (and the closed Duo) keeps the bar on the right.
    private var openedUpright: Bool {
        Theme.innerDisplay && windowHeightValue > windowWidthValue && windowWidthValue > 0
    }
    @State private var windowHeightValue: CGFloat = 0

    /// Measured window width. The size class alone says nothing about whether
    /// a button row fits side by side.
    @State private var windowWidthValue: CGFloat = 0
    /// Duo: width the system keeps free at the right edge for its status column.
    @State private var trailingInset: CGFloat = 0


    /// The app shares the screen: iPadOS' traffic lights then lie on our top
    /// left corner. See `WindowButtons`.
    private var inWindow: Bool {
        WindowButtons.inWindow(windowWidthValue: windowWidthValue)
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
                FirstStartView(model: model)
                    .allowsHitTesting(phaseStage == 0)
                    .transition(.opacity)
                    .zIndex(1)
            }
        }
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
        .environment(\.liveTvShown, model.liveTvOn)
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
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { new in
            windowWidthValue = new
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { new in
            windowHeightValue = new
        }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.trailing } action: { new in
            trailingInset = new
            #if DEBUG
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveMeasure") { print("[LiveMeasure] root trailingInset \(new) upright \(openedUpright) wide \(wide) class \(String(describing: widthClass)) roomy \(Theme.roomy) idiom \(UIDevice.current.userInterfaceIdiom.rawValue)") }
            #endif
        }
        .environment(\.wide, wide)
        // The Duo's status column only exists on an upright phone; a notched iPhone held sideways has the same 62 pt
        // trailing inset (the notch side) and must keep the page, not get the symbol bar in it.
        .environment(\.duoColumn, trailingInset > 40 && !openedUpright && windowHeightValue > windowWidthValue)
        .environment(\.broad, wide && windowWidthValue >= Theme.landscapeHeaderOffWidth)
        .environment(\.windowButtons, inWindow)
        .environment(\.windowPortrait, windowHeightValue > windowWidthValue)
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
            .scrollIndicators(.hidden)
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

