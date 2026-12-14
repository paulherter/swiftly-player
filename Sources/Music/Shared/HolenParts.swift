import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif
import SwiftlyDesign
import SwiftlyMusicCore

// **Holen (DroppedNeedle) parts.** Every screen that shows "not in your library" draws it with these: the ring, the big
// button, the row, the words of a state. The state of an item is read from `MusicSession.dropped` by its key, so a
// progress tick redraws the ring and nothing else. Without DroppedNeedle (`dropped.connected == false`) none of these is drawn.

/// Where a part is drawn. Same part, same words and states; only sizes and input differ (phone: touch, 44 pt hit;
/// desktop: pointer, 36 pt hit).
enum HolenMode {
    case phone, desktop

    static var platform: HolenMode {
        #if os(iOS)
        .phone
        #else
        .desktop
        #endif
    }
}

/// Phone-only type steps (Dynamic Type, glyph tokens); the Mac has neither, it keeps its fixed sizes.
private enum HolenGlyph { case inline, badge, action, control }

private extension View {
    @ViewBuilder func holenGlyph(_ kind: HolenGlyph) -> some View {
        #if os(iOS)
        switch kind {
        case .inline: font(Theme.glyphInline)
        case .badge: font(Theme.glyphBadge)
        case .action: font(Theme.glyphAction)
        case .control: font(Theme.glyphControl)
        }
        #else
        self
        #endif
    }

    /// The check in the finished ring grows with Dynamic Type on the phone.
    @ViewBuilder func holenCheckGrow() -> some View {
        #if os(iOS)
        growing(Theme.labelPillStep)
        #else
        self
        #endif
    }

    /// The small lines under the big button.
    @ViewBuilder func holenNote() -> some View {
        #if os(iOS)
        growing(Theme.smallStep)
        #else
        font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
        #endif
    }

    /// Pointer cursor on the desktop; the phone has none.
    @ViewBuilder func holenPointer() -> some View {
        #if os(macOS)
        pointerStyle(.link)
        #else
        self
        #endif
    }
}

/// The colour a state's words take (draft 9 `holen-zustaende`: accent while it comes in, warning while it waits for an
/// admin, error when it failed, quiet otherwise).
enum HolenTone {
    case quiet, accent, warning, error

    var colour: Color {
        switch self {
        case .quiet: Theme.fontQuiet
        case .accent: Theme.accent
        case .warning: Theme.originalWarning
        case .error: Theme.error
        }
    }
}

/// The words of a state (second line of a row), from the core's list when it has the item, else from the state.
@MainActor
enum HolenWords {
    static func line(for key: String, in dropped: DroppedNeedleModel) -> (text: String, tone: HolenTone)? {
        if let row = dropped.part.downloads.first(where: { $0.key == key }) {
            let text = [row.line, row.etaLine.map(Self.lowercasedFirst)].compactMap { $0 }.joined(separator: " · ")
            return (text, tone(row.state))
        }
        let state = dropped.state(of: key)
        switch state {
        case .notInLibrary: return nil
        case .sending: return (String(localized: "Wird gesendet"), .quiet)
        case .queued: return (String(localized: "Wartet"), .quiet)
        case .awaitingApproval: return (String(localized: "Wartet auf Freigabe"), .warning)
        case .downloading(let percent, _): return ("\(String(localized: "Wird geholt")) · \(percent) %", .accent)
        case .importing: return (String(localized: "Wird einsortiert"), .accent)
        case .inLibrary: return (String(localized: "In deiner Bibliothek"), .accent)
        case .failed(let reason): return (failure(reason), .error)
        }
    }

    static func tone(_ state: DnRequestState) -> HolenTone {
        switch state {
        case .notInLibrary, .sending, .queued: .quiet
        case .awaitingApproval: .warning
        case .downloading, .importing, .inLibrary: .accent
        case .failed: .error
        }
    }

    static func failure(_ reason: DnFailReason) -> String {
        switch reason {
        case .nothingFound: String(localized: "Nichts Passendes gefunden")
        case .rejected: String(localized: "Abgelehnt")
        case .other: String(localized: "Fehlgeschlagen")
        }
    }

    static func label(_ state: DnRequestState) -> String {
        switch state {
        case .notInLibrary: String(localized: "Holen")
        case .sending: String(localized: "Wird gesendet")
        case .queued, .downloading: String(localized: "Abbrechen")
        case .awaitingApproval: String(localized: "Wartet auf Freigabe")
        case .importing: String(localized: "Wird einsortiert")
        case .inLibrary: String(localized: "In deiner Bibliothek")
        case .failed: String(localized: "Nochmal versuchen")
        }
    }

    private static func lowercasedFirst(_ text: String) -> String {
        text.prefix(1).lowercased() + text.dropFirst()
    }
}

// MARK: - The ring

/// The picture of a state: arrow in a ring, an arc with the stop square, the dashed clock, the check, the alert.
/// 28 pt, drawn from the Player's download ring (same stroke, same square at 32 % of the size).
struct HolenRingFace: View {
    let state: DnRequestState

    var body: some View {
        ZStack {
            switch state {
            case .notInLibrary:
                Circle().strokeBorder(Theme.fontQuiet, lineWidth: 1.5)   // token-lint: allow ring stroke, as the Player's DownloadRing
                Image(icon: "arrow.down", size: 13)
                    .holenGlyph(.inline)
                    .foregroundStyle(Theme.font)
            case .sending:
                arc(0.2, colour: Theme.accent)
                    .modifier(Spin())
            case .queued:
                arc(0.2, colour: Theme.accent)
                square
            case .awaitingApproval:
                Circle().strokeBorder(Theme.originalWarning, style: StrokeStyle(lineWidth: 2, dash: [3, 4]))   // token-lint: allow dashed wait ring, as the Player's
                Image(icon: "clock", size: 11)
                    .holenGlyph(.badge)
                    .foregroundStyle(Theme.originalWarning)
            case .downloading(let percent, _):
                arc(max(Double(percent) / 100, 0.04), colour: Theme.accent)   // token-lint: allow a ring never looks empty
                square
            case .importing:
                arc(1, colour: Theme.accent)
                ProgressView().controlSize(.mini).tint(Theme.accent)
            case .inLibrary:
                Circle().fill(Theme.accent)
                Image(icon: "checkmark", size: 13)
                    .holenCheckGrow()
                    .foregroundStyle(Theme.onAccent)
            case .failed:
                Image(icon: "exclamationmark.circle", size: 28)
                    .holenGlyph(.action)
                    .foregroundStyle(Theme.error)
            }
        }
        .frame(width: 28, height: 28)   // token-lint: allow draft 9 ring, 44 hit
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.25), value: state)   // token-lint: allow ring state change
    }

    private var square: some View {
        RoundedRectangle(cornerRadius: 1.5, style: .continuous)   // token-lint: allow stop square, as the Player's
            .fill(Theme.accent)
            .frame(width: 9, height: 9)   // token-lint: allow 32 % of the ring
    }

    private func arc(_ share: Double, colour: Color) -> some View {
        ZStack {
            Circle().stroke(colour.opacity(0.25), lineWidth: 2)   // token-lint: allow ring track
            Circle().trim(from: 0, to: share)
                .stroke(colour, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                .rotationEffect(.degrees(-90))
        }
    }

    /// The arc of a call that is on its way turns; still under Reduce Motion.
    private struct Spin: ViewModifier {
        @State private var turned = false
        func body(content: Content) -> some View {
            content
                .rotationEffect(.degrees(turned ? 360 : 0))
                .onAppear {
                    guard !Theme.motionReduced else { return }
                    withAnimation(.linear(duration: 1).repeatForever(autoreverses: false)) { turned = true }
                }
                // Off screen (a row scrolled away, a place covered) the repeating animation must not keep the render
                // loop alive: reset without animation, which also ends the repeat, so the next appear starts it again.
                .onDisappear {
                    var plain = Transaction()
                    plain.disablesAnimations = true
                    withTransaction(plain) { turned = false }
                }
        }
    }
}

/// The ring of one item (28 pt, 44 pt hit): its tap is the arrow (get), the square (stop) or "nochmal" (retry).
private extension View {
    @ViewBuilder func holenIconGrow() -> some View {
        #if os(iOS)
        growing(Theme.bodyLargeStep)
        #else
        self
        #endif
    }

    @ViewBuilder func holenCancelStyle() -> some View {
        #if os(iOS)
        buttonStyle(SwiftlyWashPressStyle(.dim))
        #else
        buttonStyle(.plain).holenPointer()
        #endif
    }

    @ViewBuilder func holenButtonFont() -> some View {
        #if os(iOS)
        font(Theme.categoryLarge)
        #else
        font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
        #endif
    }

    @ViewBuilder func holenRingStyle(_ mode: HolenMode) -> some View {
        #if os(iOS)
        buttonStyle(Theme.PressButton())
        #else
        buttonStyle(.plain).holenPointer()
        #endif
    }
}

struct HolenRing: View {
    let key: String
    var mode: HolenMode = .platform
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let state = dropped.state(of: key)
        let off = dropped.part.connection == .unreachable
        let hit: CGFloat = mode == .phone ? 44 : 36   // token-lint: allow hit target, desktop pointer is finer
        Button { act(state) } label: {
            HolenRingFace(state: state)
                .frame(width: hit, height: hit)
                .contentShape(Rectangle())
        }
        .holenRingStyle(mode)
        .disabled(off || !Self.acts(state))
        .opacity(off ? 0.4 : 1)   // token-lint: allow draft 9 "off" state
        .accessibilityLabel(Text(HolenWords.label(state)))
        .accessibilityIdentifier("holen-ring")
    }

    static func acts(_ state: DnRequestState) -> Bool {
        switch state {
        case .notInLibrary, .queued, .downloading, .failed: true
        default: false
        }
    }

    private func act(_ state: DnRequestState) {
        switch state {
        case .notInLibrary: dropped.get(key)
        case .queued, .downloading: dropped.cancel(key)
        case .failed: dropped.retry(key)
        default: break
        }
    }
}

#if os(iOS)
private typealias PlatformImage = UIImage
private extension UIImage {
    var holenCG: CGImage? { cgImage }
}
private extension Image { init(platform image: UIImage) { self.init(uiImage: image) } }
#else
private typealias PlatformImage = NSImage
private extension NSImage {
    var holenCG: CGImage? { cgImage(forProposedRect: nil, context: nil, hints: nil) }
}
private extension Image { init(platform image: NSImage) { self.init(nsImage: image) } }
#endif

// MARK: - The cover of an item on the server

/// A cover that lives on the DroppedNeedle server (it wants the bearer header the core hands out as `imageAuth`).
struct DnCover: View {
    let url: String?
    let side: CGFloat
    var corner: CGFloat = Theme.cornerSmall
    var mode: HolenMode = .platform
    /// Told once a picture stands (the page takes its tint from it).
    var seen: ((CGImage) -> Void)?
    @State private var image: PlatformImage?
    private let dropped = AppCore.shared.session.dropped
    private static let cache = NSCache<NSString, PlatformImage>()

    var body: some View {
        ZStack {
            Theme.area
            if let image {
                Image(platform: image).resizable().scaledToFill().transition(.opacity)
            } else {
                Image(icon: "music.note", size: mode == .phone ? 20 : (side > 100 ? 44 : 18))   // token-lint: allow placeholder glyph
                    .holenGlyph(.control)
                    .foregroundStyle(Theme.fontVeryQuiet)
            }
        }
        .frame(width: side, height: side)
        .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
        .overlay { RoundedRectangle(cornerRadius: corner, style: .continuous).strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5) }   // token-lint: allow cover edge
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.2), value: image == nil)   // token-lint: allow picture arrives
        .task(id: url) { await load() }
        .accessibilityHidden(true)
    }

    private func load() async {
        guard let url, let address = URL(string: url) else { image = nil; return }
        if let hit = Self.cache.object(forKey: url as NSString) { image = hit; if let cg = hit.holenCG { seen?(cg) }; return }
        var request = URLRequest(url: address)
        if let auth = dropped.part.imageAuth,
           let host = dropped.part.server.flatMap(URL.init(string:))?.host ?? dropped.part.server, host == address.host {
            request.setValue(auth, forHTTPHeaderField: "Authorization")
        }
        guard let (data, response) = try? await URLSession.shared.data(for: request),
              (response as? HTTPURLResponse)?.statusCode == 200, let decoded = PlatformImage(data: data) else { return }
        Self.cache.setObject(decoded, forKey: url as NSString)
        image = decoded
        if let cg = decoded.holenCG { seen?(cg) }
    }
}


// MARK: - The big button

/// The big button where Abspielen stands on a page of something outside the library (draft 9 `holen-zustaende`).
/// White "Album holen"; while it works the label says where it stands and the fill grows with the percent.
struct HolenButton: View {
    let key: String
    let kind: OutsideKind
    /// Opens the library page once it is there ("Abspielen").
    let openLibrary: (String) -> Void
    var mode: HolenMode = .platform
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let state = dropped.state(of: key)
        let off = dropped.part.connection == .unreachable
        VStack(spacing: 8) {   // token-lint: allow button to its note
            Button { act(state) } label: { label(state) }
                .buttonStyle(HolenButtonStyle(filled: filled(state), share: share(state), mode: mode))
                .holenPointer()
                .disabled(off || !enabled(state))
                .opacity(off ? 0.4 : 1)   // token-lint: allow draft 9 "off" state
                .accessibilityIdentifier("holen-button")
            if let note = note(state) {
                Text(verbatim: note.text)
                    .holenNote()
                    .foregroundStyle(mode == .phone ? Theme.fontQuiet : note.tone.colour)
                    .multilineTextAlignment(.center)
            }
            if case .downloading = state {
                Button { dropped.cancel(key) } label: {
                    Text("Abbrechen").holenNote().foregroundStyle(Theme.fontQuiet)
                        .frame(minHeight: mode == .phone ? 44 : nil)   // token-lint: allow hit target
                }
                .holenCancelStyle()
            }
        }
        .padding(.horizontal, mode == .phone ? Theme.edgeSpacing : 0)
        .frame(maxWidth: mode == .phone ? nil : .infinity)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.2), value: state)   // token-lint: allow button state change
    }

    @ViewBuilder
    private func label(_ state: DnRequestState) -> some View {
        switch state {
        case .notInLibrary:
            item("arrow.down", kind == .song ? String(localized: "Holen") : String(localized: "Album holen"))
        case .sending:
            item("arrow.down", String(localized: "Wird gesendet"))
        case .queued:
            item("clock", String(localized: "Wartet"))
        case .awaitingApproval:
            item("clock", String(localized: "Wartet auf Freigabe"))
        case .downloading(let percent, _):
            Text(verbatim: "\(String(localized: "Wird geholt")) · \(percent) %")
        case .importing:
            HStack(spacing: 9) {   // token-lint: allow draft 7 button icon gap
                ProgressView().controlSize(.small).tint(Theme.font)
                Text("Kommt in deine Bibliothek …").lineLimit(1).minimumScaleFactor(0.8)
            }
        case .inLibrary:
            item("play.fill", String(localized: "Abspielen"))
        case .failed:
            item("arrow.clockwise", String(localized: "Nochmal versuchen"))
        }
    }

    private func item(_ icon: String, _ text: String) -> some View {
        HStack(spacing: mode == .phone ? 9 : SwiftlyTokens.Spacing.sm) {   // token-lint: allow draft 7 button icon gap
            Image(icon: icon, size: 17).holenIconGrow()
            Text(verbatim: text).lineLimit(1).minimumScaleFactor(mode == .phone ? 0.8 : 1)
        }
    }

    private func filled(_ state: DnRequestState) -> Bool {
        switch state {
        case .notInLibrary, .inLibrary: true
        default: false
        }
    }

    private func share(_ state: DnRequestState) -> Double? {
        if case .downloading(let percent, _) = state { return Double(percent) / 100 }
        return nil
    }

    private func enabled(_ state: DnRequestState) -> Bool {
        switch state {
        case .notInLibrary, .failed: true
        case .inLibrary(let id): id != nil
        default: false
        }
    }

    private func note(_ state: DnRequestState) -> (text: String, tone: HolenTone)? {
        switch state {
        case .notInLibrary: (String(localized: "Kommt in deine Bibliothek"), .quiet)
        case .downloading: dropped.part.downloads.first { $0.key == key }?.etaLine.map { ($0, .quiet) }
        case .failed(let reason): (HolenWords.failure(reason), .error)
        default: nil
        }
    }

    private func act(_ state: DnRequestState) {
        switch state {
        case .notInLibrary: dropped.get(key)
        case .failed: dropped.retry(key)
        case .inLibrary(let id): if let id { openLibrary(id) }
        default: break
        }
    }
}

/// Abspielen's shape with the fill of a running fetch growing inside (`music.button-radius` 16, `music.button-height` 52).
struct HolenButtonStyle: ButtonStyle {
    let filled: Bool
    var share: Double?
    var mode: HolenMode = .platform

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: CGFloat(SwiftlyDesignTokens.Touch.musicButtonRadius), style: .circular)
        configuration.label
            .holenButtonFont()
            .foregroundStyle(filled ? Theme.onAccent : Theme.font)
            .frame(maxWidth: .infinity)
            .frame(height: CGFloat(SwiftlyDesignTokens.Touch.musicButtonHeight))
            .background {
                ZStack(alignment: .leading) {
                    shape.fill(filled ? Color.white.opacity(configuration.isPressed ? 0.75 : 1)   // token-lint: allow primary fill, same as PrimaryButtonStyle
                                      : Color.white.opacity(configuration.isPressed ? 0.2 : 0.12))   // token-lint: allow onTint/fill #FFFFFF1F
                    if let share {
                        GeometryReader { proxy in
                            Rectangle().fill(Color.white.opacity(0.12))   // token-lint: allow onTint/fill, the Laedt fill
                                .frame(width: proxy.size.width * share)
                                .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.4), value: share)   // token-lint: allow progress catches up
                        }
                        .clipShape(shape)
                    }
                }
            }
            .scaleEffect(configuration.isPressed && !Theme.motionReduced ? 0.97 : 1)
            .animation(mode == .phone ? Theme.pressCurve(configuration.isPressed) : nil, value: configuration.isPressed)
    }
}
