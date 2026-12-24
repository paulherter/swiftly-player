import JellyfinKit
import StoreKit
import SwiftlyDesign
import SwiftUI
import SwiftlyDesign

/// The same three states as on iPhone and TV, from the same `AppModel`. Only the
/// views behind them are specific to the Mac.
///
/// **No launch curtain.** The window shows the real page from its first frame; the
/// launch animation was removed on all Apple platforms.
struct RootView: View {
    @State private var model = AppModel.only
    /// Whether the keyboard focus mark shows; quiet until the first Tab, see ``KeyboardFocus``.
    @State private var keyboardFocus = KeyboardFocusMonitor()
    /// Apple's review prompt; `Community.kickoff` decides when.
    @Environment(\.requestReview) private var rate
    @State private var discordHint = false

    var body: some View {
        #if DEBUG
        // The halving: a bare scroll surface instead of the app when the environment
        // asks for it. See `BareSame`.
        if BareSame.demanded {
            BareSame()
        } else {
            shell
        }
        #else
        shell
        #endif
    }

    private var shell: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            switch model.phase {
            case .disconnected, .connecting:
                AccountsUnreadableGate(model: model) { MacFirstStart(model: model) }
            case let .needsLogin(serverName, version):
                SignInView(model: model, serverName: serverName, version: version)
            case .ready:
                MainView(model: model)
            }
        }
        .background(WindowLine())
        .insecureServerAlert(model.insecureAsk) { model.insecureAnswer($0) }
        // The system focus ring and our focus surfaces show only after Tab / arrows.
        .keyboardFocusMark(keyboardFocus.state)
        .onAppear { keyboardFocus.start() }
        #if DEBUG
        // Logs the frame cadence, development builds only, see `FrameTick`. A view with
        // no size that draws nothing.
        .background(ImageTickMeasure().frame(width: 0, height: 0))
        #endif
        .animation(Theme.timePage, value: model.phase)
        .macSupportPresentation(model: model)
        // The Halloween gift and "What's new": one sheet, as on iPhone (`GiftFlow`).
        .giftPresentation(model: model)
        // **Once at the root, not on every tile.** A setting decides which tile shows its
        // progress bar, and call sites that pass `progress:` along should not need to
        // know. It is read where the bar is created. See
        // `EnvironmentValues.progressOnTiles`.
        .environment(\.progressOnTiles, model.progressOnTiles)
        .environment(\.swiftlyTileShowsProgress, model.progressOnTiles)
        .environment(\.watchlistShown, model.watchlistShown)
        // **Only once the player is closed, with a short pause**, as on iPhone. An
        // episode change counts as the player being open.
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
        .onChange(of: model.discordHintDue && !model.playerOpen) { _, now in
            guard now else { return }
            model.discordHintDue = false
            Task {
                try? await Task.sleep(for: .seconds(1.5))
                guard !model.playerOpen else { model.discordHintDue = true; return }
                guard !GiftFlow.shared.bigAskShown else { return }
                GiftFlow.shared.noteBigAsk()
                withAnimation(Theme.leap) { discordHint = true }
            }
        }
        .overlay(alignment: .bottomTrailing) {
            if discordHint {
                DiscordHint { withAnimation(Theme.leap) { discordHint = false } }
                    .padding(Theme.edgeSpacing)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
            }
        }
    }
}

/// **Once per installation: a Discord invite.**
///
/// Shown after the fifth finished title (`Community.kickoff`), when the player
/// is closed. A card at the bottom right instead of a window: it covers nothing,
/// and the close button dismisses it for good.
struct DiscordHint: View {
    let close: () -> Void
    @Environment(\.openURL) private var open

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            HStack(alignment: .firstTextBaseline) {
                Text("Swiftly hat einen Discord")
                    .font(Theme.listTitle)
                    .foregroundStyle(Theme.font)
                Spacer(minLength: 8)
                Button(action: close) {
                    Image(icon: "xmark")
                        .font(Theme.small.weight(.semibold))
                        .foregroundStyle(Theme.fontQuiet)
                        .frame(width: 24, height: 24)
                        .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                .accessibilityLabel(Text("Schließen"))
            }
            Text("Da kannst du Fragen stellen und Fehler melden. Neue Builds stehen da auch zuerst.")
                .font(Theme.secondLine)
                .foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
            SwiftlyButton("Discord beitreten", symbol: "bubble.left.and.bubble.right") {
                open(Community.discord)
                close()
            }
            .padding(.top, SwiftlyTokens.Spacing.xs)
        }
        .padding(SwiftlyTokens.Spacing.lg)
        .frame(width: 320, alignment: .leading)
        // No shadow anywhere.
        .background {
            let form = RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous)
            form.fill(Theme.raised).overlay { form.strokeBorder(Theme.margin, lineWidth: 1) }
        }
    }
}

// MARK: - Sign in

struct SignInView: View {
    let model: AppModel
    let serverName: String
    let version: String

    @State private var user = ""
    @State private var passphrase = ""
    /// Shown only when the server has Quick Connect switched on.
    @State private var quickConnectOffered = false
    /// Switched to the code. The flow starts only then; otherwise every visit to this
    /// page would fetch a code from the server that nobody needs.
    @State private var perCode = false
    @State private var state = QuickConnectModel()
    @FocusState private var inputField: Field?

    private enum Field { case user, passphrase }

    var body: some View {
        VStack(spacing: 0) {
            AppIconMark(height: 44)

            Text(serverName)
                .font(Theme.subpageTitle).tracking(Theme.lockSubpage)
                .foregroundStyle(Theme.font)
                .padding(.top, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm)
            Text(verbatim: "Jellyfin \(version)")
                .font(Theme.secondLine)
                .foregroundStyle(Theme.fontVeryQuiet)
                .padding(.top, SwiftlyTokens.Spacing.xs)

            if perCode { codePart } else { formSheet }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear { inputField = .user }
        .task { quickConnectOffered = await model.quickConnectOffered() }
        // The code is fetched only when someone switches to it.
        .task(id: perCode) { if perCode { await state.newStart(model) } }
        .onDisappear { state.halt() }
        .onChange(of: state.released) { _, new in
            guard let new else { return }
            Task { await model.signInWithQuickConnect(new) }
        }
    }

    @ViewBuilder
    private var formSheet: some View {
        InputRow(text: $user, symbol: "person",
                     placeholder: String(localized: "Benutzername")) { inputField = .passphrase }
            .frame(width: Theme.formWidth)
            .padding(.top, SwiftlyTokens.Spacing.pageWide)
            .focused($inputField, equals: .user)

        InputRow(text: $passphrase, symbol: "lock", secret: true,
                     placeholder: String(localized: "Passwort"), completion: signIn)
            .frame(width: Theme.formWidth)
            .padding(.top, SwiftlyTokens.Spacing.sm)
            .focused($inputField, equals: .passphrase)

        if let error = model.errorMessage {
            Text(error)
                .font(Theme.secondLine)
                .foregroundStyle(Theme.warning)
                .multilineTextAlignment(.center)
                .frame(width: Theme.formWidth)
                .padding(.top, SwiftlyTokens.Spacing.md)
        }

        // As wide as the fields, like "Verbinden" on the page before.
        SwiftlyButton("Anmelden", symbol: "arrow.right",
                   action: signIn)
            .frame(width: Theme.formWidth)
            .padding(.top, SwiftlyTokens.Spacing.xl)
            .disabled(user.isEmpty || model.isWorking)
            .opacity(user.isEmpty ? 0.4 : 1)

        // **A second path of equal rank, as on iPhone and in "Server hinzufügen".**
        // Whoever is signed in on the TV approves the code there and types no
        // password here.
        if quickConnectOffered {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Rectangle().fill(Theme.line).frame(height: 1)
                Text("oder")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                Rectangle().fill(Theme.line).frame(height: 1)
            }
            .frame(width: Theme.formWidth)
            .padding(.top, SwiftlyTokens.Spacing.lg)

            SwiftlyButton("Mit Quick Connect anmelden", symbol: "rectangle.and.text.magnifyingglass", style: .secondary(accent: true)) { perCode = true }
                .frame(width: Theme.formWidth)
                .padding(.top, SwiftlyTokens.Spacing.lg)
        }
    }

    /// **In the window, not as a sheet**, as in "Server hinzufügen": the server name
    /// above stays visible, and it says where the code signs in.
    @ViewBuilder
    private var codePart: some View {
        QuickConnectCode(state: state,
                         hint: "Gib diesen Code in Jellyfin auf einem Gerät ein, an dem du schon angemeldet bist.")
            .frame(width: Theme.formWidth)

        if let error = model.errorMessage {
            Text(error)
                .font(Theme.secondLine)
                .foregroundStyle(Theme.warning)
                .multilineTextAlignment(.center)
                .frame(width: Theme.formWidth)
                .padding(.top, SwiftlyTokens.Spacing.md)
        }

        SwiftlyButton("Lieber Name und Passwort", symbol: "person", style: .secondary(accent: true)) {
            state.halt()
            perCode = false
        }
        .frame(width: Theme.formWidth)
        .padding(.top, SwiftlyTokens.Spacing.xl)
    }

    private func signIn() {
        guard !user.isEmpty else { return }
        Task { await model.login(username: user, password: passphrase) }
    }
}

// MARK: - Input field

/// A custom field instead of `TextField` with the system frame, which brings a
/// light surface and its own corner on the Mac. The border is a hairline at white
/// 12 %, corner radius 10, the same values as on iPhone.
// lint-components: allow own hover/press visual, no package part mode yet (see report)
struct InputRow: View {
    @Binding var text: String
    let symbol: String
    var secret = false
    let placeholder: String
    var completion: () -> Void = {}
    /// An eye at the right edge of a secret field: shown or hidden, nothing else.
    var eye = false

    @FocusState private var inside: Bool
    @State private var revealed = false

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            // Character 17 in a 20-wide column.
            Image(icon: symbol)
                .font(Theme.categoryLarge.weight(.regular))
                .foregroundStyle(Theme.fontVeryQuiet)
                .frame(width: 20)
                .accessibilityHidden(true)

            Group {
                if secret {
                    if revealed {
                        // lint-components: allow sign-in field with an eye button, not a search field
                        TextField("", text: $text, prompt: slot) // secure-swap-ok: the eye keeps the same binding
                    } else {
                        SecureField("", text: $text, prompt: slot) // secure-swap-ok: the eye keeps the same binding
                    }
                } else {
                    // lint-components: allow sign-in field with an eye button, not a search field
                    TextField("", text: $text, prompt: slot)
                }
            }
            .textFieldStyle(.plain)
            .font(Theme.body)
            .foregroundStyle(Theme.font)
            .focused($inside)
            .onSubmit(completion)
            if secret && eye {
                Button { revealed.toggle() } label: {
                    Image(icon: revealed ? "eye.slash" : "eye").foregroundStyle(Theme.fontVeryQuiet)
                }
                .buttonStyle(Theme.PressButton())
                .accessibilityLabel(Text(revealed ? "Passwort verbergen" : "Passwort zeigen"))
            }
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.md)
        .frame(height: 38)
        .background(Theme.area,
                    in: RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
        // **No focus ring.** An accent border at 50 % opacity made focus depend on colour
        // alone. Instead the stroke width shows where you are typing: 2 instead of 1,
        // same colour.
        .overlay(RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous)
            .strokeBorder(Theme.margin, lineWidth: inside ? 2 : 1))
        .animation(Theme.timeFloat, value: inside)
    }

    private var slot: Text {
        Text(verbatim: placeholder).foregroundColor(Theme.fontVeryQuiet)
    }
}
