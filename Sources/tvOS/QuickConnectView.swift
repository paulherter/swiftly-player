import JellyfinKit
import func SwiftlyCore.quickConnectExpiresIn
import SwiftUI
import SwiftlyDesign

/// Sign in without typing a password. On iPhone this is a convenience; on TV it is the better way: typing a password with the remote means swiping letter by letter through a grid. The code is large and in separate fields so it can be read across the room. The flow (fetch code, poll every two seconds, valid five minutes) is in `QuickConnectModel`, shared with iPhone.
struct QuickConnectView: View {
    let model: AppModel
    let close: () -> Void

    @State private var state = QuickConnectModel()
    /// Name and password instead of a code (issue #27): the same choice the first sign-in offers.
    @State private var withPassword = false
    @State private var user = ""
    @State private var passphrase = ""
    @FocusState private var onSignIn: Bool
    @FocusState private var onUser: Bool

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()

            VStack(spacing: 0) {
                Text("Quick Connect")
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)

                Text("Gib diesen Code in Jellyfin auf einem Gerät ein, an dem du schon angemeldet bist.")
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center)
                    .frame(width: 1100)
                    .padding(.top, SwiftlyTokens.TV.Spacing.sm)

                if let preGait = state.preGait {
                    SwiftlyCode(Array(preGait.code), device: .tv)
                        .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                    waitRow
                        .padding(.top, SwiftlyTokens.TV.Spacing.md)
                } else if let error = state.error {
                    Text(error)
                        .font(Theme.body)
                        // `error`, not `warning`: something went wrong, it is not waiting. Same split as on iPhone.
                        .foregroundStyle(Theme.error)
                        .multilineTextAlignment(.center)
                        .frame(width: 1100)
                        .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                } else {
                    // The code arrives shortly; until then its shape stands.
                    SwiftlySkeleton(corner: SwiftlyTVLook.button)
                        .frame(width: 560, height: 120)
                        .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.md)
                }

                guide.padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)

                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Button("Neuer Code") { Task { await state.newStart(model) } }
                        .buttonStyle(.tv())
                    Button("Lieber Name und Passwort") {
                        state.halt()
                        withPassword = true
                    }
                    .buttonStyle(.tv())
                    Button("Zurück", action: close)
                        .buttonStyle(.tv())
                }
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            }
            // The form lies over the whole page: focus belongs to it, also when it opened by itself.
            .disabled(withPassword)
        }
        .overlay { if withPassword { passwordForm } }
        // The pressed button is switched off with its page, and the focus system keeps holding it: ask anew (`TVFocusGuard.refocus`).
        .onChange(of: withPassword) { _, _ in TVFocusGuard.refocus() }
        // Switched off on the server: no dead page first, name and password at once (F-263).
        .onChange(of: state.switchedOff) { _, off in if off { withPassword = true } }
        .task { await state.newStart(model) }
        .onDisappear { state.halt() }
        .onExitCommand {
            if withPassword, !state.switchedOff {
                withPassword = false
                Task { await state.newStart(model) }
            } else {
                close()
            }
        }
        .onChange(of: state.released) { _, new in
            guard let new else { return }
            Task {
                await model.signInWithQuickConnect(new)
                // The sheet closes itself. On first sign-in it vanished incidentally because `RootView` swaps the whole screen at `phase == .ready`. Over an already signed-in app that does not happen: the code was approved, the account added, and the page stayed anyway.
                if model.errorMessage == nil { close() }
            }
        }
    }

    /// The sign-in form of the first sign-in page; `login` adds the session to the account as `sessionAdopt` does for the code.
    private var passwordForm: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            VStack(spacing: 0) {
                Text("Anmelden")
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)
                VStack(spacing: TVSpec.loginFieldSpacing) {
                    InputField(placeholder: "Benutzername", text: $user, content: .username, outer: $onUser)
                    InputField(placeholder: "Kennwort", text: $passphrase,
                               safe: true, content: .password, completion: signIn)
                }
                .frame(width: TVSpec.formWidth)
                .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
                if let error = model.errorMessage, !model.isWorking {
                    Text(error)
                        .font(Theme.body)
                        .foregroundStyle(Theme.error)
                        .multilineTextAlignment(.center)
                        .frame(width: 1100)
                        .padding(.top, SwiftlyTokens.TV.Spacing.md)
                }
                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Button(model.isWorking ? "Anmelden…" : "Anmelden", action: signIn)
                        .buttonStyle(.tv())
                        .disabled(user.isEmpty || model.isWorking)
                        .focused($onSignIn)
                    if state.switchedOff {
                        Button("Zurück", action: close)
                            .buttonStyle(.tv())
                    } else {
                        Button("Lieber Quick Connect") {
                            withPassword = false
                            Task { await state.newStart(model) }
                        }
                        .buttonStyle(.tv())
                    }
                }
                // Down from the password goes to "Anmelden", not to the wider button beside it that lies nearer.
                .focusSection()
                .defaultFocus($onSignIn, true, priority: .userInitiated)
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            }
        }
        // The first field, said outright: opened from "Lieber Name und Passwort" no field had focus and the keyboard never came (F-354).
        .defaultFocus($onUser, true)
        .task {
            onUser = true
            try? await Task.sleep(for: .milliseconds(400))
            if !Task.isCancelled, !onUser, !onSignIn { onUser = true }
        }
    }

    private func signIn() {
        guard !user.isEmpty else { return }
        Task {
            await model.login(username: user, password: passphrase)
            if model.errorMessage == nil { close() }
        }
    }

    private var waitRow: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            // No ring: the row beside it already counts down.
            Text(verbatim: quickConnectExpiresIn(secondsLeft: Int64(state.secondsLeft), locale: AppCore.language))
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
        }
    }

    /// Wording taken from the iPhone version so the same instructions do not read differently in two places.
    private var guide: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            GroupsTitle(text: "So gehts")
            step(1, "Jellyfin im Browser öffnen und anmelden")
            step(2, "Oben rechts aufs Profil, dann Quick Connect")
            step(3, "Code eingeben, dann geht es hier von selbst weiter")
        }
        .frame(width: 900, alignment: .leading)
    }

    private func step(_ figure: Int, _ text: LocalizedStringKey) -> some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text("\(figure)")
                .foregroundStyle(Theme.fontVeryQuiet)
                .frame(width: 32, alignment: .leading)
            Text(text)
                .foregroundStyle(Theme.fontQuiet)
        }
        .font(Theme.tile)
    }
}
