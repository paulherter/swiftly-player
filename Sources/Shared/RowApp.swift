import SwiftUI
import SwiftlyDesign

/// What the app adds to the package's one row family (`SwiftlyRow`, `SwiftlySettingGroup`, `SwiftlySwitch`): the
/// user's colours and typeface, the app's icons, the size class of this build. No view of its own: every row on every
/// platform is a `SwiftlyRow`, picked by mode.
enum AppRow {
    /// The size class of this build. iPad passes `.pad` itself (it knows its width class).
    static var size: SwiftlyRowSize { .platform }

    /// The user's look (accent and text tones follow the chosen look) in the app's typeface and icons.
    static var look: SwiftlyRowLook {
        SwiftlyRowLook(title: Theme.font, value: Theme.fontQuiet, under: Theme.fontVeryQuiet, accent: Theme.accent,
                       group: Theme.groupsArea, onFocus: Theme.reason, line: Theme.line, warning: Theme.warning,
                       typeface: SwiftlyTypeface(font: { Font.app(size: $0.size, weight: $0.weight.fontWeight) },
                                                 tracking: { AppFont.onest ? $0.tracking : 0 }),
                       glyph: { Image(icon: $0, size: $0.hasPrefix("chevron") ? 13 : nil) })
    }

    /// The glyph of the icon column in the size of this build.
    static func icon(_ symbol: String?) -> Image? {
        symbol.map { Image(icon: $0, size: size.iconSize) }
    }

    /// The haptic of a switch (touch only).
    static var tick: (() -> Void)? {
        #if os(iOS)
        { MainActor.assumeIsolated { Theme.jerk(.lightweight) } }
        #else
        nil
        #endif
    }
}

extension SwiftlyRow where Custom == EmptyView {
    /// The app's row: icon by name, texts as `Text` (a fixed label translated, a server value verbatim).
    init(_ mode: SwiftlyRowMode, symbol: String? = nil, title: Text, under: Text? = nil, value: String? = nil,
         isOn: Binding<Bool>? = nil, selected: Bool = false, expanded: Bool = false, external: Bool = false,
         trailingSymbol: String? = nil, dimmed: Bool = false, hovers: Bool? = nil, action: (() -> Void)? = nil) {
        self.init(mode, icon: AppRow.icon(symbol), title: title, under: under,
                  value: value.flatMap { $0.isEmpty ? nil : Text(verbatim: $0) }, isOn: isOn, selected: selected,
                  expanded: expanded, external: external,
                  trailingIcon: trailingSymbol.map { Image(icon: $0, size: AppRow.size == .tv ? 24 : 16) },
                  dimmed: dimmed, hovers: hovers, size: AppRow.size, look: AppRow.look, tick: AppRow.tick, action: action)
    }

    /// A fixed label of the catalogue.
    init(_ mode: SwiftlyRowMode, symbol: String? = nil, title: LocalizedStringKey, under: LocalizedStringKey? = nil,
         value: String? = nil, isOn: Binding<Bool>? = nil, selected: Bool = false, expanded: Bool = false,
         external: Bool = false, trailingSymbol: String? = nil, dimmed: Bool = false, hovers: Bool? = nil,
         action: (() -> Void)? = nil) {
        self.init(mode, symbol: symbol, title: Text(title), under: under.map { Text($0) }, value: value, isOn: isOn,
                  selected: selected, expanded: expanded, external: external, trailingSymbol: trailingSymbol,
                  dimmed: dimmed, hovers: hovers, action: action)
    }

    /// A name the server or the core gave: it stays as it is, no translation table.
    init(_ mode: SwiftlyRowMode, symbol: String? = nil, name: String, under: Text? = nil, value: String? = nil,
         isOn: Binding<Bool>? = nil, selected: Bool = false, expanded: Bool = false, external: Bool = false,
         trailingSymbol: String? = nil, dimmed: Bool = false, hovers: Bool? = nil, action: (() -> Void)? = nil) {
        self.init(mode, symbol: symbol, title: Text(verbatim: name), under: under, value: value, isOn: isOn,
                  selected: selected, expanded: expanded, external: external, trailingSymbol: trailingSymbol,
                  dimmed: dimmed, hovers: hovers, action: action)
    }
}

extension SwiftlyRow where Custom == EmptyView {
    /// The app's row that starts with a brand's logo file.
    init<Mark: View>(_ mode: SwiftlyRowMode, mark: Mark, title: Text, under: Text? = nil, value: String? = nil, action: (() -> Void)? = nil) {
        self.init(mode, mark: mark, title: title, under: under, value: value.flatMap { $0.isEmpty ? nil : Text(verbatim: $0) }, size: AppRow.size, look: AppRow.look, action: action)
    }
}

extension SwiftlyRow {
    /// The app's row with something of its own at the end (a handle, a button).
    init(_ mode: SwiftlyRowMode, symbol: String? = nil, title: Text, under: Text? = nil, value: String? = nil,
         isOn: Binding<Bool>? = nil, selected: Bool = false, expanded: Bool = false, trailingSymbol: String? = nil,
         dimmed: Bool = false, hovers: Bool? = nil, action: (() -> Void)? = nil, @ViewBuilder custom: () -> Custom) {
        self.init(mode, icon: AppRow.icon(symbol), title: title, under: under,
                  value: value.flatMap { $0.isEmpty ? nil : Text(verbatim: $0) }, isOn: isOn, selected: selected,
                  expanded: expanded, trailingIcon: trailingSymbol.map { Image(icon: $0, size: AppRow.size == .tv ? 24 : 16) },
                  dimmed: dimmed, hovers: hovers, size: AppRow.size, look: AppRow.look, tick: AppRow.tick, action: action,
                  custom: custom)
    }
}

extension SwiftlySwitch {
    /// A switch on its own (a sheet's option) in the user's accent.
    init(_ isOn: Binding<Bool>, label: Text = Text("Ein")) {
        self.init(isOn: isOn, onFill: Theme.accent, label: label, size: AppRow.size, tick: AppRow.tick)
    }
}

/// The settings group of the app: heading (or none), the rows in one card with a hairline between them, an optional
/// line under it. The adapter only reads what a package view cannot (the iPad's width class) and hands it down.
struct SettingGroup<Content: View>: View {
    private let title: Text?
    private let footer: Text?
    private let top: CGFloat?
    private let content: Content
    #if os(iOS)
    @Environment(\.wide) private var wide
    @Environment(\.settingsWindow) private var settingsWindow
    #endif
    /// The heading is an empty string: it only keeps its room, which the Mac's settings window does not.
    private let blank: Bool

    init(title: LocalizedStringKey, footer: String? = nil, topGap: CGFloat? = nil, @ViewBuilder content: () -> Content) {
        self.title = Text(title)
        self.blank = title == ""
        self.footer = footer.map { Text(verbatim: $0) }
        self.top = topGap
        self.content = content()
    }

    /// A heading as a plain string that is still a catalogue key.
    init(title: String, footer: String? = nil, topGap: CGFloat? = nil, @ViewBuilder content: () -> Content) {
        self.init(title: LocalizedStringKey(title), footer: footer, topGap: topGap, content: content)
    }

    /// A heading the core worded (already translated).
    init(verbatim title: String, footer: String? = nil, topGap: CGFloat? = nil, @ViewBuilder content: () -> Content) {
        self.title = Text(verbatim: title)
        self.blank = title.isEmpty
        self.footer = footer.map { Text(verbatim: $0) }
        self.top = topGap
        self.content = content()
    }

    /// A group without a heading.
    init(@ViewBuilder content: () -> Content) {
        self.title = nil
        self.blank = false
        self.footer = nil
        self.top = nil
        self.content = content()
    }

    var body: some View {
        #if os(iOS)
        SwiftlySettingGroup(title: settingsWindow && blank ? nil : title, footer: footer, size: wide ? .pad : .phone, margin: wide ? Theme.margin(wide: true) : nil, top: top, look: AppRow.look) { content }
        #elseif os(tvOS)
        // The rows stand 10 in from the box on every side, so their round focus surface follows the box's corner. The first
        // row's hairline is pushed out and clipped here, as the group does it at its own edge.
        SwiftlySettingGroup(title: title, footer: footer, size: AppRow.size, top: top, look: AppRow.look) {
            VStack(spacing: 0) { content }
                .padding(.top, -SwiftlyPartsTheme.rowHairline)
                .clipShape(RoundedRectangle(cornerRadius: SwiftlyTVLook.row, style: .continuous))
                .padding(SettingsLook.groupEdge)
        }
        #else
        SwiftlySettingGroup(title: title, footer: footer, size: AppRow.size, top: top, look: AppRow.look) { content }
        #endif
    }
}

#if os(iOS)
/// The small button with a plus of the Mac's settings window.
struct AddButton: View {
    let title: LocalizedStringKey
    let action: () -> Void
    var body: some View {
        SwiftlyRowButton(Text(title), icon: Image(icon: "plus", size: SwiftlyWindowMetric.buttonGlyph), look: AppRow.look, action: action)
    }
}
#endif
