import SwiftUI

// One switcher family ("Wechsler"): choosing who watches. As a full screen ("Wer schaut?": round pictures in a grid) and as
// a list inside a group (the people of a server with a check on the one who is active, the other servers, "add").
// Picture, name, check, press and the hairline are written once. Model-free: people and servers in, taps out.

/// What the switcher is.
public enum SwiftlySwitcherMode: Sendable, Equatable {
    /// "Wer schaut?": round pictures in a grid, one tile per person.
    case screen
    /// Rows for a group: the people of the server, then the other servers.
    case list
    /// "Wer schaut?" in the launch sheet (element-16 `.fr`): one server's people side by side, the active one ringed in
    /// the accent; more than four wrap into a next line (never a sideways scroll: the sheet pages sideways by server).
    case row
    /// "Wer schaut?" as the launch full screen on the phone (Apple TV's profile picker): two big round pictures a line,
    /// centred, the name under each. No ring: nobody is "on" a profile yet, the last used one is not marked.
    case stage
}

/// One person. `name` and `under` come from the server and are shown as they are.
public struct SwiftlySwitcherPerson: Identifiable, Equatable, Sendable {
    public let id: String
    public var name: String
    /// A second line (the kind of server).
    public var under: String?
    public var image: URL?
    /// The picture already in hand (the app's image memory): drawn in the first frame, nothing is fetched.
    public var picture: Image?
    /// The person who is active now (the check).
    public var active: Bool
    /// The switch to this person is running.
    public var loading: Bool

    public init(id: String, name: String, under: String? = nil, image: URL? = nil, picture: Image? = nil,
                active: Bool = false, loading: Bool = false) {
        self.id = id
        self.name = name
        self.under = under
        self.image = image
        self.picture = picture
        self.active = active
        self.loading = loading
    }
}

/// Another server in the list.
public struct SwiftlySwitcherServer: Identifiable, Equatable, Sendable {
    public let id: String
    public var name: String
    /// The person who is signed in there.
    public var person: String?
    /// The server does not answer: its row is dimmed and takes no tap.
    public var reachable: Bool

    public init(id: String, name: String, person: String? = nil, reachable: Bool = true) {
        self.id = id
        self.name = name
        self.person = person
        self.reachable = reachable
    }
}

/// The round picture of a person: the picture in hand at once, else the server's image faded in, the first letter
/// while it is missing.
public struct SwiftlyAvatar: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let name: String
    private let image: URL?
    private let picture: Image?
    private let size: CGFloat
    private let ring: Color?
    private let ringWidth: CGFloat
    private let awaiting: Bool

    /// - picture: the decoded picture when the app already has it; it stands in the first frame, no fetch, no fade.
    /// - ring: a stroke around the circle (selection, the profile area); none by default.
    /// - awaiting: the app is fetching the picture itself: the circle stays empty instead of showing the letter first.
    public init(name: String, image: URL? = nil, picture: Image? = nil, size: CGFloat,
                ring: Color? = nil, ringWidth: CGFloat = 1, awaiting: Bool = false) {
        self.name = name
        self.image = image
        self.picture = picture
        self.size = size
        self.ring = ring
        self.ringWidth = ringWidth
        self.awaiting = awaiting
    }

    public var body: some View {
        ZStack {
            Circle().fill(SwiftlyTokens.Colors.surfaceRaised.color)
            if !awaiting || picture != nil {
                Text(verbatim: String(name.trimmingCharacters(in: .whitespaces).prefix(1)).uppercased())
                    .partDrawnText(size * 0.42, weight: .semibold)
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
            }
            if let picture {
                picture.resizable().scaledToFill().clipShape(Circle())
            } else if let image {
                // Arrives later: faded in, never popped.
                SwiftlyFace(url: image, arrival: AnyTransition.opacity.animation(SwiftlyMotion.animation(.standard, reduceMotion: reduceMotion)))
                    .clipShape(Circle())
            }
        }
        .frame(width: size, height: size)
        .overlay { if let ring { Circle().strokeBorder(ring, lineWidth: ringWidth) } }
        .accessibilityHidden(true)
    }
}

/// The switcher. Pure layout; the page owns what a tap does.
public struct SwiftlySwitcher: View {
    @Environment(\.swiftlyTypeface) private var typeface
    @Environment(\.swiftlyRowSize) private var placeSize
    @Environment(\.swiftlyRowInGroup) private var inGroup
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var widthClass
    #endif
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let mode: SwiftlySwitcherMode
    private let people: [SwiftlySwitcherPerson]
    private let servers: [SwiftlySwitcherServer]
    private let pick: (String) -> Void
    private let pickServer: (String) -> Void
    private let other: (title: LocalizedStringKey, glyph: Image, action: () -> Void)?
    private let checkGlyph: Image
    private let accent: Color
    private let line: Color
    private let chosen: String?
    private let flies: Bool
    private let settle: CGSize?
    private let caption: LocalizedStringKey?
    private let big: Bool
    private let oneLine: Bool
    private let avatarFrame: ((String, CGRect) -> Void)?

    /// - Parameters:
    ///   - other: the last tile or row ("Andere Person", "Konto hinzufügen"): its word, glyph and action.
    ///   - checkGlyph: the app's check mark (the package draws no symbol font of its own).
    ///   - chosen: `.stage` only: the person just picked. The others fade out and this one settles a little toward
    ///     the centre while the page behind comes up (the Apple TV picker's answer to a press). Animated by the caller's
    ///     transaction; under Reduce Motion nothing travels.
    ///   - flies: `.stage` only: the caller draws the chosen picture itself and carries it away (a flight to the header), so
    ///     the chosen tile's own picture goes out at once and nothing settles.
    ///   - settle: `.stage` only: where the chosen tile (picture and name) glides to, as an offset from where it stands
    ///     (the cold start's "to the middle"); without it the tile settles by `pickSettleTravel`.
    ///   - caption: `.stage` only: one quiet line under the chosen name ("Lade …"), faded in once someone is chosen.
    ///   - big: `.stage` only: a wide window (iPad, Mac): larger pictures, up to four side by side, more in lines of three.
    ///   - oneLine: `.screen` only: everybody side by side; the caller scrolls the line when it is wider than the screen.
    ///   - avatarFrame: `.stage` and `.screen`: reports each person's picture frame in global coordinates, for that flight.
    public init(_ mode: SwiftlySwitcherMode, people: [SwiftlySwitcherPerson], servers: [SwiftlySwitcherServer] = [],
                other: (title: LocalizedStringKey, glyph: Image, action: () -> Void)? = nil,
                checkGlyph: Image = Image(systemName: "checkmark"),
                accent: Color = SwiftlyTokens.Colors.accentSelection.color,
                line: Color = SwiftlyTokens.Colors.borderHairline.color,
                chosen: String? = nil, flies: Bool = false, settle: CGSize? = nil, caption: LocalizedStringKey? = nil, big: Bool = false, oneLine: Bool = false,
                avatarFrame: ((String, CGRect) -> Void)? = nil,
                pick: @escaping (String) -> Void, pickServer: @escaping (String) -> Void = { _ in }) {
        self.mode = mode
        self.people = people
        self.servers = servers
        self.other = other
        self.checkGlyph = checkGlyph
        self.accent = accent
        self.line = line
        self.chosen = chosen
        self.flies = flies
        self.settle = settle
        self.caption = caption
        self.big = big
        self.oneLine = oneLine
        self.avatarFrame = avatarFrame
        self.pick = pick
        self.pickServer = pickServer
    }

    public var body: some View {
        Group {
            switch mode {
            case .screen: screen
            case .list: list
            case .row: row
            case .stage: stage
            }
        }
        .rowTypeface(typeface)
    }

    // MARK: Row

    private var personAvatar: CGFloat { SwiftlyTokens.Size.avatarPerson }

    /// Four people a line, as many lines as needed.
    static let rowColumns = 4

    private var row: some View {
        let tile = personAvatar + SwiftlyTokens.Spacing.sm
        return LazyVGrid(columns: Array(repeating: GridItem(.fixed(tile), spacing: SwiftlyTokens.Spacing.md, alignment: .top),
                                        count: Self.rowColumns),
                         alignment: .leading, spacing: SwiftlyTokens.Spacing.lg) {
            ForEach(people) { person in
                Button { pick(person.id) } label: {
                    VStack(spacing: SwiftlyTokens.Spacing.sm) {
                        SwiftlyAvatar(name: person.name, image: person.image, picture: person.picture, size: personAvatar)
                            .padding(SwiftlyTokens.State.focusRing + SwiftlyTokens.State.focusRing)
                            .overlay {
                                if person.active {
                                    Circle().strokeBorder(accent, lineWidth: SwiftlyTokens.State.focusRing)
                                }
                            }
                        Text(verbatim: person.name)
                            .partText(SwiftlyTokens.TypeScale.labelChip)
                            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                    .frame(width: tile)
                    .contentShape(Rectangle())
                }
                .buttonStyle(SwiftlySwitcherPress())
                .accessibilityLabel(Text(verbatim: person.name))
                .accessibilityAddTraits(person.active ? .isSelected : [])
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, SwiftlyTokens.Spacing.page)
    }

    // MARK: Stage

    private var stageAvatar: CGFloat { Self.stageAvatar(big: big) }

    /// The stage's picture, a fifth larger in a wide window.
    public static func stageAvatar(big: Bool) -> CGFloat { SwiftlyTokens.Size.avatarStage * (big ? 1.2 : 1) }

    /// How many people stand in one line of the stage.
    public static func stageColumns(people count: Int, big: Bool) -> Int { big ? (count <= 4 ? max(count, 1) : 3) : 2 }

    private var stage: some View {
        let ring = SwiftlyTokens.State.focusRing
        // A wide window leaves a long name more room than its picture.
        let tile = stageAvatar + (big ? SwiftlyTokens.Spacing.valueGap : ring * 4)
        let columns = Self.stageColumns(people: people.count, big: big)
        // Two a line; an odd last person sits centred under the pair, like Apple TV, never alone at the left.
        let rows = stride(from: 0, to: people.count, by: columns).map { Array(people[$0..<min($0 + columns, people.count)]) }
        return VStack(spacing: SwiftlyTokens.Spacing.xl) {
            ForEach(rows, id: \.first?.id) { row in
                HStack(alignment: .top, spacing: big ? SwiftlyTokens.Spacing.md : SwiftlyTokens.Spacing.cardGap) {
                    ForEach(row) { person in
                        let picked = chosen == person.id
                        Button { pick(person.id) } label: {
                            VStack(spacing: SwiftlyTokens.Spacing.sm) {
                                // The ring's room stays so the tile measures the same as the other modes'; no ring is drawn.
                                SwiftlyAvatar(name: person.name, image: person.image, picture: person.picture, size: stageAvatar)
                                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { avatarFrame?(person.id, $0) }
                                    // A flying copy takes over at the same spot: this one goes out in the same frame.
                                    .opacity(flies && picked ? 0 : 1)
                                    .transaction(value: flies && picked) { $0.animation = nil }
                                    .padding(ring + ring)
                                Text(verbatim: person.name)
                                    .partText(SwiftlyTokens.TypeScale.labelFieldMedium)
                                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                                    .lineLimit(1)
                                    .truncationMode(.tail)
                                    // The flying picture carries the person; the name goes with the others (the sheet's exit spring).
                                    .opacity(flies && picked ? 0 : 1)
                                    .animation(SwiftlyMotion.sheetExit, value: flies && picked)
                                if let caption, picked {
                                    Text(caption)
                                        .partText(SwiftlyTokens.TypeScale.labelFieldMedium)
                                        .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                                        .transition(.opacity.animation(SwiftlyMotion.standard.delay(SwiftlyTokens.Motion.select.response)))
                                }
                            }
                            .frame(width: tile)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(SwiftlySwitcherPress(kind: .scale))
                        // Picked: the others go, this one settles toward the centre (transform and opacity only).
                        .opacity(chosen == nil || picked ? 1 : 0)
                        // The others step back a little as they go (the caller's transaction runs it; nothing travels under Reduce Motion).
                        .scaleEffect(chosen != nil && !picked && !reduceMotion ? 0.96 : 1)
                        .offset(picked && !reduceMotion && !flies
                                ? (settle ?? CGSize(width: 0, height: SwiftlyPending.pickSettleTravel)) : .zero)
                        .accessibilityLabel(Text(verbatim: person.name))
                        .accessibilityAddTraits(person.active ? .isSelected : [])
                    }
                }
            }
        }
        .fixedSize(horizontal: true, vertical: false)
    }

    // MARK: Screen

    /// On a wide screen (iPad, Mac) the picker fills a whole display: the pictures grow to the size of the Apple TV app's
    /// profile circles (1.4 x the phone's stage picture); the phone keeps the profile face.
    private var screenAvatar: CGFloat {
        #if os(iOS)
        widthClass == .regular ? (SwiftlyTokens.Size.avatarStage * 1.4).rounded() : SwiftlyTokens.Size.profileFace
        #elseif os(tvOS)
        SwiftlyTVLook.person
        #else
        SwiftlyTokens.Size.profileFace
        #endif
    }

    /// One tile of the grid: a person (or the "other" tile), in the grid's order.
    private enum ScreenTile: Identifiable {
        case person(SwiftlySwitcherPerson)
        case other
        var id: String { switch self { case .person(let p): p.id; case .other: "\u{0}other" } }
    }

    @ViewBuilder private var screen: some View {
        #if os(iOS)
        if widthClass == .regular {
            // The big pictures only where a line of them fits: beside the profile list of an upright iPad the column is
            // narrower than three of them, and the outer ones were cut at its edges (F-413).
            ViewThatFits(in: .horizontal) {
                screen(avatar: screenAvatar).padding(.horizontal, SwiftlyTokens.Spacing.page)
                screen(avatar: SwiftlyTokens.Size.profileFace)
            }
        } else {
            screen(avatar: screenAvatar)
        }
        #else
        screen(avatar: screenAvatar)
        #endif
    }

    private func screen(avatar: CGFloat) -> some View {
        // As many columns as there are tiles (people and the "other" tile), up to three a line (fits the smallest phone). The
        // rows are built by hand, so a last row with fewer tiles stands centred under the others, never at the left (a grid
        // would start it at the left edge; an adaptive one filled the width from the left, so one person stood far left).
        let tiles: [ScreenTile] = people.map { .person($0) } + (other == nil ? [] : [.other])
        #if os(tvOS)
        let columns = max(1, oneLine ? tiles.count : min(tiles.count, 5))  // the TV's width holds five side by side
        let gap = SwiftlyTVLook.personGap, field = SwiftlyTVLook.personField
        #else
        let columns = max(1, min(tiles.count, 3))
        let gap = SwiftlyTokens.Spacing.lg, field = avatar + SwiftlyTokens.Spacing.md
        #endif
        let rows = stride(from: 0, to: tiles.count, by: columns).map { Array(tiles[$0..<min($0 + columns, tiles.count)]) }
        return VStack(spacing: SwiftlyTokens.Spacing.blockGap) {
            ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                HStack(alignment: .top, spacing: gap) {
                    ForEach(row) { tile in
                        Group {
                            switch tile {
                            case .person(let person): personTile(person, avatar: avatar)
                            case .other: otherTile(avatar: avatar)
                            }
                        }
                        .frame(width: field)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity)
    }

    /// The TV's picture grows under focus; touch and pointer keep the dim press.
    private static var screenPress: SwiftlySwitcherPress.Kind {
        #if os(tvOS)
        .scale
        #else
        .dim
        #endif
    }

    private func personTile(_ person: SwiftlySwitcherPerson, avatar: CGFloat) -> some View {
        Button { pick(person.id) } label: {
            VStack(spacing: SwiftlyTokens.Spacing.sm) {
                SwiftlyAvatar(name: person.name, image: person.image, picture: person.picture, size: avatar)
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { avatarFrame?(person.id, $0) }
                Text(verbatim: person.name)
                    .partText(SwiftlyPartsTheme.tvType(SwiftlyTokens.TypeScale.labelChip))
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .lineLimit(2)
                    .multilineTextAlignment(.center)
                // Two people with one name (on two servers): the server's name tells them apart.
                if let under = person.under {
                    Text(verbatim: under)
                        .partText(SwiftlyPartsTheme.tvType(SwiftlyTokens.TypeScale.captionSmall))
                        .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                        .lineLimit(1)
                        .multilineTextAlignment(.center)
                }
            }
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlySwitcherPress(kind: Self.screenPress))
        .accessibilityLabel(Text(verbatim: [person.name, person.under].compactMap { $0 }.joined(separator: ", ")))
    }

    @ViewBuilder private func otherTile(avatar: CGFloat) -> some View {
        if let other {
            Button(action: other.action) {
                VStack(spacing: SwiftlyTokens.Spacing.sm) {
                    other.glyph
                        .partFont(SwiftlyTokens.TypeScale.headingSection)
                        .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                        .frame(width: avatar, height: avatar)
                        .overlay(Circle().strokeBorder(line, lineWidth: SwiftlyTokens.State.focusRing * 0.75))
                    Text(other.title)
                        .partText(SwiftlyPartsTheme.tvType(SwiftlyTokens.TypeScale.labelChip))
                        .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                        .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)
                .contentShape(Rectangle())
            }
            // The TV's focus has to show on this one too.
            .buttonStyle(SwiftlySwitcherPress(kind: Self.screenPress))
        }
    }

    // MARK: List

    /// In the Mac's settings window the people stand in that window's own rows.
    private var inWindow: Bool { placeSize == .window }
    private var rowAvatar: CGFloat { inWindow ? SwiftlyWindowMetric.personPicture : SwiftlyTokens.Size.switcherAvatar }
    private var rowInset: CGFloat { inWindow ? SwiftlyWindowMetric.rowInset : SwiftlyTokens.Spacing.rowPadH }

    private var list: some View {
        VStack(spacing: 0) {
            ForEach(people) { person in
                rowShell(first: person.id == people.first?.id, dimmed: false) {
                    Button { pick(person.id) } label: { personFace(person) }
                        .buttonStyle(SwiftlySwitcherPress(dim: false))
                        .disabled(person.loading)
                        .accessibilityAddTraits(person.active ? .isSelected : [])
                }
            }
            ForEach(servers) { server in
                rowShell(first: false, dimmed: !server.reachable) {
                    Button { pickServer(server.id) } label: { serverFace(server) }
                        .buttonStyle(SwiftlySwitcherPress(dim: false))
                        .disabled(!server.reachable)
                }
            }
            if let other {
                rowShell(first: people.isEmpty && servers.isEmpty, dimmed: false) {
                    Button(action: other.action) { otherFace(other.title, other.glyph) }
                        .buttonStyle(SwiftlySwitcherPress(dim: false))
                }
            }
        }
    }

    /// The hairline above a row (in the text column), drawn the way the settings rows draw theirs.
    private func rowShell<Row: View>(first: Bool, dimmed: Bool, @ViewBuilder _ row: () -> Row) -> some View {
        row()
            .opacity(dimmed ? Double(SwiftlyTokens.State.disabledOpacity) : 1)
            .overlay(alignment: .top) {
                if inGroup || !first {
                    Rectangle().fill(inWindow ? SwiftlyWindowMetric.line.color : line).frame(height: SwiftlyPartsTheme.rowHairline)
                        .padding(.leading, rowInset + rowAvatar + SwiftlyTokens.Spacing.md)
                        .accessibilityHidden(true)
                }
            }
    }

    private func personFace(_ person: SwiftlySwitcherPerson) -> some View {
        rowFace {
            SwiftlyAvatar(name: person.name, image: person.image, picture: person.picture, size: rowAvatar,
                          ring: inWindow ? SwiftlyWindowMetric.fill.color : nil)   // the disc is as dark as the window's group
        } text: {
            Text(verbatim: person.name)
                .partText(inWindow ? SwiftlyWindowMetric.rowTitle : person.active ? SwiftlyTokens.TypeScale.labelRowTitle : SwiftlyTokens.TypeScale.labelRow)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .lineLimit(1)
            if let under = person.under {
                Text(verbatim: under)
                    .partText(SwiftlyTokens.TypeScale.captionSmall)
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                    .lineLimit(1)
            }
        } end: {
            if person.loading {
                SwiftlySpinner(diameter: SwiftlyPartsTheme.spinnerSmall)
            } else if person.active {
                checkGlyph.partFont(SwiftlyTokens.TypeScale.headingCategory).foregroundStyle(accent)
                    .accessibilityHidden(true)
            }
        }
    }

    private func serverFace(_ server: SwiftlySwitcherServer) -> some View {
        rowFace {
            SwiftlyAvatar(name: server.name, image: nil, size: rowAvatar)
        } text: {
            Text(verbatim: server.name)
                .partText(SwiftlyTokens.TypeScale.labelRow)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .lineLimit(1)
        } end: {
            if let person = server.person, server.reachable {
                Text(verbatim: person)
                    .partText(SwiftlyTokens.TypeScale.captionDefault)
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                    .lineLimit(1)
            }
        }
    }

    private func otherFace(_ title: LocalizedStringKey, _ glyph: Image) -> some View {
        rowFace {
            glyph.partFont(SwiftlyTokens.TypeScale.labelRow)
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .frame(width: rowAvatar, height: rowAvatar)
                .accessibilityHidden(true)
        } text: {
            Text(title)
                .partText(SwiftlyTokens.TypeScale.labelRow)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
        } end: { EmptyView() }
    }

    private func rowFace<Lead: View, Text_: View, End: View>(@ViewBuilder _ lead: () -> Lead,
                                                              @ViewBuilder text: () -> Text_,
                                                              @ViewBuilder end: () -> End) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            lead()
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs / 2) { text() }
                .frame(maxWidth: .infinity, alignment: .leading)
            end()
        }
        .padding(.horizontal, rowInset)
        .padding(.vertical, SwiftlyTokens.Spacing.sm)
        .frame(minHeight: inWindow ? SwiftlyWindowMetric.personRow : SwiftlyTokens.Size.rowSettings)
        .contentShape(Rectangle())
    }
}

/// Press of a tile or row: the surface dims (`.dim`), a row shows the pressed tone (`.wash`), a stage picture scales
/// down under the finger and springs back on release (`.scale`, `state.pressed-scale`; no scale under Reduce Motion).
private struct SwiftlySwitcherPress: ButtonStyle {
    enum Kind { case dim, wash, scale }
    var kind: Kind = .dim

    init(kind: Kind = .dim) { self.kind = kind }
    init(dim: Bool) { kind = dim ? .dim : .wash }

    func makeBody(configuration: Configuration) -> some View {
        Press(kind: kind, configuration: configuration)
    }

    private struct Press: View {
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        let kind: Kind
        let configuration: Configuration

        /// A pointer rests on the person (Mac, iPad trackpad); a finger never hovers.
        @State private var hovering = false
        /// Apple TV: the focused person grows like the hovered one (the TV's way of pointing).
        @Environment(\.isFocused) private var focused

        var body: some View {
            let pressed = configuration.isPressed
            #if os(tvOS)
            let pointed = focused
            #else
            let pointed = hovering
            #endif
            // Under a pointer the big picture grows like the focused one on the TV (Mac: hovering the profile picture has to
            // show it), evenly from its middle.
            let grown = kind == .scale && pointed && !pressed && !reduceMotion
            configuration.label
                .opacity(kind == .dim && pressed ? Double(SwiftlyTokens.State.pressedDim) : 1)
                .background(kind == .wash && pressed ? SwiftlyTokens.Colors.surfacePressed.color : .clear)
                .scaleEffect(kind == .scale ? SwiftlyMotion.pressScale(SwiftlyTokens.State.pressedScale, pressed: pressed,
                                                                        reduceMotion: reduceMotion) : 1)
                .animation(kind == .scale ? SwiftlyMotion.animation(.press, exit: !pressed) : nil, value: pressed)
                #if os(tvOS)
                .scaleEffect(grown ? SwiftlyTVLook.personFocus : 1)
                // As one picture: layer by layer the first letter shows through the resting face.
                .compositingGroup()
                .opacity(kind == .scale && !focused ? SwiftlyTVLook.personRest : 1)
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: focused)
                #else
                .scaleEffect(grown ? SwiftlyTileTheme.focusScale : 1)
                #endif
                .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: grown)
                #if !os(tvOS)
                .onHover { hovering = $0 }
                #endif
                .swiftlyProofHover($hovering)
        }
    }
}
