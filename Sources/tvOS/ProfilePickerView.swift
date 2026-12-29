import JellyfinKit
import SwiftUI
import SwiftlyDesign

// MARK: - Rule

/// **When the profile picker opens.**
///
/// Pure functions, no view: the decision is made once when the process starts
/// (`RootView.init`) and never again, so a return from the background, a switch
/// or a sign-in cannot bring it up.
enum ProfilePickerRule {
    /// The one setting. The picker's switch and the row in Profile › Konto read the
    /// same key; unset means on.
    static let key = AskAtLaunchSetting.key

    #if DEBUG
    /// `-SwiftlyProfilauswahl`: open at launch even when switched off. Not compiled
    /// into release builds.
    static var forced: Bool { ProcessInfo.processInfo.arguments.contains("-SwiftlyProfilauswahl") }
    #endif

    /// Asks with a single account too: signing in silently must not be the default.
    static let minimum = 1

    static func opensAtLaunch(ready: Bool, accounts: Int) -> Bool {
        guard ready, accounts >= minimum else { return false }
        #if DEBUG
        if forced { return true }  // asked for by name: also in the in-memory live runs (the UI-test driver's picker proof)
        if LiveRun.inMemory { return false }  // the live matrix on a real device must not stop at the picker
        #endif
        return UserDefaults.standard.object(forKey: key) as? Bool ?? true
    }
}

/// A choice made in the picker must not move focus to the header's profile circle
/// afterwards (you came to watch, not to change settings). `MainView` reads and clears
/// this when the switch's `back` counter increments.
@MainActor
enum ProfilePickerHandoff {
    static var running = false
    static func consume() -> Bool {
        defer { running = false }
        return running
    }
}

// MARK: - Picker

/// **"Wer schaut?"** at cold start. Sits above the blurred home page of the last
/// profile (`RootView`); a press starts the ordinary account switch.
struct ProfilePicker: View {
    let model: AppModel
    /// The chosen account is no longer there.
    let vanished: () -> Void

    @State private var shown = false
    @State private var ready = false
    /// Where each picture stands, globally: the account switch lifts the chosen one from there (`SwiftlySwitcher.avatarFrame`).
    @State private var circles = CircleStore()
    @AppStorage(ProfilePickerRule.key) private var asks = true

    private final class CircleStore {
        var frameRect: [String: CGRect] = [:]
    }

    init(model: AppModel, vanished: @escaping () -> Void) {
        self.model = model
        self.vanished = vanished
    }

    /// From the screen's top edge: the title and the pictures under it.
    private static let titleTop: CGFloat = 300
    private static let picturesTop: CGFloat = 418

    private var waits: Bool { AccountSwitchTransition.shared.waits }

    /// Title, then the avatars left to right, then the switch row.
    private func entrance(_ index: Int) -> some ViewModifier {
        Entrance(shown: shown, index: min(index, 5))
    }

    var body: some View {
        ZStack(alignment: .top) {
            VStack(alignment: .center, spacing: 0) {
                Text("Wer schaut?")
                    .font(Theme.titleLarge)
                    .tracking(Theme.lockTitle)
                    .foregroundStyle(Theme.font)
                    .accessibilityAddTraits(.isHeader)
                    // The pictures start on their own line, whatever height the title's type sets.
                    .frame(height: Self.picturesTop - Self.titleTop, alignment: .top)
                    .modifier(entrance(0))
                // Full width: the switch sits bottom-left, and with the avatars centered
                // nothing lay above it, so "up" from the switch found no target.
                profiles
                    .frame(maxWidth: .infinity)
                    .focusSection()
            }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, Theme.edgePage)
            .padding(.top, Self.titleTop)

            VStack {
                Spacer(minLength: 0)
                askLine
            }
            .padding(.leading, Theme.edgePage)
            .padding(.bottom, Theme.edgeTop)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .ignoresSafeArea()
        .accessibilityElement(children: .contain)
        .onAppear {
            shown = true
            // The switch stays out of the first focus passes, so focus starts on the avatars. Nothing moves
            // focus back "to an avatar" by state (that bounced every Down press onto the switch straight back).
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(0.9))
                ready = true
            }
        }
        // The picker is the first thing the window shows at launch: tvOS's first focus pass runs against it; see `TVFocusGuard`.
        .tvFocusGuard("picker", key: shown)
    }

    // MARK: Avatars

    /// The shared switcher, the iPad's "Wer schaut?" at the TV's size.
    private var profiles: some View {
        let twice: Set<String> = {
            var seen: Set<String> = [], twice: Set<String> = []
            for a in model.accounts where !seen.insert(a.userName).inserted { twice.insert(a.userName) }
            return twice
        }()
        return SwiftlySwitcher(.screen,
                               people: model.accounts.map { account in
                                   SwiftlySwitcherPerson(id: account.accountKey, name: account.userName,
                                                         under: twice.contains(account.userName) ? model.profileServerName(for: account) : nil,
                                                         image: model.userImageURL(for: account),
                                                         picture: model.storedUserImage(for: account),
                                                         active: account.accountKey == model.session?.accountKey)
                               },
                               accent: Theme.accent, line: Theme.line,
                               avatarFrame: { circles.frameRect[$0] = $1 },
                               pick: { key in
                                   guard !waits, let account = model.accounts.first(where: { $0.accountKey == key }) else { return }
                                   choose(account)
                               })
            .appParts()
            .modifier(entrance(1))
    }

    // MARK: Switch row

    private var askLine: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.lg) {
            Button {
                asks.toggle()
            } label: {
                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Text("Immer fragen")
                    SwiftlySwitchGlyph(isOn: asks, onFill: Theme.accent, size: .tv)
                }
            }
            .buttonStyle(.tvRow(quiet: true, compact: true))
            .disabled(waits || !ready)
            .accessibilityRepresentation {
                Toggle(isOn: .constant(asks)) { Text("Immer fragen") }
            }

        }
        // Full width: the section must lie below the centred avatars, or Down from them finds no target.
        .frame(maxWidth: .infinity, alignment: .leading)
        .focusSection()
        .modifier(entrance(model.accounts.count + 1))
    }

    // MARK: Choose

    /// The existing account switch, started from here: the picture flies to the header
    /// circle, a still image of picker and blurred page fades out, `RootView` closes the
    /// picker under it (`AccountSwitchTransition.back`).
    private func choose(_ account: Session) {
        guard !waits else { return }
        let key = account.accountKey
        guard model.accounts.contains(where: { $0.accountKey == key }) else {
            vanished()
            return
        }
        let from = circles.frameRect[key] ?? .zero
        let address = model.userImageURL(for: account)
        let withoutImage = address.map { ImageCache.shared.image($0) == nil } ?? true
        let current = model.session?.accountKey
        ProfilePickerHandoff.running = true
        AccountSwitchTransition.shared.start(
            account: key,
            // The frame is unscaled; focus scales by 1.06 here, not 1.10 as in the strip.
            image: ProfileCharacter(name: account.userName, image: address,
                                    size: max(from.width, 1) * Theme.focusMagnifier,
                                    withoutImage: withoutImage),
            from: from, area: Theme.reason, address: address) {
            let before = model.accountSwitch
            // The last profile again: nothing to switch.
            if key != current { model.switchAccount(toward: key) }
            // **No switch, so nobody reads "the stacks are empty already".** Left standing, it was taken for the next switch,
            // on the "Konto" page: the profile page then stayed open in its section for the new account (F-434).
            if model.accountSwitch == before { _ = AccountSwitchTransition.shared.stackAlreadyEmpty() }
        }
    }
}

/// Opacity 0 to 1 and scale 0.97 to 1 (as `EmptyState`), one item after the other.
private struct Entrance: ViewModifier {
    let shown: Bool
    let index: Int

    func body(content: Content) -> some View {
        let calm = Theme.motionReduced
        content
            .opacity(shown ? 1 : 0)
            .scaleEffect(shown || calm ? 1 : 0.97)
            .animation(calm ? Theme.fadeReduced
                       : Motion.change.delay(Double(index) * AccountSwitchCurve.railsSeason),
                       value: shown)
    }
}

// MARK: - Settings row

/// The way back from "off": the same setting as the picker's switch, in Profile › Konto.
struct AskAtLaunchEntry: View {
    @AppStorage(ProfilePickerRule.key) private var asks = true

    var body: some View {
        SwiftlyRow(.toggle, symbol: "person.2", title: "Beim Start fragen, wer schaut", isOn: Binding(get: { asks }, set: { _ in ({ asks.toggle() })() }))
    }
}
