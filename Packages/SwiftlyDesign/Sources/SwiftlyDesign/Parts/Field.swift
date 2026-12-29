import SwiftUI

/// Chrome shared by the input field and the search field: filled surface, token corner, focus line.
/// Height is a minimum so a larger system font grows the field instead of clipping its row.
struct SwiftlyFieldChrome: ViewModifier {
    let minHeight: CGFloat
    let focused: Bool
    let enabled: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyRowSize) private var placeSize

    /// The focus line shows only while focused and operable (a disabled field has no focus).
    static func focusOpacity(focused: Bool, enabled: Bool) -> Double { focused && enabled ? 1 : 0 }

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.field, style: .continuous)
        content
            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
            .frame(minHeight: minHeight)
            // The settings window's ground is as dark as a control: there the field takes the window's fill.
            .background(placeSize == .window ? SwiftlyWindowMetric.fill.color : SwiftlyTokens.Colors.surfaceControl.color, in: shape)
            .overlay {
                shape.strokeBorder(SwiftlyTokens.Colors.borderEdge.color, lineWidth: SwiftlyPartsTheme.fieldFocusLine)
                    .opacity(Self.focusOpacity(focused: focused, enabled: enabled))
                    .animation(SwiftlyMotion.resolve(SwiftlyMotion.toggle, reduceMotion: reduceMotion), value: focused)
                    .allowsHitTesting(false)
            }
    }
}

/// A small trailing icon button (eye, clear): the glyph stays small, the touch target reaches 44 pt, and the press
/// goes through the Reduce Motion fallback like the other parts.
public struct SwiftlyFieldIconStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    public init() {}
    static func scale(pressed: Bool) -> CGFloat { pressed ? SwiftlyTokens.State.pressedScale : 1 }
    public func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed
        configuration.label
            .frame(width: SwiftlyPartsTheme.minTarget, height: SwiftlyPartsTheme.minTarget)
            .contentShape(Rectangle())
            .scaleEffect(SwiftlyMotion.pressScale(Self.scale(pressed: pressed), pressed: pressed, reduceMotion: reduceMotion))
            .animation(SwiftlyMotion.resolve(pressed ? SwiftlyMotion.instant : SwiftlyMotion.press, reduceMotion: reduceMotion), value: pressed)
    }
}

/// How a field capitalises what is typed (iOS; other platforms ignore it).
public enum SwiftlyFieldCapitalization: Sendable, Equatable {
    case never, words, sentences
}

/// Input field: one line of text with an optional leading icon, and for secrets an eye that shows the text.
/// Model-free: the binding, an icon `Image`, the placeholder and the two eye labels go in; what the field is for
/// (`kind`, `address`) tells the keyboard and AutoFill; the submit action comes out.
public struct SwiftlyField: View {
    public enum Kind: Sendable { case plain, username, password }

    @Binding private var text: String
    private let icon: Image?
    private let placeholder: Text
    private let secret: Bool
    private let reveal: Bool
    private let eye: Image
    private let eyeOff: Image
    private let showLabel: Text
    private let hideLabel: Text
    private let kind: Kind
    private let address: Bool
    private let focusRequest: Int
    private let onSubmit: () -> Void
    private let externalFocus: Binding<Bool>?
    private let capitalization: SwiftlyFieldCapitalization
    private let submitLabel: SubmitLabel

    @State private var shows = false
    private enum Slot: Hashable { case hidden, shown }
    @FocusState private var focus: Slot?
    @Environment(\.isEnabled) private var operable

    public init(text: Binding<String>, icon: Image? = nil, placeholder: Text, secret: Bool = false, reveal: Bool = true,
                eye: Image = Image(systemName: "eye"), eyeOff: Image = Image(systemName: "eye.slash"),
                showLabel: Text = Text(verbatim: ""), hideLabel: Text = Text(verbatim: ""),
                kind: Kind = .plain, address: Bool = false, focusRequest: Int = 0, focused: Binding<Bool>? = nil,
                capitalization: SwiftlyFieldCapitalization = .never, submitLabel: SubmitLabel = .go,
                onSubmit: @escaping () -> Void = {}) {
        self.externalFocus = focused
        self.capitalization = capitalization
        self.submitLabel = submitLabel
        self._text = text
        self.focusRequest = focusRequest
        self.icon = icon
        self.placeholder = placeholder
        self.secret = secret
        self.reveal = reveal
        self.eye = eye
        self.eyeOff = eyeOff
        self.showLabel = showLabel
        self.hideLabel = hideLabel
        self.kind = kind
        self.address = address
        self.onSubmit = onSubmit
    }

    /// Whether the eye is on: only a secret field with text in it, and not for fields that opt out.
    static func showsEye(secret: Bool, reveal: Bool, hasText: Bool) -> Bool { secret && reveal && hasText }

    public var body: some View {
        HStack(spacing: SwiftlyPartsTheme.fieldIconGap) {
            if let icon {
                icon.partFont(SwiftlyTokens.TypeScale.labelField)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .frame(width: SwiftlyPartsTheme.fieldIconColumn)
                    .accessibilityHidden(true)
            }
            entry
            if Self.showsEye(secret: secret, reveal: reveal, hasText: !text.isEmpty) {
                Button(action: toggleShown) {
                    (shows ? eyeOff : eye)
                        .partFont(SwiftlyTokens.TypeScale.labelField)
                        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                }
                .buttonStyle(SwiftlyFieldIconStyle())
                .accessibilityLabel(shows ? hideLabel : showLabel)
                // The 44 pt target replaces the field's right inner padding, so the field does not grow.
                .padding(.trailing, -SwiftlyTokens.Spacing.lg)
            }
        }
        .modifier(SwiftlyFieldChrome(minHeight: SwiftlyTokens.Size.field, focused: focus != nil, enabled: operable))
        // The whole field takes the click, not only the text line inside it (a click on the
        // label or the line must focus it). Simultaneous, so the text field keeps its own taps (cursor, selection, the eye).
        .contentShape(Rectangle())
        .simultaneousGesture(TapGesture().onEnded {
            guard operable, focus == nil else { return }
            focus = shows || !secret ? .shown : .hidden
        })
        // The page asks for the cursor (an empty tap on the button): each new value moves it here.
        .onChange(of: focusRequest) { _, _ in focus = shows ? .shown : (secret ? .hidden : .shown) }
        // An optional outside focus binding: the field reports its focus and follows what the caller sets.
        .onChange(of: focus != nil) { _, now in
            if let externalFocus, externalFocus.wrappedValue != now { externalFocus.wrappedValue = now }
        }
        .onChange(of: externalFocus?.wrappedValue ?? false) { _, want in
            if want, focus == nil { focus = shows || !secret ? .shown : .hidden }
            if !want, focus != nil { focus = nil }
        }
    }

    #if os(iOS)
    static func autocapitalization(_ c: SwiftlyFieldCapitalization) -> TextInputAutocapitalization {
        switch c {
        case .never: .never
        case .words: .words
        case .sentences: .sentences
        }
    }
    #endif

    private var slot: Text { placeholder.foregroundColor(SwiftlyTokens.Colors.textTertiary.color) }

    /// Both fields of a secret input stay mounted for its whole life; the unwanted one is only transparent, out of
    /// reach and hidden from VoiceOver. Swapping one for the other would make iOS offer to save the password.
    @ViewBuilder private var entry: some View {
        Group {
            if secret {
                ZStack {
                    SecureField("", text: $text, prompt: slot)
                        .focused($focus, equals: .hidden)
                        .opacity(shows ? 0 : 1).allowsHitTesting(!shows).accessibilityHidden(shows)
                    TextField("", text: $text, prompt: slot)
                        .focused($focus, equals: .shown)
                        .opacity(shows ? 1 : 0).allowsHitTesting(shows).accessibilityHidden(!shows)
                }
            } else {
                TextField("", text: $text, prompt: slot).focused($focus, equals: .shown)
            }
        }
        .partText(SwiftlyTokens.TypeScale.labelField)
        .foregroundStyle(operable ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyTokens.Colors.textTertiary.color)
        .onSubmit(onSubmit)
        #if os(iOS)
        .textContentType(contentType)
        .textInputAutocapitalization(Self.autocapitalization(capitalization))
        .autocorrectionDisabled()
        .keyboardType(address ? .URL : .default)
        .submitLabel(submitLabel)
        #endif
    }

    private func toggleShown() {
        let typing = focus != nil
        shows.toggle()
        if typing { focus = shows ? .shown : .hidden }
    }

    #if os(iOS)
    private var contentType: UITextContentType? {
        switch kind {
        case .plain: nil
        case .username: .username
        case .password: .password
        }
    }
    #endif
}

/// Search field: a filled field with a magnifier and a clear button. The focus is the app's (a Cancel button next to
/// it can dismiss the keyboard), so it comes in as a binding.
public struct SwiftlySearchField: View {
    /// `filled`: the grey field of a header. `floating`: a glass capsule that floats over the page (the Search page's
    /// own field), its clear button a bare glyph with the wash press.
    public enum Mode: Sendable { case filled, floating }

    private let mode: Mode
    @Binding private var text: String
    private let placeholder: Text
    private let clearLabel: Text
    private let icon: Image
    private let clearIcon: Image
    private let focused: FocusState<Bool>.Binding
    private let onSubmit: () -> Void

    public init(_ mode: Mode = .filled, text: Binding<String>, placeholder: Text, clearLabel: Text, icon: Image, clearIcon: Image,
                focused: FocusState<Bool>.Binding, onSubmit: @escaping () -> Void = {}) {
        self.mode = mode
        self._text = text
        self.placeholder = placeholder
        self.clearLabel = clearLabel
        self.icon = icon
        self.clearIcon = clearIcon
        self.focused = focused
        self.onSubmit = onSubmit
    }

    public var body: some View {
        if mode == .floating { floating } else { filled }
    }

    private var floating: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            // On the glass pill: symbol and typed word pure white (`text.on-glass`), the prompt one step down (text.secondary).
            icon.partFont(SwiftlyTokens.TypeScale.labelField)
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .accessibilityHidden(true)
            TextField("", text: $text, prompt: placeholder.foregroundColor(SwiftlyTokens.Colors.textSecondary.color))
                .partText(SwiftlyTokens.TypeScale.labelField)
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused(focused)
                .onSubmit(onSubmit)
                #if os(macOS)
                // The Mac draws a bezel and a blue focus ring around a bare field; the pill is the field, as on iPad.
                .textFieldStyle(.plain)
                .focusEffectDisabled()
                .tint(SwiftlyTokens.Colors.accentSelection.color)
                #endif
            if !text.isEmpty {
                Button { text = "" } label: {
                    clearIcon.partFont(SwiftlyTokens.TypeScale.labelField)
                        .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                        .frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyTokens.Size.controlHeight)
                        .contentShape(Rectangle())
                }
                .buttonStyle(SwiftlyWashPressStyle())
                .accessibilityLabel(clearLabel)
            }
        }
        .padding(.leading, SwiftlyTokens.Spacing.lg)
        .padding(.trailing, text.isEmpty ? SwiftlyTokens.Spacing.lg : SwiftlyTokens.Spacing.xs)
        .frame(height: SwiftlyTokens.Size.searchField)
        .swiftlyGlass(.chip, in: Capsule())
        // The text field is only as tall as its line: a tap on the capsule above or below it, or on the symbol, was lost
        // (F-406). The clear button and the text field itself still get their own taps first.
        .contentShape(Capsule())
        .onTapGesture { focused.wrappedValue = true }
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isSearchField)
    }

    private var filled: some View {
        HStack(spacing: SwiftlyPartsTheme.fieldIconGap) {
            icon.partFont(SwiftlyTokens.TypeScale.labelField)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityHidden(true)
            TextField("", text: $text, prompt: placeholder.foregroundColor(SwiftlyTokens.Colors.textTertiary.color))
                .partText(SwiftlyTokens.TypeScale.labelField)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused(focused)
                .onSubmit(onSubmit)
            if !text.isEmpty {
                // A filled disc: in a field that holds text, a clear icon must read as a button, not as a character.
                Button { text = "" } label: {
                    clearIcon.partFont(SwiftlyTokens.TypeScale.labelField)
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(SwiftlyTokens.Colors.surfaceControl.color, SwiftlyTokens.Colors.textTertiary.color)
                }
                .buttonStyle(SwiftlyFieldIconStyle())
                .accessibilityLabel(clearLabel)
                .padding(.trailing, -SwiftlyTokens.Spacing.lg)
            }
        }
        // The search field has its own height token, 48; the focus line is the keyboard's job here, as before.
        .modifier(SwiftlyFieldChrome(minHeight: SwiftlyTokens.Size.searchField, focused: false, enabled: false))
    }
}
