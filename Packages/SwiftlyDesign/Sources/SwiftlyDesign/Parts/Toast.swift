import SwiftUI

// One toast family: a short message that goes away by itself. Touch floats a capsule above the bottom edge, the Mac a
// capsule with a hairline that the page places, the TV a warning card with its symbol. Showing, announcing to VoiceOver
// and leaving after a time that fits the text are written once. A page never draws a notice itself.

/// What follows the app: the typeface, the warning colour (it follows the user's look) and the symbol of a warning.
public struct SwiftlyToastLook: Sendable {
    public var typeface: SwiftlyTypeface?
    public var warning: @MainActor @Sendable () -> Color
    public var icon: @MainActor @Sendable (String, CGFloat?) -> Image

    public init(typeface: SwiftlyTypeface? = nil,
                warning: @escaping @MainActor @Sendable () -> Color = { SwiftlyTokens.Colors.stateWarning.color },
                icon: @escaping @MainActor @Sendable (String, CGFloat?) -> Image = { name, _ in Image(systemName: name) }) {
        self.typeface = typeface
        self.warning = warning
        self.icon = icon
    }
}

extension EnvironmentValues {
    @Entry public var swiftlyToastLook: SwiftlyToastLook = SwiftlyToastLook()
}

/// Pure rules, apart from the view so a test can read them.
enum SwiftlyToastRules {
    /// Seconds a text stays: three, longer texts a second per 18 characters, at most six; on the TV always six (nobody taps
    /// a message away with a remote, and it must not stay).
    static func seconds(for text: String, device: SwiftlyDevice) -> Double {
        if device == .tv { return SwiftlyPartsTheme.toastMax }
        return min(SwiftlyPartsTheme.toastMax, max(SwiftlyPartsTheme.toastMin, Double(text.count) / SwiftlyPartsTheme.toastCharsPerSecond))
    }

    /// With a button ("Undo") at least five seconds: it has to be read, decided and reached.
    /// - Parameter spoken: VoiceOver is on, and the button has to be found by ear.
    static func seconds(for text: String, device: SwiftlyDevice, hasAction: Bool, spoken: Bool = false) -> Double {
        let time = seconds(for: text, device: device)
        return hasAction ? max(time, spoken ? SwiftlyPartsTheme.toastMinActionSpoken : SwiftlyPartsTheme.toastMinAction) : time
    }

    /// Closes after `time`, again and again until the toast is gone (its task ends then). Once was not enough: the same text
    /// set anew in the moment of closing keeps the toast on screen, no new time began, and it stood for good (F-367).
    @MainActor static func close(every time: Duration, _ close: () -> Void) async {
        while true {
            try? await Task.sleep(for: time)
            guard !Task.isCancelled else { return }
            close()
        }
    }
}

/// Where a touch toast floats.
public enum SwiftlyToastPlacement: Sendable, Equatable {
    case bottom, top
}

/// The TV's toast: a warning card with its symbol, or a calm capsule with the words alone.
public enum SwiftlyToastTone: Sendable, Equatable {
    case warning, calm
}

/// A button at the end of a toast ("Undo"). The label is the caller's own string.
public struct SwiftlyToastAction {
    public var label: Text
    public var run: () -> Void
    public init(label: Text, run: @escaping () -> Void) {
        self.label = label
        self.run = run
    }
}

/// A toast. Model-free: the text in, a `close` that clears whatever holds the message out.
public struct SwiftlyToast: View {
    @Environment(\.swiftlyToastLook) private var look
    private let text: String
    private let device: SwiftlyDevice
    private let close: (() -> Void)?
    private let placement: SwiftlyToastPlacement
    private let action: SwiftlyToastAction?
    private let tone: SwiftlyToastTone

    /// - Parameters:
    ///   - close: called when the time is up; `nil` keeps the toast until its holder removes it (the Mac's, tap to clear).
    ///   - placement: where the touch toast floats; the Mac's and the TV's are placed by the page.
    ///   - action: an optional button after the text (touch and Mac); a tap runs it and then closes the toast.
    ///   - tone: how the TV draws it; the other devices are always calm.
    public init(text: String, device: SwiftlyDevice = .current, placement: SwiftlyToastPlacement = .top,
                action: SwiftlyToastAction? = nil, tone: SwiftlyToastTone = .warning, close: (() -> Void)? = nil) {
        self.placement = placement
        self.tone = tone
        self.action = action
        self.text = text
        self.device = device
        self.close = close
    }

    public var body: some View {
        Group {
            switch device {
            case .phone, .pad: floating
            case .mac: capsuleWithEdge
            case .tv: if tone == .calm { capsule } else { card }
            }
        }
        .rowTypeface(look.typeface)
        // Bound to the text: a second message that arrives while the first shows gets its own time.
        .id(text)
        .task(id: text) {
            // The toast appears without focus, so VoiceOver is told.
            #if os(iOS)
            AccessibilityNotification.Announcement(text).post()
            #endif
            guard let close else { return }
            #if canImport(UIKit)
            let spoken = UIAccessibility.isVoiceOverRunning
            #elseif canImport(AppKit)
            let spoken = NSWorkspace.shared.isVoiceOverEnabled
            #else
            let spoken = false
            #endif
            await SwiftlyToastRules.close(every: .seconds(SwiftlyToastRules.seconds(for: text, device: device, hasAction: action != nil, spoken: spoken)), close)
        }
    }

    /// Touch: a capsule above the bottom edge that lets every touch through.
    private var floating: some View {
        VStack {
            if placement == .bottom { Spacer(minLength: 0) }
            HStack(spacing: SwiftlyPartsTheme.toastGapTV / 2) {
                Text(verbatim: text)
                    .partText(SwiftlyPartsTheme.toastText)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
                    // What can be undone stands at the end ("… entfernt"): the title gives way, not the word.
                    .truncationMode(action == nil ? .tail : .middle)
                actionButton
            }
            .padding(.horizontal, SwiftlyPartsTheme.toastPadH)
            // The button brings its own height (a finger's 44 pt), so the capsule does not grow by its padding too.
            .padding(.vertical, action == nil ? SwiftlyPartsTheme.toastPadV : 0)
            .background(SwiftlyTokens.Colors.surfaceControl.color, in: Capsule())
            .padding(placement == .bottom ? .bottom : .top,
                     placement == .bottom ? SwiftlyPartsTheme.toastBottom : SwiftlyTokens.Size.toastEdgeTop)
            .padding(.horizontal, SwiftlyPartsTheme.toastSide)
            if placement == .top { Spacer(minLength: 0) }
        }
        // Without a button every touch goes through; with one only the capsule takes touches (empty stack space is open).
        .allowsHitTesting(action != nil)
        .transition(.opacity)
    }

    @ViewBuilder private var actionButton: some View {
        if let action {
            Button {
                action.run()
                close?()
            } label: {
                action.label.partText(SwiftlyPartsTheme.toastText)
                    .foregroundStyle(SwiftlyTokens.Colors.accentSelection.color)
                    .frame(minWidth: device == .mac ? nil : SwiftlyTokens.Size.controlHeight,
                           minHeight: device == .mac ? nil : SwiftlyTokens.Size.controlHeight)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.swiftlyPress)
        }
    }

    /// Mac: a capsule that floats above the page; the hairline is one of the few edges the design allows.
    private var capsuleWithEdge: some View {
        HStack(spacing: SwiftlyPartsTheme.toastGapTV / 2) {
            Text(verbatim: text)
                .partText(SwiftlyTokens.TypeScale.bodyDefault)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .lineLimit(2)
            actionButton
        }
            .padding(.horizontal, SwiftlyPartsTheme.toastMacPadH)
            .frame(height: SwiftlyPartsTheme.toastMacHeight)
            .background(SwiftlyTokens.Colors.surfaceRaised.color, in: Capsule())
            .overlay(Capsule().strokeBorder(SwiftlyTokens.Colors.borderEdge.color, lineWidth: SwiftlyPartsTheme.rowHairline))
    }

    /// TV, calm: a flat capsule with the words.
    private var capsule: some View {
        Text(verbatim: text)
            .partText(SwiftlyPartsTheme.toastTextTV)
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .lineLimit(1)
            .padding(.horizontal, SwiftlyPartsTheme.toastPadHTV)
            .frame(height: SwiftlyPartsTheme.toastHeightTV)
            .background(SwiftlyTokens.Colors.surfaceRaised.color, in: Capsule())
            .frame(maxWidth: SwiftlyPartsTheme.toastWidthTV)
    }

    /// TV: a warning card with its symbol and a thin edge in the warning colour.
    private var card: some View {
        let warning = look.warning()
        let shape = RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous)
        return HStack(spacing: SwiftlyPartsTheme.toastGapTV) {
            look.icon("exclamationmark.triangle.fill", SwiftlyPartsTheme.toastGlyphTV)
                .partFont(SwiftlyPartsTheme.toastTextTV)
                .accessibilityHidden(true)
            Text(verbatim: text)
                .partText(SwiftlyPartsTheme.toastTextTV)
                .lineLimit(2)
                .multilineTextAlignment(.leading)
        }
        .foregroundStyle(warning)
        .padding(.horizontal, SwiftlyPartsTheme.toastPadHTV)
        .padding(.vertical, SwiftlyPartsTheme.toastPadVTV)
        .background(SwiftlyTokens.Colors.surfaceRaised.color, in: shape)
        .overlay { shape.strokeBorder(warning.opacity(SwiftlyPartsTheme.toastLineTVOpacity), lineWidth: SwiftlyPartsTheme.toastLineTV) }
        .frame(maxWidth: SwiftlyPartsTheme.toastWidthTV)
    }
}
