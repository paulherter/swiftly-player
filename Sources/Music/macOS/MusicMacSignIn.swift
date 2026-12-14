import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **Sign-in on the Mac**, laid out like the Player Mac's login flow (`MacLoginFlow`): a column of the form width with the
/// title, one quiet line, the page of the step and the primary button. The core's `SignInModel` decides the step and every
/// word; this view only holds the typed text. Address first, then (Jellyfin) "Wer hört?" with the server's people as round
/// pictures, then name and password. `onBack` is set when the flow is pushed inside Einstellungen (Konto hinzufügen).
struct MusicMacSignIn: View {
    let model: SignInModel
    var onBack: (() -> Void)?

    @State private var address = ""
    @State private var name = ""
    @State private var password = ""
    @State private var focusTick = 0

    private var view: SignInView { model.view }
    private var onCredentials: Bool { view.step == .credentials || view.step == .signingIn }

    var body: some View {
        GeometryReader { geo in
            ScrollView {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.lg) {
                    if let onBack {
                        Button(action: onBack) { Image(icon: "chevron.left", size: 18) }
                            .buttonStyle(.plain).foregroundStyle(Theme.font)
                            .frame(width: 32, height: 32)
                            .accessibilityLabel(Text("Zurück"))
                    }
                    Text(verbatim: view.title)
                        .font(Theme.titleLarge).tracking(Theme.lockTitle).foregroundStyle(Theme.font)
                        .accessibilityAddTraits(.isHeader)
                    Text(verbatim: view.subtitle)
                        .font(Theme.secondLine).foregroundStyle(Theme.fontQuiet)
                        .fixedSize(horizontal: false, vertical: true)
                    page
                        .id(onCredentials)
                        .transition(Theme.motionReduced ? .opacity : .opacity.combined(with: .offset(y: 12)))
                    if let error = view.error {
                        Text(verbatim: error).font(Theme.secondLine).foregroundStyle(Theme.warning)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Button(action: send) { Text(verbatim: view.primaryLabel) }
                        .buttonStyle(.primary(loading: view.busy))
                        .keyboardShortcut(.defaultAction)
                        .disabled(view.busy || !canSend)
                    if onCredentials, let change = view.changeAddressLabel {
                        Button { model.changeAddress() } label: {
                            Text(verbatim: change).font(.swiftly(SwiftlyTokens.TypeScale.labelLink)).foregroundStyle(Theme.accent)
                                .frame(maxWidth: .infinity, minHeight: 36)
                        }
                        .buttonStyle(.plain).disabled(view.busy)
                    }
                }
                .frame(width: Theme.formWidth, alignment: .leading)
                .frame(maxWidth: .infinity, alignment: .center)
                .padding(.top, max(58, geo.size.height * 0.14))
                .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.never)
        }
        .environment(\.swiftlyTypeface, .app)
        .animation(SwiftlyMotion.resolve(.easeOut(duration: 0.18), reduceMotion: Theme.motionReduced), value: view.step)
        .animation(SwiftlyMotion.resolve(.easeOut(duration: 0.18), reduceMotion: Theme.motionReduced), value: view.people.isEmpty)
        .onAppear { address = view.address; focusTick += 1 }
        // Choosing a person fills the name (still editable); letting go empties what the choice had put there.
        .onChange(of: view.chosenName) { old, chosen in
            if let chosen { name = chosen } else if name == old { name = "" }
            focusTick += 1
        }
        .onChange(of: view.step) { _, step in
            if step == .address { address = view.address; password = "" }
            focusTick += 1
        }
        .accessibilityIdentifier("music-signin")
    }

    @ViewBuilder private var page: some View {
        if onCredentials {
            // "Wer hört?": the people as round pictures, the chosen one with a white ring.
            if let title = view.peopleTitle, !view.people.isEmpty {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                    Text(verbatim: title).font(Theme.small).foregroundStyle(Theme.fontQuiet)
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 88), spacing: SwiftlyTokens.Spacing.lg, alignment: .top)],
                              spacing: SwiftlyTokens.Spacing.lg) {
                        ForEach(view.people, id: \.id) { person in
                            Button { model.choosePerson(person.id) } label: {
                                VStack(spacing: SwiftlyTokens.Spacing.sm) {
                                    SwiftlyLoginAvatar(name: person.name, image: person.imageUrl, size: 72)
                                        .overlay { if person.chosen { Circle().strokeBorder(Theme.font, lineWidth: 2) } }
                                    Text(verbatim: person.name).font(.swiftly(SwiftlyTokens.TypeScale.labelChip))
                                        .foregroundStyle(person.chosen ? Theme.font : Theme.fontQuiet)
                                        .lineLimit(2).multilineTextAlignment(.center)
                                }
                                .frame(maxWidth: .infinity).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(person.chosen ? .isSelected : [])
                        }
                    }
                    .animation(Theme.motionReduced ? nil : Theme.tokenSelect, value: view.chosenName)
                }
                .disabled(view.busy)
            }
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                SwiftlyField(text: $name, icon: Image(icon: "person", size: 15), placeholder: Text(verbatim: view.nameLabel),
                             kind: .username, submitLabel: .next, onSubmit: send)
                SwiftlyField(text: $password, icon: Image(icon: "lock", size: 15), placeholder: Text(verbatim: view.passwordLabel),
                             secret: true, eye: Image(icon: "eye", size: 15), eyeOff: Image(icon: "eye.slash", size: 15),
                             showLabel: Text("Passwort zeigen"), hideLabel: Text("Passwort verbergen"),
                             kind: .password, focusRequest: focusTick, onSubmit: send)
            }
            .disabled(view.busy)
        } else {
            SwiftlyField(text: $address, icon: Image(icon: "globe", size: 15), placeholder: Text(verbatim: view.addressPlaceholder),
                         kind: .plain, address: true, focusRequest: focusTick, onSubmit: send)
                .disabled(view.busy)
        }
    }

    private var canSend: Bool {
        onCredentials ? !name.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty
                      : !address.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func send() {
        guard canSend, !view.busy else { return }
        if onCredentials { model.submitCredentials(name: name, password: password) } else { model.submitAddress(address) }
    }
}
