import JellyfinKit
// Components.swift
// Swiftly
//
// **Building blocks that are the same on every platform.**
//
// They used to exist three times, here, in `Sources/tvOS` and in
// `Sources/macOS`, because `Style.swift` mixed iPhone dimensions and neutral
// blocks in one file, so the other targets could not include it. Copies drift
// apart: it happened with `loadMore()`, `hitInfo` and `PlayTime`.
//
// **The seam is `Theme`.** Colors come from `Colors.swift` and are shared anyway;
// sizes come from each target's own `Theme`. A block here may therefore only use
// what **all** targets have:
//
// Farben      akzent, rand, schrift, schriftLeise, flaeche
// Stil        plakette, reihe
//
// `Theme.edgeSpacing` is not among them, since tvOS lacks it. Spacing is
// therefore set by the caller, not by the block.

import SwiftUI
#if canImport(AppKit)
import AppKit
#endif
#if canImport(UIKit)
import UIKit
#endif
#if canImport(SwiftlyDesign)
import SwiftlyDesign
#endif

/// Heading above a row.
struct RailTitle: View {
    var text: LocalizedStringKey = ""
    /// **When the heading comes from the server.** A genre is called what it is
    /// called and must not go through the translation table.
    var name: String? = nil
    /// Quiet "Alle ›" at the right edge. Only a visual: the caller wraps the title in
    /// the link that opens the full list, so the whole row is the tap area.
    var all = false
    var body: some View {
        // The package part draws it (heading.rail, label.link; TV size inside the part); the caller's link wrapper stays the tap area.
        SwiftlyRailHeader(title: name.map { Text(verbatim: $0) } ?? Text(text),
                          link: all ? Text("Alle \u{203A}") : nil, linkLabel: all ? Text("Alle") : nil,
                          titleColor: Theme.font, linkColor: Theme.fontVeryQuiet)
            .environment(\.swiftlyTypeface, .app)
            .environment(\.swiftlyTypeScale, 1) // the part has its own TV size
    }
}

/// Round profile mark with the initial.
struct ProfileCharacter: View {
    let name: String
    var image: URL?
    var size: CGFloat = 34
    var highlighted = false
    /// This account is the chosen one of several: white ring, two points.
    var selected = false

    /// **Whatever has already been fetched shows in the first pass.**
    ///
    /// There used to be an `AsyncImage` here, which starts from scratch in every new
    /// view even if the same image has been in memory since launch. While it runs,
    /// only the green gradient shows: tapping the profile picture left it briefly
    /// missing on the page, replaced by a green background. The same happened on the
    /// first switch to Movies or Series, for the same reason.
    ///
    /// Two attempts removed the **letter** without touching the cause: the view
    /// refetches the image although it is already there. `ImageCache` answers
    /// exactly that question, and **synchronously**, which is why it is checked in
    /// `init` and not in `task`. A value delivered later arrives one pass too late,
    /// and that one pass is the flash.
    @State private var loaded: Image?
    /// The fetch failed, usually because the account has no image at all. Then the
    /// letter belongs there, not the empty gradient.
    @State private var withoutImage = false

    /// `withoutImage`: it is already known that there is no image, so the letter shows in
    /// the first pass rather than after the failed fetch. For views that are drawn
    /// only once (`ImageRenderer`) or must be right in the first frame.
    init(name: String, image: URL? = nil, size: CGFloat = 34,
         highlighted: Bool = false, selected: Bool = false, withoutImage: Bool = false) {
        self.name = name
        self.image = image
        self.size = size
        self.highlighted = highlighted
        self.selected = selected
        let present = image.flatMap { ImageCache.shared.imageOrStored($0, edge: AppModel.userImageEdge) }
        _loaded = State(initialValue: present)
        // A cold start knows from the last run that this account has no picture: the letter stands in the first frame
        // (the picture came "delayed"; the empty disc stayed until the fetch had failed). Keyed by path only, no token.
        let knownEmpty = image.map { UserDefaults.standard.bool(forKey: "noPicture:\($0.path)") } ?? false
        _withoutImage = State(initialValue: (withoutImage || knownEmpty) && present == nil)
    }

    var body: some View {
        // One shared part (`SwiftlyAvatar`): grey circle with the first letter, the server's picture on top when there
        // is one. The app only brings what is already fetched, so the first frame is right.
        SwiftlyAvatar(name: name, picture: loaded, size: size, ring: ringColor,
                      ringWidth: selected ? 2 : highlighted ? 1.5 : 1,
                      awaiting: image != nil && loaded == nil && !withoutImage)
            .animation(Theme.reveal, value: loaded == nil)
            // A new address means a new attempt; whatever was there stays until then.
            .pictureTask(image) {
                guard let image else { loaded = nil; return }
                if let present = ImageCache.shared.image(image) { loaded = present; withoutImage = false; return }
                loaded = await ImageCache.shared.load(image, onDevice: true)
                withoutImage = loaded == nil
                // A server that is away says nothing about the account's picture.
                if loaded == nil, ImageCache.shared.mayComeBack(image) { return }
                UserDefaults.standard.set(loaded == nil, forKey: "noPicture:\(image.path)")
            }
            .accessibilityElement()
            .accessibilityLabel("Profil von \(name)")
    }

    private var ringColor: Color {
        if selected { return Theme.font }
        return highlighted ? Theme.accent : Theme.margin
    }
}

// MARK: - Takeover: which device?

/// If something is running on several of the user's own devices, we ask instead
/// of guessing.
///
/// **The scrim is why this is not a `confirmationDialog`.** The system dialog
/// brings its own very bright one; over a dark home page full of posters it
/// hardly stands out. Here it belongs to us.
///
/// And the choice has consequences: what is chosen here **closes the player on
/// the other device**. That belongs in front of the eyes, not in one line.
struct TakeoverSelection: View {
    let sessions: [RemoteSession]
    var select: (RemoteSession) -> Void
    var cancel: () -> Void

    var body: some View {
        ZStack {
            Self.scrim(cancel: cancel)
            TakeoverCard(sessions: sessions, select: select, cancel: cancel)
        }
    }

    /// Also swallows the press so nothing behind reacts.
    ///
    /// `reason`, not `Color.black`: the scrim is the page showing through, which is
    /// `#101010`. Pure black exists in exactly one place, behind the image in the
    /// player.
    ///
    /// Reachable separately so the iPhone can bring in scrim and card separately:
    /// the scrim fades, the card grows out of the badge (experiment
    /// `experiment-glas`).
    static func scrim(cancel: @escaping () -> Void) -> some View {
        Theme.reason.opacity(0.62)
            .ignoresSafeArea()
            .onTapGesture(perform: cancel)
    }
}

/// The panel of ``Uebernahmeauswahl`` without its scrim.
// lint-components: allow the takeover panel of the handoff, a one-off card; no package card of this shape
struct TakeoverCard: View {
    let sessions: [RemoteSession]
    var select: (RemoteSession) -> Void
    var cancel: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            // No system fonts or system colors here: the panel was the only place in the
            // app with `.headline`, `.caption` and `.secondary`, three values set by Apple
            // that nobody here determines.
            VStack(spacing: SwiftlyTokens.Spacing.sm) {
                Text("Wo weiterschauen?")
                    .font(Theme.listTitle)
                Text("Auf dem anderen Gerät hört die Wiedergabe auf. Hier läuft sie an derselben Stelle weiter.")
                    .font(Theme.small)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .multilineTextAlignment(.center)
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.page)
            .padding(.top, SwiftlyTokens.Spacing.lg)
            .padding(.bottom, SwiftlyTokens.Spacing.lg)

            ForEach(sessions) { s in
                SwiftlySheetLine()
                Button { select(s) } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.md) {
                        Image(icon: s.devicesCharacter, size: 17)
                            .font(.app(size: SwiftlyTokens.TypeScale.labelFieldMedium.size, weight: .medium))
                            .foregroundStyle(Theme.accent)
                            .frame(width: 26)
                            .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 0) {
                            Text(s.deviceName ?? String(localized: "Gerät"))
                                // `listTitle` is exactly this step; 15 semibold stood here as a number.
                                .font(Theme.listTitle)
                                .lineLimit(1)
                            Text(s.titleLine)
                                .font(Theme.small)
                                // The note above says there are no system colors here, yet `.secondary` still
                                // appeared twice below and was the last occurrence in the whole iPhone version.
                                // It is white with system opacity, exactly what the design rules exclude: "full
                                // values, no opacity".
                                .foregroundStyle(Theme.fontQuiet)
                                .lineLimit(1)
                        }
                        Spacer(minLength: 0)
                        Text(PlayTime.text(s.state?.spot ?? 0))
                            // 12 regular is the scale's entry. 13 regular is in no step; 13 exists only as
                            // medium.
                            .font(Theme.small.monospacedDigit())
                            .foregroundStyle(Theme.fontVeryQuiet)
                            .fixedSize()
                            .layoutPriority(1)
                    }
                    .padding(.horizontal, SwiftlyTokens.Spacing.page)
                    // `minHeight`: two lines of text in a fixed height are the first thing to tear
                    // once someone enlarges the font. 58 was the tightest case in the app.
                    .frame(minHeight: 58)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressRow())
            }

            // `Theme.rand`, not `font` at 12 %: that was a near-token. `rand` is white at
            // 12 %, here #F5F5F8 at 12 % stood. A color that should follow the brand and
            // does not.
            Divider().overlay(Theme.margin)
            Button("Abbrechen", action: cancel)
                .font(.app(size: SwiftlyTokens.TypeScale.labelButton.size, weight: .semibold))
                .frame(maxWidth: .infinity)
                // The same height as the entries above. They stood at 58 and 52 on top of each
                // other, a six-point offset within one sheet, visible because they touch.
                .frame(minHeight: 58)
                .contentShape(Rectangle())
                .buttonStyle(Theme.PressRow())
        }
        .foregroundStyle(Theme.font)
        // `eckeFlaeche` (16), not `corner` (10): 10 is the button size. A floating panel
        // with a scrim is a surface of its own, and the corner grows with the object
        .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
        .frame(maxWidth: 420)
        .padding(.horizontal, SwiftlyTokens.Spacing.xl)
        // **No shadow.** The reference excludes it: depth comes from surface lightness.
        // This one, with radius 30, was the largest in the app and lifted a panel that
        // already lies on a scrim.
        // **Without this, VoiceOver users cannot get out.** The scrim closes on tap, but
        // a rotor swipe is not a tap, and the panel has no exit other than "Cancel",
        // which has to be found first. `.escape` is the gesture the system knows for it.
        .accessibilityAction(.escape, cancel)
    }
}

// MARK: - Clipboard

/// **One click, and the code is on the clipboard.**
///
/// Whoever opens Quick Connect has to enter the code somewhere else right after,
/// usually in a browser window on the same device. Copying it by hand while it is
/// right there is the kind of work an app should take over.
///
/// **TV has none.** tvOS has no clipboard, and the code is shown there to be
/// entered on a *different* device anyway. There the display stays as it is.
enum Clipboard {

    /// Whether this device has one.
    static var givesEs: Bool {
        #if os(tvOS)
        false
        #else
        true
        #endif
    }

    static func copyText(_ text: String) {
        #if os(macOS)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #elseif os(iOS)
        UIPasteboard.general.string = text
        #endif
    }
}

extension View {
    /// Makes the view clickable: the text goes to the clipboard and "Copied" shows
    /// briefly below.
    func copyable(_ text: String) -> some View { modifier(Copyable(text: text)) }
}

private struct Copyable: ViewModifier {
    let text: String
    @State private var copied = false

    @ViewBuilder
    func body(content: Content) -> some View {
        if Clipboard.givesEs {
            Button {
                Clipboard.copyText(text)
                withAnimation(SwiftlyMotion.toggle) { copied = true }
            } label: {
                content.contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressButton())
            #if os(macOS)
            .help(Text("Zum Kopieren klicken"))
            #endif
            .accessibilityLabel(Text("\(text), zum Kopieren"))
            // **The feedback lies over the display, not under it.** A hint appearing under
            // the code pushes everything below it down by its height and back again.
            .overlay(alignment: .bottom) {
                if copied {
                    // **No accent.** The tone carries progress, selection and the Direct Play
                    // verdict; a confirmation that disappears after a second and a half does not
                    // belong there. A raised surface with a border says the same
                    // without using up the tone.
                    Text("Kopiert")
                        .font(.app(size: SwiftlyTokens.TypeScale.captionMedium.size, weight: .medium))
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                        .padding(.vertical, SwiftlyTokens.Spacing.xs)
                        .background(Theme.area, in: Capsule())
                        .offset(y: 16)
                        .transition(.opacity)
                        .allowsHitTesting(false)
                }
            }
            .task(id: copied) {
                guard copied else { return }
                try? await Task.sleep(for: .seconds(1.4))
                guard !Task.isCancelled else { return }
                withAnimation(SwiftlyMotion.select) { copied = false }
            }
        } else {
            content
        }
    }
}

// MARK: - Progress on tiles

extension EnvironmentValues {
    /// **Whether the watchlist appears**: page, filter and the button on detail pages
    /// (Profile → Appearance). Via the environment for the same reason as
    /// `progressOnTiles`: the button sits on pages that do not otherwise know the model's
    /// settings.
    @Entry var watchlistShown: Bool = true
    /// The server has Live TV and it is on: the bar shows the tab.
    @Entry var liveTvShown: Bool = false

    /// Tabs without a library that is on (Movies or Shows, when every library of that kind is switched off).
    @Entry var hiddenRegions: Set<Region> = []
}

// MARK: - Watched

/// **Watch state on a thumbnail**: watched means darkened, with a checkmark on a
/// dark disc at the top right. The same badge in the episode list and in the
/// download list. It stood twice verbatim in the episode lists of iPhone and Mac,
/// and the download list needed it as a third place.
///
/// **0.78, like every other dark disc on an image**, 10 semibold like the tile
/// badge (`Theme.badge`). Edge and spacing are set by the caller; the Mac
/// computes on its own grid.
struct WatchedCheckmark: ViewModifier {
    let an: Bool
    var border: CGFloat = 18
    var spacing: CGFloat = 5

    func body(content: Content) -> some View {
        content
            // A watched picture keeps its full colour: the check alone says "gesehen".
            .overlay(alignment: .topTrailing) {
                if an {
                    Image(icon: "checkmark")
                        .font(Theme.badge)
                        .foregroundStyle(Theme.font)
                        .frame(width: border, height: border)
                        .background(Theme.reason.opacity(0.78), in: Circle())
                        .padding(spacing)
                }
            }
            .animation(Theme.reveal, value: an)
    }
}

extension View {
    func watchedCheckmark(_ an: Bool, border: CGFloat = 18, spacing: CGFloat = 5) -> some View {
        modifier(WatchedCheckmark(an: an, border: border, spacing: spacing))
    }
}

// MARK: - Servers on the network

extension View {
    /// **The Jellyfin servers on the local network, while the page is open.**
    ///
    /// The search itself is in the core (`LegacyLogin.serverSearch`); the page only says
    /// how long it runs. `.task` ends it when the page goes away.
    func serverSearch(_ found: Binding<[FoundServer]>) -> some View {
        task {
            for await list in AccountsHost.watchServers() { found.wrappedValue = list }
        }
    }
}

// The rows are for pointer and touch. On tvOS a row needs the focus style of
// `RowsStyle`, so the TV has its own `TVFoundServers`.
#if !os(tvOS)
/// **The servers that answered on the local network**, under the address field.
/// Nothing while none has answered: no spinner, no "searching", because on a
/// network without a server the page should look as it always did.
struct FoundServersSection: View {
    let found: [FoundServer]
    let pick: (FoundServer) -> Void

    var body: some View {
        if !found.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                GroupsTitle(text: "Im Netzwerk gefunden")
                SeparatorLine()
                ForEach(found) { server in
                    ServerRow(name: server.name, detail: server.shortAddress) { pick(server) }
                    SeparatorLine()
                }
            }
        }
    }
}

/// One server as a row: dot, name, address below, chevron. "Zuletzt verbunden" and
/// "Im Netzwerk gefunden" look the same, because both do the same thing on a tap.
// lint-components: allow server list row with dot and address; SwiftlyRow has no dot leading mode (check)
struct ServerRow: View {
    let name: String
    let detail: String
    let pick: () -> Void

    var body: some View {
        Button(action: pick) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Circle().fill(Theme.accent).frame(width: 7, height: 7)
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: name)
                        // List row from the scale; before it was a literal 15.
                        .font(Theme.listTitle)
                        .foregroundStyle(Theme.font)
                    Text(verbatim: detail)
                        // The scale's info grade, 12 Regular. Before it was a literal 12 at the
                        // call site.
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontVeryQuiet)
                }
                Spacer(minLength: 0)
                Image(icon: "chevron.right", size: Theme.chevronSize)
                    // 13 semibold: the chevron on the right of a row, as in `ValueRow` and
                    // `ProfileRow`. 12 was the second number for the same symbol.
                    .font(.app(size: Theme.chevronSize, weight: .semibold))
                    // White at 28 percent is 2.50:1; for a control symbol the limit is 3:1.
                    .foregroundStyle(Theme.font)
            }
            .padding(.vertical, SwiftlyTokens.Spacing.md)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
    }
}
#endif
