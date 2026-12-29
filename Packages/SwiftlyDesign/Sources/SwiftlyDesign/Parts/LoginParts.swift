import SwiftUI

// The sign-in family: server card, code and PIN cells, the welcome's kind tiles, the person (avatar and name), the
// title block, the quiet text lines and the question dialog. Model-free: marks, texts and colours go in, taps come out.
// What the core says (steps, texts, the Plex PIN, Quick Connect) stays in the app; these parts only draw it.
// The device picks the size (`.tv` is the phone set at ten feet); everything else is the same on all four.

// MARK: - Values no token names yet

extension SwiftlyPartsTheme {
    /// Login values no token names: the gap to the name, the status dot, the placeholder bar, the code type's tracking
    /// and line height, the TV code cell (the source has no TV values yet), lines and the beta tag.
    static let loginCardNameGap: CGFloat = 14
    static let loginStatusDot: CGFloat = 7
    static let loginPlaceholderWidth: CGFloat = 0.55
    static let loginPlaceholderHeight: CGFloat = 16
    static let loginCodeToken = TypeToken(size: SwiftlyTokens.Size.codeFont, weight: .bold, tracking: 0, lineHeight: 38)
    static let loginCodeSplit: CGFloat = 6
    static let loginPinLine: CGFloat = 2
    static let loginAvatarLine: CGFloat = 1.5
    static let loginLetterShare: CGFloat = 0.42
    static let loginBetaHeight: CGFloat = 22
    /// The box of a brand mark on a welcome tile; the mark is fitted into it by the caller.
    static let loginTileMark: CGFloat = 36
}

// MARK: - Look

/// The colours that follow the user's look; the defaults are the design tokens.
public struct SwiftlyLoginLook: @unchecked Sendable {
    public var card: Color
    public var cell: Color
    public var text: Color
    public var quiet: Color
    public var line: Color
    public var accent: Color
    public var warning: Color
    public var scrim: Color
    public var typeface: SwiftlyTypeface?

    public init(card: Color = SwiftlyTokens.Colors.surfaceControl.color, cell: Color = SwiftlyTokens.Colors.surfaceRaised.color,
                text: Color = SwiftlyTokens.Colors.textPrimary.color, quiet: Color = SwiftlyTokens.Colors.textTertiary.color,
                line: Color = SwiftlyTokens.Colors.borderHairline.color, accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                warning: Color = SwiftlyTokens.Colors.stateWarning.color, scrim: Color = SwiftlyTokens.Colors.surfaceOverlay.color,
                typeface: SwiftlyTypeface? = nil) {
        self.card = card; self.cell = cell; self.text = text; self.quiet = quiet; self.line = line
        self.accent = accent; self.warning = warning; self.scrim = scrim; self.typeface = typeface
    }

    public static let tokens = SwiftlyLoginLook()
}

private extension SwiftlyDevice {
    /// Ten feet instead of one arm: the tv set is the phone set at this factor.
    var loginScale: CGFloat { self == .tv ? SwiftlyPartsTheme.tvScale : 1 }
}

private struct LoginTypeface: ViewModifier {
    let look: SwiftlyLoginLook
    func body(content: Content) -> some View { content.environment(\.swiftlyTypeface, look.typeface ?? SwiftlyTypeface.onest) }
}

// MARK: - Server card

/// What the card says about the connection, in one dot and a word.
public struct SwiftlyServerCardStatus {
    public enum Tone: Sendable { case good, warning }
    public var text: Text
    public var tone: Tone
    public init(_ text: Text, tone: Tone = .good) { self.text = text; self.tone = tone }
}

/// The brand's own mark as the card and the pill show it: its file at the kind's height, and the name beside it where the
/// brand has no wordmark in the file. Never redrawn.
public struct SwiftlyServerMark: View {
    private let logo: Image?
    private let height: CGFloat
    private let word: Text?
    private let wordToken: TypeToken
    private let look: SwiftlyLoginLook

    /// `wordToken` is the pill's size by default; a tile sets a larger one.
    public init(logo: Image?, height: CGFloat, word: Text? = nil, wordToken: TypeToken = SwiftlyTokens.TypeScale.labelMiniTitle,
                look: SwiftlyLoginLook = .tokens) {
        self.logo = logo; self.height = height; self.word = word; self.wordToken = wordToken; self.look = look
    }

    public var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm - SwiftlyTokens.Spacing.xs / 2) {
            if let logo { logo.resizable().scaledToFit().frame(height: height) }
            if let word { word.partText(wordToken).foregroundStyle(look.text) }
        }
        .modifier(LoginTypeface(look: look))
    }
}

/// **The server card.** On the page while the server is still being checked (no name yet: a breathing bar, the typed
/// address under it) and filled in when the answer is there, so the card morphs instead of being replaced.
public struct SwiftlyServerCard<Mark: View>: View {
    private let mark: Mark
    private let name: Text?
    private let host: Text
    private let status: SwiftlyServerCardStatus?
    private let device: SwiftlyDevice
    private let look: SwiftlyLoginLook

    public init(mark: Mark, name: Text?, host: Text, status: SwiftlyServerCardStatus? = nil,
                device: SwiftlyDevice = .current, look: SwiftlyLoginLook = .tokens) {
        self.mark = mark; self.name = name; self.host = host; self.status = status; self.device = device; self.look = look
    }

    public var body: some View {
        let k = device.loginScale
        VStack(alignment: .leading, spacing: 0) {
            ZStack(alignment: .trailing) {
                HStack { mark; Spacer(minLength: 0) }
                if let status { statusLine(status, k: k) }
            }
            .frame(height: SwiftlyTokens.Size.brandLine * k)
            Group {
                if let name {
                    name.partText(SwiftlyTokens.TypeScale.headingState.scaled(k)).foregroundStyle(look.text).lineLimit(1)
                } else {
                    GeometryReader { box in
                        RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous).fill(look.cell)
                            .frame(width: box.size.width * SwiftlyPartsTheme.loginPlaceholderWidth,
                                   height: SwiftlyPartsTheme.loginPlaceholderHeight * k)
                            .swiftlyBreathing()
                    }
                    .frame(height: SwiftlyTokens.TypeScale.headingState.lineHeight * k)
                }
            }
            .padding(.top, SwiftlyPartsTheme.loginCardNameGap * k)
            host.partText(SwiftlyTokens.TypeScale.captionDefault.scaled(k)).foregroundStyle(look.quiet).lineLimit(1)
                .padding(.top, SwiftlyTokens.Size.insetFine)
        }
        .padding(.horizontal, SwiftlyTokens.Size.serverCardPadX * k)
        .padding(.top, SwiftlyTokens.Size.serverCardPadX * k)
        .padding(.bottom, SwiftlyTokens.Size.serverCardPadY * k)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(look.card, in: RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
        .modifier(LoginTypeface(look: look))
        .accessibilityElement(children: .combine)
    }

    private func statusLine(_ status: SwiftlyServerCardStatus, k: CGFloat) -> some View {
        let tone = status.tone == .warning ? look.warning : look.accent
        return HStack(spacing: SwiftlyTokens.Spacing.sm - SwiftlyTokens.Spacing.xs / 2) {
            Circle().fill(tone).frame(width: SwiftlyPartsTheme.loginStatusDot * k, height: SwiftlyPartsTheme.loginStatusDot * k)
            status.text.partText(SwiftlyTokens.TypeScale.captionDefault.scaled(k))
                .foregroundStyle(status.tone == .warning ? look.warning : look.quiet)
        }
    }
}

// MARK: - Codes

/// **A code in single cells** (Quick Connect, the Plex link): nobody reads six characters in a row off a screen without
/// errors. `slots` keeps empty cells while the code is not there yet; `split` leaves a gap after that many cells;
/// `active` marks the cell the next character goes into; `dimmed` greys a code that has expired.
public struct SwiftlyCode: View {
    private let characters: [Character]
    private let slots: Int
    private let split: Int?
    private let active: Int?
    private let dimmed: Bool
    private let device: SwiftlyDevice
    private let look: SwiftlyLoginLook

    public init(_ characters: [Character], slots: Int? = nil, split: Int? = nil, active: Int? = nil, dimmed: Bool = false,
                device: SwiftlyDevice = .current, look: SwiftlyLoginLook = .tokens) {
        self.characters = characters; self.slots = max(slots ?? characters.count, characters.count)
        self.split = split; self.active = active; self.dimmed = dimmed; self.device = device; self.look = look
    }

    public var body: some View {
        let tv = device == .tv
        let cell = tv ? CGSize(width: SwiftlyTokens.TV.Metrics.codeCellW, height: SwiftlyTokens.TV.Metrics.codeCellH) : CGSize(width: SwiftlyTokens.Size.codeCellW, height: SwiftlyTokens.Size.codeCellH)
        let token = tv ? SwiftlyPartsTheme.loginCodeToken.scaled(SwiftlyTokens.TV.Metrics.codeFont / SwiftlyTokens.Size.codeFont) : SwiftlyPartsTheme.loginCodeToken
        let radius = tv ? SwiftlyTokens.Radius.tile : SwiftlyTokens.Radius.field
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        HStack(spacing: tv ? SwiftlyTokens.Spacing.md : SwiftlyTokens.Spacing.sm) {
            ForEach(0..<slots, id: \.self) { i in
                if let split, i == split { Color.clear.frame(width: SwiftlyPartsTheme.loginCodeSplit) }
                Text(i < characters.count ? String(characters[i]) : " ")
                    .partText(token).monospacedDigit()
                    .foregroundStyle(dimmed ? look.quiet : look.text)
                    .modifier(CodeCell(size: cell, shares: slots >= 8))
                    .background(look.cell, in: shape)
                    .overlay { shape.strokeBorder(look.text, lineWidth: active == i ? SwiftlyPartsTheme.loginPinLine : 0) }
            }
        }
        .modifier(LoginTypeface(look: look))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: characters.map(String.init).joined(separator: " ")))
    }
}

/// The size of a code's cell. Eight cells (connecting a device) are wider than a phone, so they share its width evenly;
/// shorter codes keep the fixed size.
private struct CodeCell: ViewModifier {
    let size: CGSize
    let shares: Bool

    func body(content: Content) -> some View {
        if shares {
            content.lineLimit(1).fixedSize()
                .frame(minWidth: 0, idealWidth: size.width, maxWidth: size.width).frame(height: size.height)
        } else {
            content.frame(width: size.width, height: size.height)
        }
    }
}

/// The PIN's cells: a dot for every digit typed, the stronger edge on the cell the next digit goes into.
public struct SwiftlyPinCells: View {
    private let filled: Int
    private let count: Int
    private let showsActive: Bool
    private let device: SwiftlyDevice
    private let look: SwiftlyLoginLook

    public init(filled: Int, count: Int = 4, showsActive: Bool = true, device: SwiftlyDevice = .current, look: SwiftlyLoginLook = .tokens) {
        self.filled = filled; self.count = count; self.showsActive = showsActive; self.device = device; self.look = look
    }

    public var body: some View {
        let k = device.loginScale
        let shape = RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.field, style: .continuous)
        HStack(spacing: SwiftlyTokens.Spacing.md * k) {
            ForEach(0..<count, id: \.self) { i in
                shape.fill(look.card)
                    .overlay(shape.strokeBorder(look.text, lineWidth: showsActive && i == min(filled, count - 1) ? SwiftlyPartsTheme.loginPinLine : 0))
                    .overlay(Circle().fill(look.text).frame(width: SwiftlyTokens.Size.pinDot * k, height: SwiftlyTokens.Size.pinDot * k)
                        .opacity(i < filled ? 1 : 0))
                    .frame(width: SwiftlyTokens.Size.pinCellW * k, height: SwiftlyTokens.Size.pinCellH * k)
            }
        }
    }
}

// MARK: - People

/// The round person: the picture when there is one, else the first letter.
public struct SwiftlyLoginAvatar: View {
    private let name: String
    private let image: String?
    private let size: CGFloat
    private let look: SwiftlyLoginLook

    public init(name: String, image: String? = nil, size: CGFloat? = nil, look: SwiftlyLoginLook = .tokens) {
        self.name = name; self.image = image; self.size = size ?? SwiftlyTokens.Size.profileFace; self.look = look
    }

    public var body: some View {
        ZStack {
            Circle().fill(look.cell)
            Text(String(name.trimmingCharacters(in: .whitespaces).prefix(1)).uppercased())
                .partDrawnText(size * SwiftlyPartsTheme.loginLetterShare, weight: .semibold)
                .foregroundStyle(look.quiet)
            if let image, let url = URL(string: image) {
                SwiftlyFace(url: url).clipShape(Circle())
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// A person's picture from the server, kept in hand once it has arrived: when the avatar is built again (the greeting is
/// drawn anew during the hand-over to Start) the picture stands in the first frame. `AsyncImage` fetched it again each
/// time and showed the grey circle with the letter meanwhile.
struct SwiftlyFace: View {
    let url: URL
    /// How a picture that arrives later comes in, for the account lists: they also ask again each time, a person may have a new
    /// picture. `nil` (the sign-in): it simply stands there, and once is enough.
    let arrival: AnyTransition?
    @State private var shown: (url: URL, picture: Image)?

    init(url: URL, arrival: AnyTransition? = nil) {
        self.url = url; self.arrival = arrival
        _shown = State(initialValue: SwiftlyFaces.kept(url).map { (url, $0) })
    }

    var body: some View {
        ZStack {
            // Never another person's picture while the own one is on its way.
            if let shown, shown.url == url { shown.picture.resizable().scaledToFill().transition(arrival ?? AnyTransition.identity) }
        }
        .task(id: url) {
            if let kept = SwiftlyFaces.kept(url) {
                shown = (url, kept)
                if arrival == nil { return }
            }
            if let picture = await SwiftlyFaces.fetch(url), !Task.isCancelled { shown = (url, picture) }
        }
    }
}

/// The people's pictures. This package knows no server: the app says how one is fetched (`load`), so a server that wants the
/// user's own headers gets them here too.
@MainActor
public enum SwiftlyFaces {
    /// The bytes of a picture, `nil` when there is none. Without an app that sets it: a plain fetch.
    public static var load: @Sendable (URL) async -> Data? = { url in
        guard let (data, answer) = try? await URLSession.shared.data(from: url),
              (answer as? HTTPURLResponse).map({ (200..<300).contains($0.statusCode) }) ?? true else { return nil }
        return data
    }

    private static var pictures: [URL: Image] = [:]

    static func kept(_ url: URL) -> Image? { pictures[url] }

    static func fetch(_ url: URL) async -> Image? {
        guard let data = await load(url) else { return nil }
        #if canImport(UIKit)
        guard let decoded = UIImage(data: data) else { return nil }
        let picture = Image(uiImage: decoded)
        #else
        guard let decoded = NSImage(data: data) else { return nil }
        let picture = Image(nsImage: decoded)
        #endif
        // A handful of faces at most (the people of one server); nothing to evict.
        if pictures.count > 64 { pictures.removeAll() }
        pictures[url] = picture
        return picture
    }
}

private struct SwiftlyPersonStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .scaleEffect(SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedScale, pressed: pressed, reduceMotion: reduceMotion))
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
    }
}

/// A person on "Wer schaut?" or the Plex profiles: the picture over the name. `add` is the empty circle with a plus
/// ("Andere Person"); `locked` puts a small lock before the name (a profile with a PIN).
public struct SwiftlyPerson: View {
    private let name: Text
    private let label: String
    private let image: String?
    private let plus: Image?
    private let lock: Image?
    private let look: SwiftlyLoginLook
    private let action: () -> Void

    /// A person. `lock` is the lock glyph of a protected profile.
    public init(name: String, image: String? = nil, lock: Image? = nil, look: SwiftlyLoginLook = .tokens, action: @escaping () -> Void) {
        self.name = Text(verbatim: name); self.label = name; self.image = image; self.plus = nil; self.lock = lock
        self.look = look; self.action = action
    }

    /// The add circle with its plus glyph and a translated label.
    public init(add label: Text, plus: Image, look: SwiftlyLoginLook = .tokens, action: @escaping () -> Void) {
        self.name = label; self.label = ""; self.image = nil; self.plus = plus; self.lock = nil
        self.look = look; self.action = action
    }

    public var body: some View {
        Button(action: action) {
            VStack(spacing: SwiftlyTokens.Spacing.sm) {
                if let plus {
                    plus.partFont(SwiftlyTokens.TypeScale.headingSection).foregroundStyle(look.quiet)
                        .frame(width: SwiftlyTokens.Size.profileFace, height: SwiftlyTokens.Size.profileFace)
                        .overlay(Circle().strokeBorder(look.line, lineWidth: SwiftlyPartsTheme.loginAvatarLine))
                } else {
                    SwiftlyLoginAvatar(name: label, image: image, look: look)
                }
                HStack(spacing: SwiftlyTokens.Spacing.xs) {
                    if let lock { lock.partFont(SwiftlyTokens.TypeScale.captionSmall) }
                    name.partText(SwiftlyTokens.TypeScale.labelChip).lineLimit(2).multilineTextAlignment(.center)
                }
                .foregroundStyle(plus == nil ? look.text : look.quiet)
            }
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyPersonStyle())
        .modifier(LoginTypeface(look: look))
    }
}

/// The people in a grid that grows with the width.
public struct SwiftlyPeople<Content: View>: View {
    private let content: Content
    public init(@ViewBuilder content: () -> Content) { self.content = content() }
    public var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: SwiftlyTokens.Size.profileFace + SwiftlyTokens.Spacing.md),
                                     spacing: SwiftlyTokens.Spacing.lg, alignment: .top)],
                  spacing: SwiftlyTokens.Spacing.blockGap) { content }
    }
}

// MARK: - Welcome: which server

/// One tile of the welcome grid: the brand's own mark, its name under it where the mark is no wordmark.
public struct SwiftlyKindChoice: Identifiable {
    public let id: String
    /// The brand's mark, sized by the caller (never redrawn); the tile centres it in a box of `SwiftlyPartsTheme.loginTileMark`.
    public var mark: AnyView
    /// The visible name under the mark; `nil` when the mark is the brand's wordmark and already says it.
    public var name: Text?
    /// What VoiceOver says for the tile ("Plex-Konto" where the tile shows the Plex wordmark).
    public var label: Text
    public var identifier: String
    public var action: () -> Void

    public init(id: String, mark: AnyView, name: Text?, label: Text, identifier: String, action: @escaping () -> Void) {
        self.id = id; self.mark = mark; self.name = name; self.label = label
        self.identifier = identifier; self.action = action
    }
}

/// **Which server** (Player and Music): the kinds as a two-column grid of equal tiles, the brands' own marks with the name
/// under each where the mark is no wordmark; found servers stand above it as rows. Filled in reading order: top left, top right, bottom left, bottom
/// right. A heading (the quiet group heading of the settings) goes above when the grid follows other groups. The tiles
/// press like the neighbouring rows (`SwiftlyWashPressStyle`), the fill and corner follow the groups.
public struct SwiftlyKindGrid: View {
    private let choices: [SwiftlyKindChoice]
    private let title: Text?
    private let margin: CGFloat
    private let centersLast: Bool
    private let columns: Int
    private let look: SwiftlyLoginLook

    /// `margin` is the page margin the groups above use (`SwiftlySettingGroup`'s default for the size).
    /// `centersLast`: an odd last choice stands in the middle under the others (Swiftly Music's three services).
    /// `columns`: tiles a line; two on the phone, all three of Music's side by side in a wide window.
    public init(_ choices: [SwiftlyKindChoice], title: Text? = nil, margin: CGFloat = SwiftlyTokens.Spacing.page,
                centersLast: Bool = false, columns: Int = 2, look: SwiftlyLoginLook = .tokens) {
        self.choices = choices; self.title = title; self.margin = margin; self.centersLast = centersLast; self.columns = max(columns, 1); self.look = look
    }

    /// `columns` per line; a last line with fewer keeps the width of its tiles.
    private var lines: [[SwiftlyKindChoice]] { stride(from: 0, to: choices.count, by: columns).map { Array(choices[$0..<min($0 + columns, choices.count)]) } }

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: SwiftlyCorner.group, style: .continuous) }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let title {
                title
                    .partText(SwiftlyTokens.TypeScale.labelTile)
                    .foregroundStyle(look.quiet)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, SwiftlyTokens.Spacing.rowPadH + SwiftlyTokens.Spacing.xs)
                    .padding(.bottom, SwiftlyTokens.Spacing.md)
                    .accessibilityAddTraits(.isHeader)
            }
            VStack(spacing: SwiftlyTokens.Spacing.tileGap) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    if centersLast, columns == 2, line.count == 1 {
                        // The hidden pair gives the line its size, so the tile is exactly as wide as the ones above.
                        HStack(spacing: SwiftlyTokens.Spacing.tileGap) { tile(line[0]); tile(line[0]) }
                            .hidden()
                            .overlay {
                                GeometryReader { room in
                                    tile(line[0])
                                        .frame(width: max((room.size.width - SwiftlyTokens.Spacing.tileGap) / 2, 0))
                                        .frame(maxWidth: .infinity)
                                }
                            }
                    } else {
                        HStack(spacing: SwiftlyTokens.Spacing.tileGap) {
                            ForEach(line) { tile($0) }
                            ForEach(line.count..<max(columns, line.count), id: \.self) { _ in Color.clear.frame(maxWidth: .infinity, maxHeight: 0) }
                        }
                    }
                }
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.groupTop)
        .padding(.horizontal, margin)
        .modifier(LoginTypeface(look: look))
    }

    private func tile(_ c: SwiftlyKindChoice) -> some View {
        Button(action: c.action) {
            VStack(spacing: SwiftlyTokens.Spacing.md) {
                // The mark keeps its size at every text size; the name under it follows the system size.
                c.mark.frame(height: SwiftlyPartsTheme.loginTileMark)
                if let name = c.name {
                    name.partText(SwiftlyTokens.TypeScale.labelRowTitle)
                        .foregroundStyle(look.text)
                        .multilineTextAlignment(.center)
                        .lineLimit(2)
                }
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.md)
            .padding(.vertical, SwiftlyTokens.Spacing.lg)
            .frame(maxWidth: .infinity, minHeight: SwiftlyTokens.Size.welcomeTileSmall)
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyWashPressStyle())
        .background(look.card, in: shape)
        .clipShape(shape)
        .accessibilityLabel(c.label)
        .accessibilityIdentifier(c.identifier)
    }
}

// MARK: - Texts

/// The title block of a step: the headline, one line under it, the Plex account and the small print.
public struct SwiftlyLoginTitle: View {
    private let title: String?
    private let line: String?
    private let account: String?
    private let note: String?
    private let look: SwiftlyLoginLook
    /// Left like a settings page title (one frame that matches settings); centred pages (code, hello) keep the middle.
    private let leading: Bool

    /// `title` is `nil` when the subpage header already says it.
    public init(title: String?, line: String? = nil, account: String? = nil, note: String? = nil, look: SwiftlyLoginLook = .tokens,
                leading: Bool = false) {
        self.title = title; self.line = line; self.account = account; self.note = note; self.look = look; self.leading = leading
    }

    private var textAlign: TextAlignment { leading ? .leading : .center }

    private func has(_ s: String?) -> String? { s.flatMap { $0.isEmpty ? nil : $0 } }

    public var body: some View {
        VStack(alignment: leading ? .leading : .center, spacing: SwiftlyTokens.Spacing.sm) {
            if let title = has(title) {
                Text(verbatim: title).partText(SwiftlyTokens.TypeScale.titleLarge).foregroundStyle(look.text)
                    .multilineTextAlignment(textAlign).accessibilityAddTraits(.isHeader)
            }
            if let line = has(line) {
                Text(verbatim: line).partText(SwiftlyTokens.TypeScale.bodyDefault).foregroundStyle(look.quiet).multilineTextAlignment(textAlign)
            }
            if let account = has(account) {
                Text(verbatim: account).partText(SwiftlyTokens.TypeScale.labelGroup).foregroundStyle(look.quiet)
                    .multilineTextAlignment(textAlign).accessibilityIdentifier("login-account")
            }
            if let note = has(note) {
                Text(verbatim: note).partText(SwiftlyTokens.TypeScale.captionDefault).foregroundStyle(look.quiet)
                    .multilineTextAlignment(textAlign).accessibilityIdentifier("login-note")
            }
        }
        .frame(maxWidth: .infinity, alignment: leading ? .leading : .center)
        .modifier(LoginTypeface(look: look))
    }
}

/// One line of text on a step's page.
public struct SwiftlyLoginText: View {
    public enum Role: Sendable {
        /// Under the title, centred (the plex.tv/link line).
        case line
        /// The small print, centred.
        case note
        /// An error under a field: centred like the rest of the page, in the error colour (never the accent: that is the link's).
        case error
        /// The hint and the wait line under a code, centred.
        case hint
    }

    private let text: String?
    private let role: Role
    private let look: SwiftlyLoginLook

    public init(_ text: String?, role: Role, look: SwiftlyLoginLook = .tokens) { self.text = text; self.role = role; self.look = look }

    public var body: some View {
        if let text {
            switch role {
            case .error:
                Text(verbatim: text).partText(SwiftlyTokens.TypeScale.bodySmall).foregroundStyle(SwiftlyTokens.Colors.stateError.color)
                    .multilineTextAlignment(.center).frame(maxWidth: .infinity, alignment: .center).padding(.top, SwiftlyTokens.Spacing.sm)
                    .modifier(LoginTypeface(look: look))
            case .line:
                Text(verbatim: text).partText(SwiftlyTokens.TypeScale.bodyDefault).foregroundStyle(look.quiet).multilineTextAlignment(.center)
                    .modifier(LoginTypeface(look: look))
            case .note:
                Text(verbatim: text).partText(SwiftlyTokens.TypeScale.captionDefault).foregroundStyle(look.quiet).multilineTextAlignment(.center)
                    .modifier(LoginTypeface(look: look))
            case .hint:
                Text(verbatim: text).partText(SwiftlyTokens.TypeScale.bodySmall).foregroundStyle(look.quiet).multilineTextAlignment(.center)
                    .monospacedDigit().modifier(LoginTypeface(look: look))
            }
        }
    }
}

// MARK: - The question

/// The http question: the page dimmed, one dialog, two equal buttons.
public struct SwiftlyAskDialog: View {
    private let title: Text
    private let text: Text?
    private let cancel: Text
    private let confirm: Text
    private let onCancel: () -> Void
    private let onConfirm: () -> Void
    private let look: SwiftlyLoginLook
    private let buttons: SwiftlyButtonLook

    public init(title: Text, text: Text? = nil, cancel: Text, confirm: Text, look: SwiftlyLoginLook = .tokens,
                buttons: SwiftlyButtonLook = .tokens, onCancel: @escaping () -> Void, onConfirm: @escaping () -> Void) {
        self.title = title; self.text = text; self.cancel = cancel; self.confirm = confirm
        self.look = look; self.buttons = buttons; self.onCancel = onCancel; self.onConfirm = onConfirm
    }

    public var body: some View {
        ZStack {
            look.scrim.ignoresSafeArea()
            VStack(spacing: SwiftlyTokens.Spacing.md) {
                title.partText(SwiftlyTokens.TypeScale.headingCategory).foregroundStyle(look.text).multilineTextAlignment(.center)
                if let text {
                    text.partText(SwiftlyTokens.TypeScale.bodySmall).foregroundStyle(look.quiet).multilineTextAlignment(.center)
                }
                HStack(spacing: SwiftlyTokens.Spacing.sm + SwiftlyTokens.Spacing.xs / 2) {
                    Button(action: onCancel) { cancel }
                        .buttonStyle(SwiftlyButtonStyle(.secondary, size: .regular, look: buttons, typeface: look.typeface))
                    Button(action: onConfirm) { confirm }
                        .buttonStyle(SwiftlyButtonStyle(.primary, size: .regular, look: buttons, typeface: look.typeface))
                }
                .padding(.top, SwiftlyTokens.Spacing.sm)
            }
            .padding(SwiftlyTokens.Spacing.xl - SwiftlyTokens.Size.insetFine)
            .frame(maxWidth: SwiftlyTokens.Size.httpDialog)
            .background(look.card, in: RoundedRectangle(cornerRadius: SwiftlyCorner.card, style: .continuous))
            .padding(.horizontal, SwiftlyTokens.Spacing.xl)
        }
        .modifier(LoginTypeface(look: look))
        .accessibilityAddTraits(.isModal)
    }
}

// MARK: - The shake

private struct SwiftlyShakeEffect: GeometryEffect {
    var amount: CGFloat
    var animatableData: CGFloat { get { amount } set { amount = newValue } }
    func effectValue(size: CGSize) -> ProjectionTransform {
        ProjectionTransform(CGAffineTransform(translationX: SwiftlyTokens.Size.shake * sin(amount * .pi * 4), y: 0))
    }
}

private struct SwiftlyShakeOnChange: ViewModifier {
    let count: UInt32
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var amount: CGFloat = 0
    func body(content: Content) -> some View {
        content.modifier(SwiftlyShakeEffect(amount: amount))
            .onChange(of: count) { _, _ in
                guard !reduceMotion else { return }
                withAnimation(SwiftlyMotion.shake) { amount += 1 }
            }
    }
}

extension View {
    /// The wrong-password shake: the core bumps a counter, the view moves sideways once per bump.
    public func swiftlyShake(on count: UInt32) -> some View { modifier(SwiftlyShakeOnChange(count: count)) }
}
