import SwiftUI

// The rows of the Mac's settings window (`SwiftlyRowSize.window`). A page keeps the rows it has on iPhone and iPad and adds, per row,
// what the window shows in place of an arrow: `.inWindow(.menu(...))`, `.inWindow(.slider(...))`, `.inWindow(.button(...))`. Outside
// the window the addition does nothing. The window sets `\.swiftlyRowSize` to `.window` and lays `swiftlyRowMenuHost()` over itself.

// MARK: - Measures

/// Every number of the settings window and its rows, before the app's own scale (`MacScale`).
public enum SwiftlyWindowMetric {
    private static func white(_ alpha: Double) -> ColorToken {
        ColorToken(light: SwiftlyTokens.Colors.baseWhite.light, dark: SwiftlyTokens.Colors.baseWhite.dark, alpha: alpha)
    }
    // The window.
    public static let size = CGSize(width: 860, height: 640)
    /// The least the window keeps free of the app's edge when the app's window is small.
    public static let margin: CGFloat = 24
    public static let radius: CGFloat = SwiftlyCorner.area
    public static let sidebar: CGFloat = 212
    public static let header: CGFloat = 56
    public static let ground = SwiftlyTokens.Colors.surfaceMark
    /// Laid over the ground under the areas.
    public static let sidebarLift = white(0.025)
    public static let scrim = ColorToken(light: SwiftlyTokens.Colors.baseBlack.light, dark: SwiftlyTokens.Colors.baseBlack.dark, alpha: 0.46)
    public static let enterScale: CGFloat = 0.975
    public static let title = TypeToken(size: 17, weight: .bold, tracking: -0.17, lineHeight: 22)
    public static let sidebarTitle = TypeToken(size: 15, weight: .bold, tracking: 0, lineHeight: 20)
    public static let headerLead: CGFloat = 24
    public static let headerTrail: CGFloat = 14
    public static let round: CGFloat = 30
    public static let roundGlyph: CGFloat = 15
    // An area in the sidebar.
    public static let areaHeight: CGFloat = 36
    public static let areaRadius: CGFloat = 10
    public static let areaGap: CGFloat = 2
    public static let areaIcon: CGFloat = 17
    public static let areaIconGap: CGFloat = 11
    public static let areaInset: CGFloat = 12
    public static let sidebarInset: CGFloat = 10
    // The page.
    public static let page: CGFloat = 24
    public static let pageTop: CGFloat = 6
    public static let pageBottom: CGFloat = 28
    // A group and its rows.
    public static let groupRadius: CGFloat = 14
    public static let groupTop: CGFloat = 22
    public static let groupTitle = TypeToken(size: 13, weight: .semibold, tracking: 0, lineHeight: 17)
    public static let groupTitleInset: CGFloat = 2
    public static let groupTitleGap: CGFloat = 8
    public static let group = white(0.045)
    public static let line = SwiftlyTokens.Colors.colorSeparator
    public static let row: CGFloat = 44
    public static let rowInset: CGFloat = 14
    public static let rowPadV: CGFloat = 8
    public static let rowTitle = TypeToken(size: 14, weight: .medium, tracking: 0, lineHeight: 18)
    public static let rowUnder = TypeToken(size: 12, weight: .regular, tracking: 0, lineHeight: 16)
    public static let rowValue = TypeToken(size: 13, weight: .regular, tracking: 0, lineHeight: 17)
    /// A person's row: picture, name, second line.
    public static let personRow: CGFloat = 54
    public static let personPicture: CGFloat = 32
    // The switch.
    public static let switchTrack = CGSize(width: 34, height: 20)
    public static let switchKnob: CGFloat = 16
    // The button in a row.
    public static let button: CGFloat = 28
    public static let buttonPad: CGFloat = 11
    public static let buttonRadius: CGFloat = 9
    public static let buttonGlyph: CGFloat = 13
    public static let buttonGap: CGFloat = 6
    public static let buttonText = TypeToken(size: 13, weight: .medium, tracking: 0, lineHeight: 17)
    public static let fill = white(0.10)
    public static let fillHover = white(0.16)
    public static let areaHover = white(0.05)
    // The slider.
    public static let slider: CGFloat = 190
    public static let sliderTrack: CGFloat = 4
    public static let sliderKnob: CGFloat = 16
    public static let sliderRest = white(0.16)
    public static let sliderValue: CGFloat = 46
    // The menu of a choice.
    public static let menuWidth: CGFloat = 196
    public static let menuWidest: CGFloat = 320
    public static let menuPad: CGFloat = 5
    public static let menuRadius: CGFloat = 14
    public static let menuRow: CGFloat = 34
    public static let menuGap: CGFloat = 8
    public static let menuMargin: CGFloat = 12
    public static let menuTallest: CGFloat = 384
}

extension EnvironmentValues {
    /// The size every row and group below draws in, whatever its call site asked for; `nil` leaves it to the call site.
    @Entry public var swiftlyRowSize: SwiftlyRowSize? = nil
}

// MARK: - What a row carries in the window

/// One entry of a choice.
public struct SwiftlyRowChoice: Identifiable {
    public let id: String
    public let text: String
    public let selected: Bool
    public let perform: () -> Void
    public init(id: String, text: String, selected: Bool, perform: @escaping () -> Void) {
        self.id = id
        self.text = text
        self.selected = selected
        self.perform = perform
    }
}

/// A number or a step. `label` words the value; `set` is called once, when the knob is let go.
public struct SwiftlyRowSteps {
    public let value: Double
    public let range: ClosedRange<Double>
    public let step: Double
    public let label: (Double) -> String
    public let set: (Double) -> Void
    public init(value: Double, in range: ClosedRange<Double>, step: Double = 1, label: @escaping (Double) -> String,
                set: @escaping (Double) -> Void) {
        self.value = value
        self.range = range
        self.step = step
        self.label = label
        self.set = set
    }

    /// The steps of a choice that is a number ("7 Tage", "14 Tage", …), in the order given.
    public init(_ choices: [SwiftlyRowChoice]) {
        self.init(value: Double(choices.firstIndex(where: \.selected) ?? 0), in: 0...Double(max(choices.count - 1, 1)),
                  label: { let i = Int($0); return choices.indices.contains(i) ? choices[i].text : "" },
                  set: { let i = Int($0); if choices.indices.contains(i) { choices[i].perform() } })
    }

    /// The step nearest to a place on the track (`share` 0…1).
    func snapped(_ share: Double) -> Double {
        let raw = range.lowerBound + min(max(share, 0), 1) * (range.upperBound - range.lowerBound)
        guard step > 0 else { return raw }
        return min(range.lowerBound + ((raw - range.lowerBound) / step).rounded() * step, range.upperBound)
    }
    func share(_ value: Double) -> Double {
        let length = range.upperBound - range.lowerBound
        return length > 0 ? min(max((value - range.lowerBound) / length, 0), 1) : 0
    }
    /// The words the value's place must hold, so the track never moves: all of a short scale, the ends of a long one.
    var widest: [String] {
        let count = step > 0 ? Int((range.upperBound - range.lowerBound) / step) : 0
        guard count <= 24 else { return [label(range.lowerBound), label(range.upperBound)] }
        return (0...max(count, 0)).map { label(range.lowerBound + Double($0) * step) }
    }
}

public enum SwiftlyRowControl {
    /// A button with the chosen entry; it opens the entries under it.
    case menu([SwiftlyRowChoice])
    case slider(SwiftlyRowSteps)
    /// A button with a verb that runs the row's action. `value`: what the row shows before it, when that differs from its value.
    case button(Text, value: Text? = nil)
}

// MARK: - The button

/// The small button of the settings window: in a row at its end, several beside each other (`SwiftlyRowButtons`), or alone.
public struct SwiftlyRowButton: View {
    private let title: Text
    private let icon: Image?
    private let end: Image?
    private let look: SwiftlyRowLook
    private let action: () -> Void

    public init(_ title: Text, icon: Image? = nil, end: Image? = nil, look: SwiftlyRowLook = .tokens, action: @escaping () -> Void) {
        self.title = title
        self.icon = icon
        self.end = end
        self.look = look
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            SwiftlyRowButtonLabel(title, icon: icon, end: end, look: look)
        }
        .buttonStyle(SwiftlyWindowButtonStyle())
    }
}

/// The words of such a button, for one that is not a plain `Button` (a link in a stack); it takes `SwiftlyWindowButtonStyle` itself.
public struct SwiftlyRowButtonLabel: View {
    private let title: Text
    private let icon: Image?
    private let end: Image?
    private let look: SwiftlyRowLook

    public init(_ title: Text, icon: Image? = nil, end: Image? = nil, look: SwiftlyRowLook = .tokens) {
        self.title = title
        self.icon = icon
        self.end = end
        self.look = look
    }

    public var body: some View {
        HStack(spacing: SwiftlyWindowMetric.buttonGap) {
            if let icon { glyph(icon) }
            title.partText(SwiftlyWindowMetric.buttonText).lineLimit(1)
            if let end { glyph(end) }
        }
        .foregroundStyle(look.title)
        .rowTypeface(look.typeface)
    }

    private func glyph(_ image: Image) -> some View {
        image.partFont(SwiftlyWindowMetric.buttonText).accessibilityHidden(true)
    }
}

/// Fill, hover and press of the window's small buttons.
public struct SwiftlyWindowButtonStyle: ButtonStyle {
    /// A disc of `SwiftlyWindowMetric.round` (close, back) instead of the button with words.
    private let round: Bool
    public init(round: Bool = false) { self.round = round }
    public func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration, round: round) }

    private struct Face: View {
        let configuration: ButtonStyleConfiguration
        let round: Bool
        @State private var hovering = false
        @Environment(\.isEnabled) private var enabled
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        private var shape: AnyShape {
            round ? AnyShape(Circle()) : AnyShape(RoundedRectangle(cornerRadius: SwiftlyWindowMetric.buttonRadius, style: .continuous))
        }
        var body: some View {
            configuration.label
                .padding(.horizontal, round ? 0 : SwiftlyWindowMetric.buttonPad)
                .frame(width: round ? SwiftlyWindowMetric.round : nil, height: round ? SwiftlyWindowMetric.round : SwiftlyWindowMetric.button)
                .background((hovering && enabled ? SwiftlyWindowMetric.fillHover : SwiftlyWindowMetric.fill).color, in: shape)
                .contentShape(shape)
                .opacity(enabled ? 1 : SwiftlyTokens.State.disabledOpacity)
                .pointerHover { hovering = $0 }
                .scaleEffect(configuration.isPressed && !reduceMotion ? 0.97 : 1)
                .animation(SwiftlyMotion.resolve(configuration.isPressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion),
                           value: configuration.isPressed)
        }
    }
}

/// A row of buttons in a group ("Konto hinzufügen", "Server hinzufügen"); they wrap where they do not fit beside each other.
public struct SwiftlyRowButtons<Content: View>: View {
    private let content: Content
    @Environment(\.swiftlyRowInGroup) private var inGroup
    public init(@ViewBuilder content: () -> Content) { self.content = content() }
    public var body: some View {
        SwiftlyFlowLayout { content }
            .padding(.horizontal, SwiftlyWindowMetric.rowInset)
            .padding(.vertical, SwiftlyWindowMetric.rowPadV)
            .frame(maxWidth: .infinity, minHeight: SwiftlyWindowMetric.row, alignment: .leading)
            .overlay(alignment: .top) { if inGroup { SwiftlyWindowLine() } }
    }
}

/// The hairline between two rows of the window: from the text to the group's edge.
struct SwiftlyWindowLine: View {
    var body: some View {
        Rectangle().fill(SwiftlyWindowMetric.line.color).frame(height: SwiftlyPartsTheme.rowHairline)
            .padding(.leading, SwiftlyWindowMetric.rowInset)
            .accessibilityHidden(true)
    }
}

// MARK: - A row's control

/// What stands at the end of a row in the window.
struct SwiftlyRowControlView: View {
    let control: SwiftlyRowControl
    let title: Text
    let value: Text?
    let look: SwiftlyRowLook
    let action: (() -> Void)?

    var body: some View {
        switch control {
        case .menu(let choices):
            SwiftlyRowMenuButton(title: title, value: choices.first(where: \.selected).map { Text(verbatim: $0.text) } ?? value ?? Text(verbatim: ""),
                                 choices: choices, look: look)
        case .slider(let steps):
            SwiftlyRowSlider(title: title, steps: steps, look: look)
        case .button(let verb, let own):
            if let shown = own ?? value {
                shown.partText(SwiftlyWindowMetric.rowValue).foregroundStyle(look.value).lineLimit(1).monospacedDigit()
            }
            // The button keeps its whole word; a long value gives way.
            SwiftlyRowButton(verb, look: look) { action?() }
                .layoutPriority(1)
                .disabled(action == nil)
                .accessibilityHint(title)
        }
    }
}

private struct SwiftlyRowMenuButton: View {
    /// Where the button stood last, in global coordinates. A class: a scroll moves it on every frame and must not draw the row again.
    private final class Place { var frame = CGRect.zero }
    let title: Text
    let value: Text
    let choices: [SwiftlyRowChoice]
    let look: SwiftlyRowLook
    @State private var place = Place()

    var body: some View {
        SwiftlyRowButton(value, end: look.glyph("chevron.up.chevron.down"), look: look) {
            SwiftlyRowMenu.shared.open(from: place.frame, choices: choices, look: look)
        }
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { place.frame = $0 }
        .accessibilityLabel(title)
        .accessibilityValue(value)
        .disabled(choices.isEmpty)
    }
}

struct SwiftlyRowSlider: View {
    let title: Text
    let steps: SwiftlyRowSteps
    let look: SwiftlyRowLook
    /// The value under the pointer; the setting follows when the knob is let go.
    @State private var held: Double?
    @Environment(\.isEnabled) private var enabled
    private var shown: Double { held ?? steps.value }

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            track
            ZStack(alignment: .trailing) {
                ForEach(Array(Set(steps.widest)), id: \.self) { Text(verbatim: $0).hidden() }
                Text(verbatim: steps.label(shown))
            }
            .partText(SwiftlyWindowMetric.rowValue)
            .monospacedDigit()
            .lineLimit(1)
            .foregroundStyle(look.value)
            .frame(minWidth: SwiftlyWindowMetric.sliderValue, alignment: .trailing)
        }
        .opacity(enabled ? 1 : SwiftlyTokens.State.disabledOpacity)
        #if !os(tvOS)
        .accessibilityRepresentation {
            Slider(value: Binding(get: { steps.value }, set: { steps.set($0) }), in: steps.range, step: max(steps.step, 0.0001)) { title }
                .accessibilityValue(Text(verbatim: steps.label(steps.value)))
        }
        #endif
    }

    private var track: some View {
        let knob = SwiftlyWindowMetric.sliderKnob
        let way = SwiftlyWindowMetric.slider - knob
        let x = CGFloat(steps.share(shown)) * way
        return ZStack(alignment: .leading) {
            Capsule().fill(SwiftlyWindowMetric.sliderRest.color).frame(height: SwiftlyWindowMetric.sliderTrack)
            Capsule().fill(look.accent).frame(width: x + knob / 2, height: SwiftlyWindowMetric.sliderTrack)
            Circle().fill(SwiftlyPartsTheme.knobFill).frame(width: knob, height: knob).offset(x: x)
        }
        .frame(width: SwiftlyWindowMetric.slider, height: SwiftlyWindowMetric.button)
        .contentShape(Rectangle())
        #if !os(tvOS)
        .gesture(DragGesture(minimumDistance: 0)
            .onChanged { held = steps.snapped(Double(($0.location.x - knob / 2) / way)) }
            .onEnded { end in
                let value = steps.snapped(Double((end.location.x - knob / 2) / way))
                if value != steps.value { steps.set(value) }
                held = nil
            })
        #endif
    }
}

// MARK: - The menu of a choice

/// The one menu the rows of a settings window share: which button opened it and what it offers.
@MainActor @Observable public final class SwiftlyRowMenu {
    public static let shared = SwiftlyRowMenu()
    public private(set) var isOpen = false
    /// The button that was pressed, in global coordinates.
    private(set) var anchor = CGRect.zero
    /// Stays while the menu closes.
    private(set) var choices: [SwiftlyRowChoice] = []
    private(set) var look = SwiftlyRowLook.tokens

    func open(from anchor: CGRect, choices: [SwiftlyRowChoice], look: SwiftlyRowLook) {
        self.anchor = anchor
        self.choices = choices
        self.look = look
        isOpen = true
    }
    public func close() { isOpen = false }
}

/// Where the menu stands: its right edge on the button's, under it, over it where there is no room below.
struct SwiftlyRowMenuPlace: Equatable {
    let frame: CGRect
    let above: Bool

    init(button: CGRect, rows: Int, width: CGFloat, room: CGSize) {
        let m = SwiftlyWindowMetric.self
        let tall = CGFloat(rows) * m.menuRow + 2 * m.menuPad
        let below = room.height - button.maxY - m.menuGap - m.menuMargin
        let over = button.minY - m.menuGap - m.menuMargin
        above = min(tall, m.menuTallest) > below && over > below
        let height = max(min(tall, m.menuTallest, above ? over : below), m.menuRow + 2 * m.menuPad)
        let left = max(min(button.maxX - width, room.width - m.menuMargin - width), m.menuMargin)
        frame = CGRect(x: left, y: above ? button.minY - m.menuGap - height : button.maxY + m.menuGap, width: width, height: height)
    }
    /// The menu grows out of the button's end.
    var origin: UnitPoint { UnitPoint(x: 1 - 24 / max(frame.width, 24), y: above ? 1 : 0) }
}

public extension View {
    /// Lays the choices' menu over this view. It must fill the app's window: a menu may reach over the settings window's edge.
    func swiftlyRowMenuHost() -> some View { overlay { SwiftlyRowMenuLayer() } }
}

private struct SwiftlyRowMenuLayer: View {
    @Environment(\.swiftlyGlobalScale) private var scale
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var shown = false
    @State private var width = SwiftlyWindowMetric.menuWidth
    @State private var hovered: String?
    private var menu: SwiftlyRowMenu { .shared }

    var body: some View {
        GeometryReader { geo in
            let origin = geo.frame(in: .global).origin
            let button = CGRect(x: (menu.anchor.minX - origin.x) / scale, y: (menu.anchor.minY - origin.y) / scale,
                                width: menu.anchor.width / scale, height: menu.anchor.height / scale)
            let place = SwiftlyRowMenuPlace(button: button, rows: menu.choices.count, width: width, room: geo.size)
            ZStack(alignment: .topLeading) {
                Color.clear.contentShape(Rectangle())
                    #if !os(tvOS)
                    .onTapGesture { menu.close() }
                    #endif
                    .accessibilityHidden(true)
                box(place)
                    .scaleEffect(shown || reduceMotion ? 1 : (SwiftlyTokens.Motion.menu.scale ?? 1), anchor: place.origin)
                    .swiftlyFade(shown)
                    .animation(shown ? SwiftlyMenuMotion.open : SwiftlyMenuMotion.close, value: shown)
                    .offset(x: place.frame.minX, y: place.frame.minY)
            }
            // A window that changes its size takes the button from under the menu.
            .onChange(of: geo.size) { menu.close() }
        }
        .allowsHitTesting(menu.isOpen)
        .accessibilityHidden(!menu.isOpen)
        .background { if menu.isOpen { Color.clear.swiftlyEscapeLayer(card: true) { menu.close() } } }
        .onChange(of: menu.isOpen) { _, now in
            if now { hovered = nil }
            shown = now
        }
        .onDisappear { menu.close() }
    }

    private func box(_ place: SwiftlyRowMenuPlace) -> some View {
        let m = SwiftlyWindowMetric.self
        return ScrollViewReader { list in
            ScrollView {
                VStack(spacing: 0) { ForEach(menu.choices) { row($0).id($0.id) } }
            }
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
            .onChange(of: menu.isOpen) { _, now in
                if now, let chosen = menu.choices.first(where: \.selected) { list.scrollTo(chosen.id, anchor: .center) }
            }
        }
        .padding(m.menuPad)
        .frame(width: place.frame.width, height: place.frame.height)
        .background {
            // As wide as its longest entry, within limits.
            VStack(spacing: 0) { ForEach(menu.choices) { row($0) } }
                .fixedSize()
                .hidden()
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: {
                    width = min(max($0 + 2 * m.menuPad, m.menuWidth), m.menuWidest)
                }
                .accessibilityHidden(true)
        }
        .swiftlyGlass(.menue, in: RoundedRectangle(cornerRadius: m.menuRadius, style: .continuous))
        .rowTypeface(menu.look.typeface)
        .accessibilityElement(children: .contain)
        .accessibilityAction(.escape) { menu.close() }
    }

    private func row(_ choice: SwiftlyRowChoice) -> some View {
        let m = SwiftlyWindowMetric.self
        return Button {
            menu.close()
            choice.perform()
        } label: {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Text(verbatim: choice.text).partText(m.buttonText).lineLimit(1).truncationMode(.tail)
                Spacer(minLength: 0)
                menu.look.glyph("checkmark").partFont(m.buttonText).opacity(choice.selected ? 1 : 0).accessibilityHidden(true)
            }
            .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
            .padding(.horizontal, m.buttonPad)
            .frame(height: m.menuRow)
            .background(m.fill.color.opacity(hovered == choice.id ? 1 : 0),
                        in: RoundedRectangle(cornerRadius: m.buttonRadius, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .pointerHover { inside in
            if inside { hovered = choice.id } else if hovered == choice.id { hovered = nil }
        }
        .accessibilityAddTraits(choice.selected ? .isSelected : [])
    }
}

// MARK: - The areas at the left

/// The left column of the settings window: its title and one row per area.
public struct SwiftlyWindowSidebar<Area: Hashable>: View {
    public struct Item {
        let id: Area
        let title: Text
        let glyph: Image
        public init(id: Area, title: Text, glyph: Image) {
            self.id = id
            self.title = title
            self.glyph = glyph
        }
    }
    private let title: Text
    private let items: [Item]
    private let selected: Area
    private let look: SwiftlyRowLook
    private let select: (Area) -> Void

    public init(title: Text, items: [Item], selected: Area, look: SwiftlyRowLook = .tokens, select: @escaping (Area) -> Void) {
        self.title = title
        self.items = items
        self.selected = selected
        self.look = look
        self.select = select
    }

    public var body: some View {
        let m = SwiftlyWindowMetric.self
        VStack(alignment: .leading, spacing: m.areaGap) {
            title.partText(m.sidebarTitle).foregroundStyle(look.title).lineLimit(1)
                .padding(.horizontal, m.areaInset)
                .frame(height: m.header)
                .accessibilityAddTraits(.isHeader)
            ForEach(items, id: \.id) { item in
                Button { select(item.id) } label: {
                    HStack(spacing: m.areaIconGap) {
                        item.glyph.partFont(m.rowTitle).foregroundStyle(item.id == selected ? look.accent : look.value)
                            .frame(width: m.areaIcon).accessibilityHidden(true)
                        item.title.partText(m.rowTitle).foregroundStyle(item.id == selected ? look.title : look.value).lineLimit(1)
                        Spacer(minLength: 0)
                    }
                }
                .buttonStyle(AreaStyle(selected: item.id == selected))
                .accessibilityAddTraits(item.id == selected ? .isSelected : [])
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, m.sidebarInset)
        .frame(width: m.sidebar)
        .background { m.sidebarLift.color }
        .rowTypeface(look.typeface)
    }

    private struct AreaStyle: ButtonStyle {
        let selected: Bool
        func makeBody(configuration: Configuration) -> some View { Face(configuration: configuration, selected: selected) }
        private struct Face: View {
            let configuration: ButtonStyleConfiguration
            let selected: Bool
            @State private var hovering = false
            var body: some View {
                let m = SwiftlyWindowMetric.self
                let shape = RoundedRectangle(cornerRadius: m.areaRadius, style: .continuous)
                configuration.label
                    .padding(.horizontal, m.areaInset)
                    .frame(height: m.areaHeight)
                    .background(selected || configuration.isPressed ? m.fill.color : hovering ? m.areaHover.color : .clear, in: shape)
                    .contentShape(shape)
                    .pointerHover { hovering = $0 }
            }
        }
    }
}
