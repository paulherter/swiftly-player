import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// **Sign-in on `SignInModel`**, the first thing a fresh install shows (no curtain, no wordmark).
///
/// Every word comes from the core (`SignInView`); this file only lays them out, in the calm style of the
/// Player's sign-in pages: title top left, one quiet line, the fields, one primary button. Steps:
/// address -> detecting -> name + password -> signing in -> signed in (the root then shows Start).
///
/// Feel (ui-gefuehl): the step changes at once with a short fade of the fields (a frequent, small change, no
/// slide); the button keeps its size while it works and shows a spinner instead of its label; the error sits
/// where the eye is, above the button, and appears with the same fade. Return in a field goes on.
struct SignInScreen: View {
    let model: SignInModel

    @State private var address = ""
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var name = ""
    @State private var password = ""
    @FocusState private var focus: SignInField?


    private var view: SignInView { model.view }
    private var onCredentials: Bool { view.step == .credentials || view.step == .signingIn }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: view.title)
                    .font(Theme.titleLarge)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 72)    // token-lint: allow quiet space above the title, no token yet
                Text(verbatim: view.subtitle)
                    .growing(Theme.bodyStep)
                    .foregroundStyle(Theme.fontQuiet)
                    .padding(.top, 8)     // token-lint: allow title to subtitle, no token yet
                    .fixedSize(horizontal: false, vertical: true)

                // "Wer hört?": the server's public users (Jellyfin); nothing when the list is empty or off.
                if onCredentials, let title = view.peopleTitle, !view.people.isEmpty {
                    PeoplePicker(title: title, people: view.people, disabled: view.busy) { model.choosePerson($0) }
                        .padding(.top, 28)   // token-lint: allow subtitle to the people row, no token yet
                        .transition(.opacity)
                }

                VStack(alignment: .leading, spacing: 20) {   // token-lint: allow field rhythm, no token yet
                    if onCredentials {
                        MusicField(label: view.nameLabel, text: $name, kind: .name, focus: $focus, submit: { focus = .password })
                        MusicField(label: view.passwordLabel, text: $password, kind: .password, focus: $focus, submit: send)
                    } else {
                        MusicField(label: view.addressLabel, text: $address, kind: .address, focus: $focus,
                                   placeholder: view.addressPlaceholder, submit: send)
                    }
                }
                .disabled(view.busy)
                .padding(.top, onCredentials && !view.people.isEmpty ? 24 : 32)   // token-lint: allow subtitle or people row to fields, no token yet

                if let error = view.error {
                    Text(verbatim: error)
                        .growing(Theme.bodyStep)
                        .foregroundStyle(Theme.error)
                        .padding(.top, 14) // token-lint: allow field to error, no token yet
                        .fixedSize(horizontal: false, vertical: true)
                        .transition(.opacity)
                        .accessibilityAddTraits(.isStaticText)
                }

                Button(action: send) {
                    ZStack {
                        Text(verbatim: view.primaryLabel).opacity(view.busy ? 0 : 1)
                        if view.busy { ProgressView().tint(Theme.onAccent) }
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(view.busy || !canSend)
                .padding(.top, 24)         // token-lint: allow field to button, no token yet

                if let change = view.changeAddressLabel {
                    Button { model.changeAddress() } label: {
                        Text(verbatim: change)
                            .growing(Theme.labelControlStep)
                            .foregroundStyle(Theme.fontQuiet)
                            .frame(maxWidth: .infinity, minHeight: 44)   // token-lint: allow touch target
                    }
                    .buttonStyle(Theme.PressButton())
                    .disabled(view.busy)
                    .padding(.top, 8)      // token-lint: allow button to link, no token yet
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            // Regular width (iPad): centred at the read width, fields and buttons do not run across the whole iPad.
            .musicReadColumn(wide: Theme.isWide(sizeClass))
            .padding(.bottom, 40)          // token-lint: allow room under the last control, no token yet
            .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.18), value: view.step)   // token-lint: allow
            .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.18), value: view.error)   // token-lint: allow
            .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.18), value: view.people.isEmpty)   // token-lint: allow
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .background(Theme.reason.ignoresSafeArea())
        .onAppear { address = view.address; focus = onCredentials ? .name : .address }
        // Choosing a person fills the name (the user may still edit it); letting go empties what the choice had put there.
        .onChange(of: view.chosenName) { old, chosen in
            if let chosen {
                name = chosen
                focus = .password
            } else if name == old {
                name = ""
            }
        }
        .onChange(of: view.step) { _, step in
            if step == .address { address = view.address; password = ""; focus = .address }
            if step == .credentials { focus = name.isEmpty ? .name : .password }
        }
    }

    private var canSend: Bool {
        onCredentials ? !name.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty
                      : !address.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func send() {
        guard canSend, !view.busy else { return }
        if onCredentials {
            model.submitCredentials(name: name, password: password)
        } else {
            model.submitAddress(address)
        }
    }
}

/// A labelled field in the look of the Player's `InputField` (surface, field corner, control height) with a
/// label above it: the labels come from the core, which `InputField`'s localized prompt could not take.
enum SignInField { case address, name, password }

struct MusicField: View {
    enum Kind { case address, name, password }

    private var field: SignInField {
        switch kind { case .address: .address; case .name: .name; case .password: .password }
    }

    let label: String
    @Binding var text: String
    let kind: Kind
    var focus: FocusState<SignInField?>.Binding
    var placeholder: String = ""
    /// Return in the field.
    var submit: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {   // token-lint: allow label to field, no token yet
            Text(verbatim: label)
                .growing(Theme.captionDefaultStep)
                .foregroundStyle(Theme.fontQuiet)
            SwiftlyField(text: $text, placeholder: Text(verbatim: placeholder), secret: kind == .password,
                         eye: Image(icon: "eye", size: 15), eyeOff: Image(icon: "eye.slash", size: 15),
                         showLabel: Text("Passwort zeigen"), hideLabel: Text("Passwort verbergen"),
                         kind: kind == .password ? .password : kind == .name ? .username : .plain,
                         address: kind == .address, focused: focused,
                         submitLabel: kind == .name ? .next : .go, onSubmit: submit)
                .musicParts()
        }
    }

    /// The shared field reports and follows its focus as a Bool; the screen keeps one focus for all its fields.
    private var focused: Binding<Bool> {
        Binding(get: { focus.wrappedValue == field },
                set: { on in
                    if on { focus.wrappedValue = field } else if focus.wrappedValue == field { focus.wrappedValue = nil }
                })
    }
}
