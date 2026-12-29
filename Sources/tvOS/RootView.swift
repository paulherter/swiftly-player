import JellyfinKit
import SwiftlyDesign
import SwiftUI

/// Entry point: enter server, sign in, then the app. Same flow and state holder as
/// on iPhone, with an interface for three metres. There is no launch curtain: the
/// real page is the first frame after the system launch screen.
struct RootView: View {
    @State private var model = AppModel.only
    /// The one-time Discord hint, after the fifth title.
    @State private var discordHint = false
    /// The profile picker above the blurred home page. **Decided once, when the process
    /// starts**: a return from the background, a switch or a sign-in never opens it.
    @State private var pickerOpen: Bool
    /// "Das Profil gibts nicht mehr": the chosen account vanished while the picker was open.
    @State private var pickerNotice: String?

    init() {
        let model = AppModel.only
        _pickerOpen = State(initialValue: ProfilePickerRule.opensAtLaunch(
            ready: model.phase == .ready, accounts: model.accounts.count))
    }

    /// Closes the picker with nothing animated: under the still image of the account
    /// switch, or straight into the active profile.
    private func closePicker() {
        guard pickerOpen else { return }
        var without = Transaction()
        without.disablesAnimations = true
        withTransaction(without) { pickerOpen = false }
    }

    /// Proof hook: `-SwiftlyPlexPinKeys` opens the sign-in flow even with a stored account (DEBUG only).
    private static var pinProofPhase: AppModel.Phase? {
        #if DEBUG
        ProcessInfo.processInfo.arguments.contains("-SwiftlyPlexPinKeys") ? .disconnected : nil
        #else
        nil
        #endif
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()

            switch Self.pinProofPhase ?? model.phase {
            case .disconnected, .connecting:
                AccountsUnreadableGate(model: model) { TVFirstStartView(model: model) }
            case let .needsLogin(serverName, version):
                SignInView(model: model, serverName: serverName, version: version)
            case .ready:
                MainView(model: model, entry: model.entry)
                    // A new sign-in starts at Start: SwiftUI keeps the page of the account that signed out until the next one
                    // stands, and would show it again as it was left, with the profile open.
                    .id(model.entry)
                    // **Blur from the first frame**, never animated: a radius animation
                    // would run on the main thread while the home page builds.
                    // Not `opaque`: it clips to the safe area and left a hard dark band in
                    // the overscan margin. Faded edges land on the dark base instead.
                    // No material, no glass.
                    .blur(radius: pickerOpen ? 60 : 0)
                    .overlay {
                        if pickerOpen { Theme.reason.opacity(0.6).ignoresSafeArea() }
                    }
                    // Neither focus nor VoiceOver reach the page below; its Menu handler
                    // stays silent, so Menu leaves to the Home Screen.
                    .disabled(pickerOpen)
                    .accessibilityHidden(pickerOpen)
                    .animation(nil, value: pickerOpen)
                if pickerOpen {
                    ProfilePicker(model: model) {
                        pickerNotice = String(localized: "Das Profil gibts nicht mehr. Du bist bei \(model.session?.userName ?? "").")
                        closePicker()
                    }
                }
            }
        }
        .overlay(alignment: .top) {
            if let pickerNotice {
                SwiftlyToast(text: pickerNotice) { self.pickerNotice = nil }
                    .padding(.top, Theme.barBottom + 20)
            }
        }
        // "What's new" and the gift wait until somebody is chosen (`GiftFlow`).
        .onChange(of: pickerOpen, initial: true) { _, open in GiftFlow.shared.picker(open: open) }
        // The press in the picker: the still image lies on top by now, the picker goes
        // away underneath it.
        .onChange(of: AccountSwitchTransition.shared.back) { _, _ in closePicker() }
        // A Top Shelf item belongs to the last profile; asking and then ignoring the answer
        // would be wrong.
        .onOpenURL { _ in closePicker() }
        .onChange(of: model.accounts.count) { _, count in
            if count < ProfilePickerRule.minimum { closePicker() }
        }
        .animation(Theme.motion(.default), value: model.phase)
        // Focus may find nothing in its first pass while the picker, a sign-in screen or a skeleton is up; see `TVFocusGuard`.
        .tvFocusGuard("root", key: RootFocusKey(picker: pickerOpen, phase: model.phase))
        // Once at the root, not on every tile. A setting decides which tile shows its progress bar, and call sites that pass `progress:` should not need to know. It is read where the bar is made; see `EnvironmentValues.progressOnTiles`.
        .environment(\.progressOnTiles, model.progressOnTiles)
        .environment(\.swiftlyTileShowsProgress, model.progressOnTiles)
        .insecureServerAlert(model.insecureAsk) { model.insecureAnswer($0) }
        .environment(\.watchlistShown, model.watchlistShown)
        // No light theme: the design is built for dark, which is the rule on tvOS anyway.
        .preferredColorScheme(.dark)
        .tint(Theme.accent)
        // Only once the player is closed. tvOS has no rating prompt; the Discord hint comes once, as a code to scan. Back dismisses it for good.
        .onChange(of: model.discordHintDue && !model.playerOpen) { _, now in
            guard now else { return }
            model.discordHintDue = false
            Task {
                try? await Task.sleep(for: .seconds(1.5))
                guard !model.playerOpen else { model.discordHintDue = true; return }
                discordHint = true
                GiftFlow.shared.noteBigAsk()
            }
        }
        .fullScreenCover(isPresented: $discordHint) {
            CodeHost(target: .discord) { discordHint = false }
        }
        .tvSupportPresentation(model: model)
        .tvGiftPresentation(model: model)
    }
}

/// What changes which screen can take focus at the root.
private struct RootFocusKey: Equatable {
    let picker: Bool
    let phase: AppModel.Phase
}

// MARK: - Input field

/// A custom field, literally.
/// On tvOS a `TextField` cannot be tinted: the system draws a white capsule with glow
/// and shadow, and neither `.textFieldStyle(.plain)` nor `.focusEffectDisabled()` removes it.
/// So the real field sits invisibly on top: it takes focus, brings up the system keyboard
/// and holds the text, while only what we draw is visible. It must not go fully to zero
/// opacity, or SwiftUI drops it from the focus chain.
/// `keyboardType` does not exist here (iOS and Catalyst only), so the kind of input is
/// given via `textContentType`.
struct InputField: View {  // lint-components: allow tv composer with own look, package tv mode pending (name shared with other platforms)
    let placeholder: LocalizedStringKey
    @Binding var text: String
    var safe = false
    var content: UITextContentType?
    /// A symbol before the text (the design's globe, person, lock) and the semibold "big" weight of the address field.
    var icon: String?
    var big = false
    /// Shows a password's characters instead of dots (the eye on the sign-in page).
    var reveal = false
    /// Focus set from outside. Search needs it: the keyboard should open as soon as the area is open, without first focusing the field.
    var outer: FocusState<Bool>.Binding?
    var completion: () -> Void = {}

    @FocusState private var inner: Bool

    private var bound: FocusState<Bool>.Binding { outer ?? $inner }
    private var focus: Bool { bound.wrappedValue }

    var body: some View {
        ZStack(alignment: .leading) {
            RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous)
                .fill(focus ? Theme.focusWhite : Theme.raised)


            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                if let icon { Image(icon: icon).font(.app(size: SwiftlyTokens.TV.Metrics.catFont, weight: .medium)).foregroundStyle(focus ? Theme.reason.opacity(0.55) : Theme.fontVeryQuiet) }  // lint-components: allow tv type role pending (Design)
                label.font(big ? .app(size: SwiftlyTokens.TV.Metrics.body, weight: .semibold) : Theme.body).lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.lg)

            // Invisible text, visible view. The real field sits behind the styled label. At 2 % opacity
            // its white system-size text still shimmered through; making only the text transparent
            // and keeping the layer opaque showed the background tvOS gives the field as a pill.
            // So both: the layer nearly invisible and the text transparent. It stays focusable, and
            // the visible text comes from `label`.
            inputField
                .foregroundStyle(.clear)
                .tint(.clear)
                .opacity(0.02)
                .padding(.horizontal, SwiftlyTokens.TV.Spacing.lg)
        }
        .frame(height: Theme.buttonHeight)
        .animation(Theme.focusAnimation, value: focus)
    }

    @ViewBuilder
    private var label: some View {
        if text.isEmpty {
            Text(placeholder)
                .foregroundStyle(focus ? Theme.reason.opacity(0.45) : Theme.fontVeryQuiet)
        } else {
            Text(safe && !reveal ? String(repeating: "\u{2022}", count: text.count) : text)
                .foregroundStyle(focus ? Theme.reason : Theme.font)
        }
    }

    @ViewBuilder
    private var inputField: some View {
        if safe {
            SecureField("", text: $text, onCommit: completion) // secure-swap-ok: `safe` is fixed for the life of the field, the dots are drawn by `label`
                .textContentType(content)
                .focused(bound)
        } else {
            TextField("", text: $text, onCommit: completion)
                .textContentType(content)
                .autocorrectionDisabled()
                .focused(bound)
        }
    }
}

// MARK: - Server

/// First step: where the server is. No mark above it (the TV icon picture carries the lettering, the home screen already shows the icon), and one sentence instead of heading plus label plus placeholder. The page is centred, so the question is the first line of the block and takes no gap above it.
struct ServerView: View {
    let model: AppModel
    /// An address another page already knows (Emby found a Jellyfin there).
    var presetAddress: String? = nil
    /// One step back to the picker; the Menu button does the same.
    var back: (() -> Void)? = nil
    @State private var address = ""
    /// "Advanced": custom headers for a service in front of the server.
    @State private var headers: [HeaderRow] = []
    @State private var found: [FoundServer] = []
    /// The address field: focus starts here, the first press of the remote opens the keyboard.
    @FocusState private var field: Bool

    var body: some View {
        VStack(spacing: 0) {
            Text("Wo steht dein Jellyfin-Server?")
                .font(Theme.body)
                .foregroundStyle(Theme.fontQuiet)

            InputField(placeholder: "tv.beispiel.de", text: $address,
                        content: .URL, outer: $field, completion: linkUp)
                .frame(width: TVSpec.formWidth)
                .padding(.top, TVSpec.serverFieldTop)

            Text("https:// kannst du weglassen.")
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
                .frame(width: TVSpec.formWidth, alignment: .leading)
                .padding(.top, TVSpec.serverHintTop)

            TVAdvanced(rows: $headers)
                .frame(width: TVSpec.formWidth, alignment: .leading)
                .padding(.top, TVSpec.serverAdvancedTop)

            HStack(spacing: TVSpec.onboardingButtonSpacing) {
                Button(model.phase == .connecting ? "Verbinden…" : "Verbinden",
                       action: linkUp)
                    .buttonStyle(.tv())
                    .disabled(address.isEmpty || model.phase == .connecting)
                if let back {
                    Button("Zurück", action: back)
                        .buttonStyle(.tv())
                }
            }
            .padding(.top, TVSpec.serverButtonTop)

            // No ring replacing the button. It keeps its place and says so in the label; otherwise the page jumps and where you pressed is lost.
            if let error = model.errorMessage, model.phase != .connecting {
                Text(error)
                    .font(Theme.body)
                    // `error`, not `warning`; see `Colors.swift`.
                    .foregroundStyle(Theme.error)
                    .multilineTextAlignment(.center)
                    .frame(width: TVSpec.messageWidth)
                    .padding(.top, TVSpec.serverErrorTop)
            }

            TVFoundServers(found: found) { server in
                address = server.address
                linkUp()
            }
            .frame(width: TVSpec.formWidth)
            .padding(.top, TVSpec.serverFoundTop)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        // Changing the address during the check cancels it.
        .onChange(of: address) { _, new in model.addressChanged(new) }
        .defaultFocus($field, true)
        .onAppear { if address.isEmpty, let presetAddress { address = presetAddress } }
        // Arriving from the kind picker the system still holds the pressed card, not the field; see `TVFocusGuard.refocus`.
        .tvFocusStart()
        // Menu is one step back when there is a picker before this page, else it leaves the app.
        .onExitCommand(perform: back)
        .serverSearch($found)
    }

    /// Button and the keyboard's send key meet here; a second send during the check is discarded by the model.
    private func linkUp() {
        guard !address.isEmpty else { return }
        model.connectStart(address, headers: headers.headers)
    }
}

// MARK: - Servers on the network

/// **The servers that answered on the local network**, as rows below the button.
/// Nothing while none has answered, so a network without a server shows the page
/// as before. A row is a choice like any setting row: the name, the address on the
/// right, the whole row takes focus.
struct TVFoundServers: View {
    let found: [FoundServer]
    let pick: (FoundServer) -> Void

    var body: some View {
        if !found.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                GroupsTitle(text: "Im Netzwerk gefunden")
                ForEach(found) { server in
                    Button { pick(server) } label: {
                        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                            Text(verbatim: server.name)
                            Spacer(minLength: 40)
                            Text(verbatim: server.shortAddress)
                                .tvRowInk(Theme.fontQuiet, quiet: true)
                        }
                    }
                    .buttonStyle(.tvRow())
                }
            }
        }
    }
}

// MARK: - Sign-in

/// Second step: user and password.
struct SignInView: View {
    let model: AppModel
    let serverName: String
    let version: String?

    @State private var user = ""
    @State private var passphrase = ""
    @State private var quickConnect = false

    var body: some View {
        VStack(spacing: 0) {
            Text(serverName)
                .font(Theme.rail)
                .foregroundStyle(Theme.font)

            if let version {
                Text("Jellyfin \(version)")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .padding(.top, TVSpec.loginVersionTop)
            }

            VStack(spacing: TVSpec.loginFieldSpacing) {
                InputField(placeholder: "Benutzername", text: $user,
                            content: .username)
                InputField(placeholder: "Kennwort", text: $passphrase,
                            safe: true, content: .password,
                            completion: signIn)
            }
            .frame(width: TVSpec.formWidth)
            .padding(.top, TVSpec.loginFieldsTop)

            Button(model.isWorking ? "Anmelden…" : "Anmelden", action: signIn)
                .buttonStyle(.tv())
                .disabled(user.isEmpty || model.isWorking)
                .padding(.top, TVSpec.loginButtonTop)

            if let error = model.errorMessage, !model.isWorking {
                Text(error)
                    .font(Theme.body)
                    // `error`, not `warning`; see `Colors.swift`.
                    .foregroundStyle(Theme.error)
                    .multilineTextAlignment(.center)
                    .frame(width: TVSpec.messageWidth)
                    .padding(.top, TVSpec.loginErrorTop)
            }

            HStack(spacing: TVSpec.loginSwitchSpacing) {
                // On TV the better way than the password field above, so it sits beside it as an equal, not in a submenu as on iPhone.
                if model.can(.quickConnect) {
                    Button("Quick Connect") { quickConnect = true }
                        .buttonStyle(.tv())
                }
                Button("Anderer Server") { model.signOut() }
                    .buttonStyle(.tv())
            }
            .padding(.top, TVSpec.loginSwitchTop)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .overlay {
            if quickConnect {
                QuickConnectView(model: model) { quickConnect = false }
                    .transition(.opacity)
            }
        }
        .animation(Theme.motion(SwiftlyMotion.select), value: quickConnect)
    }

    private func signIn() {
        guard !user.isEmpty else { return }
        Task { await model.login(username: user, password: passphrase) }
    }
}
