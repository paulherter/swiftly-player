import SwiftUI
#if os(iOS)
import UIKit

// The package's own drawing of the three native menu modes on iPhone and iPad (design: `menu()` and `tileMenu()`).
// A page still calls `swiftlyContextMenu`, `SwiftlyPopupMenu` and `swiftlyActionList` with plain `Button`s; this file
// shows those entries in the family's box instead of the system's menu. The host is a transparent full-screen cover,
// so the app's environment reaches the entries. tvOS and macOS stay on the system path (see `Menu.swift`).

// MARK: - Close and rows

extension EnvironmentValues {
    /// Closes the open menu; a row calls it after its action ran.
    @Entry var swiftlyMenuHostClose: () -> Void = {}
    /// A pick list grows out of its button as a box (the big player). Everywhere else it rises from below as the
    /// family's sheet ("überall sonst im System sollten die Sachen einfach von unten kommen").
    @Entry public var swiftlyMenuFloats: Bool = false
}

/// A row of the hosted menu: the icon (if any) in front of the title, the family's row height and press colour.
private struct HostLabelStyle: LabelStyle {
    let destructive: Bool
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            configuration.icon
                .frame(width: SwiftlyTokens.Size.menuIconWidth)
                .foregroundStyle((destructive ? SwiftlyTokens.Colors.stateError : SwiftlyTokens.Colors.textSecondary).color)
            configuration.title
        }
    }
}

/// The row is a button of its own that runs the entry's action and then closes, so it closes only after a real tap: a press that
/// was cancelled (finger dragged off, scroll took over) runs neither. A tap gesture inside the label did that before; on
/// the card from below, which has its own drag, it took the tap from the button, and the row did nothing.
private struct HostRowStyle: PrimitiveButtonStyle {
    /// The side margin of the host: a menu's box is narrow, a sheet's rows stand under its title.
    var inset: CGFloat = SwiftlyTokens.Spacing.md
    func makeBody(configuration: Configuration) -> some View { HostRowButton(configuration: configuration, inset: inset) }
}

private struct HostRowButton: View {
    @Environment(\.swiftlyMenuHostClose) private var close
    let configuration: PrimitiveButtonStyleConfiguration
    let inset: CGFloat

    var body: some View {
        Button(role: configuration.role) {
            configuration.trigger()
            DispatchQueue.main.async { close() }
        } label: {
            configuration.label
        }
        .buttonStyle(HostRowLook(inset: inset))
    }
}

private struct HostRowLook: ButtonStyle {
    let inset: CGFloat
    func makeBody(configuration: Configuration) -> some View { HostRow(configuration: configuration, inset: inset) }
}

private struct HostRow: View {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let configuration: ButtonStyleConfiguration
    let inset: CGFloat

    var body: some View {
        let destructive = configuration.role == .destructive
        let ink = destructive ? SwiftlyTokens.Colors.stateError : SwiftlyTokens.Colors.textOnGlass
        configuration.label
            .labelStyle(HostLabelStyle(destructive: destructive))
            .partText(SwiftlyTokens.TypeScale.labelButton)
            .foregroundStyle(ink.color)
            .lineLimit(2)
            .frame(maxWidth: .infinity, minHeight: SwiftlyMenuMetric.row, alignment: .leading)
            .padding(.horizontal, inset)
            .background(SwiftlyTokens.Colors.surfacePressed.color.opacity(configuration.isPressed ? 1 : 0),
                        in: RoundedRectangle(cornerRadius: SwiftlyMenuMetric.rowRadius, style: .continuous))
            .animation(configuration.isPressed ? nil : SwiftlyMotion.resolve(SwiftlyMotion.press, reduceMotion: reduceMotion),
                       value: configuration.isPressed)
            .opacity(enabled ? 1 : SwiftlyTokens.State.disabledOpacity)
            .contentShape(Rectangle())
            .onChange(of: configuration.isPressed) { _, pressed in if pressed { SwiftlyHaptics.select() } }
    }
}

// MARK: - The box

/// The entries in the family's box: a solid surface, hairline edge, the menu radius and shadow.
private struct HostBox<Entries: View>: View {
    let width: CGFloat
    let maxHeight: CGFloat
    /// How many entries the box holds: the first frame already has its height (rows × `SwiftlyMenuMetric.row`), so
    /// nothing waits for a measure pass; the measured height takes over when it differs.
    let rows: Int
    let entries: Entries
    @Environment(\.swiftlyMenuLook) private var look
    @State private var contentHeight: CGFloat = 0

    var body: some View {
        let pad = SwiftlyMenuMetric.boxPad
        let shape = RoundedRectangle(cornerRadius: SwiftlyMenuMetric.radius, style: .continuous)
        ScrollView {
            VStack(spacing: 0) { entries }
                .buttonStyle(HostRowStyle())
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .environment(\.swiftlyTypeface, look.typeface ?? .onest)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicators(.hidden)
        .frame(width: width - 2 * pad, height: height(pad: pad))
        .padding(pad)
        .swiftlyGlass(.menue, in: shape)
        .accessibilityElement(children: .contain)
    }

    private func height(pad: CGFloat) -> CGFloat? {
        let content = contentHeight > 0 ? contentHeight : CGFloat(rows) * SwiftlyMenuMetric.row
        return content > 0 ? min(content, maxHeight - 2 * pad) : nil
    }

    /// The box's size before it is measured, from its entry count.
    static func estimate(width: CGFloat, maxHeight: CGFloat, rows: Int) -> CGSize {
        let pad = SwiftlyMenuMetric.boxPad
        return CGSize(width: width, height: min(CGFloat(rows) * SwiftlyMenuMetric.row, maxHeight - 2 * pad) + 2 * pad)
    }
}

/// Appear from the trigger: the token's start scale and opacity around `anchor`; Reduce Motion only fades.
private struct HostAppear: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let shown: Bool
    let anchor: UnitPoint
    func body(content: Content) -> some View {
        if reduceMotion {
            content.swiftlyFade(shown)
        } else {
            content
                .scaleEffect(shown ? 1 : (SwiftlyTokens.Motion.menu.scale ?? 1), anchor: anchor)
                .swiftlyFade(shown)
        }
    }
}

// MARK: - The trigger

/// Reads where the trigger sits at the moment the menu opens (no per-scroll-frame work) and takes its picture.
@MainActor final class SwiftlyMenuProbeBox {
    weak var view: UIView?
    /// The picture is a snapshot of **only the tile's rect** (the render server copies that region; drawing the whole
    /// window into an image at the press cost a frame).
    func capture(picture: Bool) -> (frame: CGRect, image: UIView?)? {
        guard let view, let window = view.window else { return nil }
        let rect = view.convert(view.bounds, to: nil)
        guard rect.width > 1, rect.height > 1 else { return nil }
        let image = picture
            ? window.resizableSnapshotView(from: rect, afterScreenUpdates: false, withCapInsets: .zero)
            : nil
        return (rect, image)
    }
}

/// The tile's snapshot view, sized by SwiftUI.
private struct SnapshotPicture: UIViewRepresentable {
    let snapshot: UIView
    func makeUIView(context: Context) -> UIView {
        let v = UIView()
        v.isUserInteractionEnabled = false
        v.backgroundColor = .clear
        snapshot.frame = v.bounds
        snapshot.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        v.addSubview(snapshot)
        return v
    }
    func updateUIView(_ uiView: UIView, context: Context) {}
}

struct MenuProbe: UIViewRepresentable {
    let box: SwiftlyMenuProbeBox
    func makeUIView(context: Context) -> UIView {
        let v = UIView()
        v.isUserInteractionEnabled = false
        v.backgroundColor = .clear
        box.view = v
        return v
    }
    func updateUIView(_ uiView: UIView, context: Context) { box.view = uiView }
}

// MARK: - The host

enum SwiftlyMenuHostKind {
    /// Long press on a tile: the tile's picture or the caller's preview, the box beside or under it, over a dimmed blur.
    case context(preview: AnyView?, picture: UIView?, shape: SwiftlyPressMenuShape)
    /// A pick list that grows out of its label, no dimming.
    case popup
}

private struct MenuHost<Entries: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    let kind: SwiftlyMenuHostKind
    let trigger: CGRect
    let entries: Entries
    let dismiss: () -> Void

    @State private var shown = false
    @State private var stackSize: CGSize = .zero
    @State private var previewSize: CGSize = .zero
    @State private var boxSize: CGSize = .zero

    /// The close has begun: the cover is still on screen for its animation but must not take a touch any more.
    @State private var closing = false

    private func close() {
        guard shown else { return }
        closing = true
        withAnimation(SwiftlyMenuMotion.close) { shown = false } completion: { dismiss() }
    }

    var body: some View {
        GeometryReader { proxy in
            let origin = proxy.frame(in: .global).origin
            let safe = proxy.safeAreaInsets
            let size = proxy.size
            let local = trigger.offsetBy(dx: -origin.x, dy: -origin.y)
            ZStack(alignment: .topLeading) {
                scrim
                    .contentShape(Rectangle())
                    .onTapGesture { close() }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityLabel(Text("Schließen"))
                    .accessibilityAction { close() }
                switch kind {
                case .popup: popup(local: local, size: size, safe: safe)
                case .context(let preview, let picture, let shape):
                    Group(subviews: entries) { rows in
                        context(preview: preview, picture: picture, shape: shape, local: local, size: size, safe: safe,
                                rows: rows.count)
                    }
                }
            }
            .frame(width: size.width, height: size.height, alignment: .topLeading)
        }
        // The layer takes no touch from the moment the close begins, not when its animation ends.
        .background(SwiftlyCoverTouchGate(deaf: closing))
        .environment(\.swiftlyMenuHostClose) { close() }
        .accessibilityAddTraits(.isModal)
        .presentationBackground(.clear)
        .onAppear {
            withAnimation(SwiftlyMenuMotion.open) { shown = true }
        }
    }

    @ViewBuilder private var scrim: some View {
        switch kind {
        case .popup:
            Color.clear
        case .context:
            ZStack {
                // Reduce Transparency: no blur, the scrim's own dim alone.
                // glass-check: allow the veil behind a hold menu, not a glass surface.
                if !reduceTransparency { Rectangle().fill(.ultraThinMaterial) }
                SwiftlyTokens.Colors.scrimMenu.color
            }
            .opacity(shown ? 1 : 0)
            .ignoresSafeArea()
        }
    }

    // A pick list under (or over) its label, edge flush with the label's nearer side.
    @ViewBuilder private func popup(local: CGRect, size: CGSize, safe: EdgeInsets) -> some View {
        let width = min(SwiftlyMenuMetric.width, size.width - safe.leading - safe.trailing - 2 * SwiftlyMenuMetric.margin)
        let below = size.height - safe.bottom - local.maxY
        let above = local.minY - safe.top
        let goesBelow = below >= min(above, 260) || below >= above
        let room = max(120, (goesBelow ? below : above) - SwiftlyMenuMetric.margin - SwiftlyMenuMetric.gap)
        let right = local.midX > size.width / 2
        let left = min(max(right ? local.maxX - width : local.minX, safe.leading + SwiftlyMenuMetric.margin),
                       size.width - safe.trailing - SwiftlyMenuMetric.margin - width)
        let unit = UnitPoint(x: min(max((local.midX - left) / width, 0), 1), y: goesBelow ? 0 : 1)
        Group(subviews: entries) { rows in
            // Before the first measure the stack's height comes from the entry count, so a box above its label stands at
            // its place from the first frame.
            let stack = stackSize != .zero ? stackSize : HostBox<Entries>.estimate(width: width, maxHeight: room, rows: rows.count)
            let top = goesBelow ? local.maxY + SwiftlyMenuMetric.gap
                : max(safe.top + SwiftlyMenuMetric.margin, local.minY - SwiftlyMenuMetric.gap - stack.height)
            HostBox(width: width, maxHeight: room, rows: rows.count, entries: entries)
                .fixedSize()
                .onGeometryChange(for: CGSize.self) { $0.size } action: { stackSize = $0 }
                .modifier(HostAppear(shown: shown, anchor: unit))
                .offset(x: left, y: top)
                .allowsHitTesting(shown)
        }
    }

    /// The pair's corners: the preview where the tile was (kept on screen), the box on the side with room.
    private static func place(preview: CGSize, box: CGSize, local: CGRect, wide: Bool, gap: CGFloat,
                              bounds: CGRect) -> (preview: CGPoint, box: CGPoint) {
        let left = bounds.minX, right = bounds.maxX, top = bounds.minY, bottom = bounds.maxY
        let px = min(max(local.minX, left), max(left, right - preview.width))
        var py = min(max(local.minY, top), max(top, bottom - preview.height))
        if wide {
            let beside = px + preview.width + gap
            let bx = beside + box.width <= right ? beside : max(left, px - gap - box.width)
            return (CGPoint(x: px, y: py), CGPoint(x: bx, y: min(max(py, top), max(top, bottom - box.height))))
        }
        let bx = min(max(px, left), max(left, right - box.width))
        let under = py + preview.height + gap
        let over = py - gap - box.height
        if under + box.height <= bottom { return (CGPoint(x: px, y: py), CGPoint(x: bx, y: under)) }
        if over >= top { return (CGPoint(x: px, y: py), CGPoint(x: bx, y: over)) }
        // No side has room: move the pair up together until the box ends at the bottom margin.
        py -= min(under + box.height - bottom, py - top)
        return (CGPoint(x: px, y: py), CGPoint(x: bx, y: py + preview.height + gap))
    }

    // The tile (or its preview) lifted, a gap, then the box. The preview stays where the tile was; the box takes the side that
    // has room (under it, else above it; beside it on a wide screen, else on its other side) and lines up with the preview's
    // edge. Only when neither side has room is the whole pair moved, and that happens before the first visible frame (both
    // parts are measured first), so nothing jumps. The preview lifts with the pop spring; the rows follow as a group.
    @ViewBuilder private func context(preview: AnyView?, picture: UIView?, shape: SwiftlyPressMenuShape, local: CGRect, size: CGSize,
                                     safe: EdgeInsets, rows: Int) -> some View {
        let margin = SwiftlyMenuMetric.margin
        let left = safe.leading + margin, right = size.width - safe.trailing - margin
        let top = safe.top + margin, bottom = size.height - safe.bottom - margin
        let usableW = right - left, usableH = bottom - top
        let wide = size.width >= 600
        let boxW = min(SwiftlyMenuMetric.width, usableW)
        let gap = SwiftlyPressMenuMetric.gap
        let previewMaxW = wide ? usableW - boxW - gap : usableW
        let previewMaxH = usableH * (wide ? 1 : 0.55)
        // Seeded so nothing waits for a measure pass: the tile's picture is the trigger's size, the box is its entry count
        // times the row height. Only a caller's own preview (size unknown) is measured before it shows.
        let seedPreview = CGSize(width: min(local.width, previewMaxW), height: min(local.height, previewMaxH))
        let shownPreview = previewSize != .zero ? previewSize : seedPreview
        let boxMax = wide ? usableH : max(160, usableH - shownPreview.height - gap)
        let shownBox = boxSize != .zero ? boxSize : HostBox<Entries>.estimate(width: boxW, maxHeight: boxMax, rows: rows)
        let measured = preview == nil || previewSize != .zero
        let outline = shape.outline
        let lifted = shown && measured && !reduceMotion

        let place = Self.place(preview: shownPreview, box: shownBox, local: local, wide: wide, gap: gap,
                               bounds: CGRect(x: left, y: top, width: usableW, height: usableH))
        let (px, py, bx, by) = (place.preview.x, place.preview.y, place.box.x, place.box.y)

        ZStack(alignment: .topLeading) {
            Group {
                if let preview {
                    preview.fixedSize(horizontal: false, vertical: true).clipShape(outline)
                } else if let picture {
                    SnapshotPicture(snapshot: picture)
                        .frame(width: local.width, height: local.height)
                        .clipShape(outline)
                        .accessibilityHidden(true)
                }
            }
            .frame(maxWidth: previewMaxW, maxHeight: previewMaxH)
            .fixedSize()
            .onGeometryChange(for: CGSize.self) { $0.size } action: { previewSize = $0 }
            .scaleEffect(lifted ? SwiftlyTokens.State.pressPreviewLift : 1)
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.pressPop, reduceMotion: reduceMotion), value: lifted)
            .offset(x: px, y: py)
            .opacity(measured ? 1 : 0)
            .allowsHitTesting(false)

            HostBox(width: boxW, maxHeight: boxMax, rows: rows, entries: entries)
                .fixedSize()
                .onGeometryChange(for: CGSize.self) { $0.size } action: { boxSize = $0 }
                .modifier(HostAppear(shown: shown && measured, anchor: wide ? (bx >= px ? .leading : .trailing) : (by >= py ? .top : .bottom)))
                .animation(shown && !reduceMotion ? SwiftlyMenuMotion.open.delay(SwiftlyTokens.Motion.pressRowsDelay.response) : (shown ? SwiftlyMenuMotion.open : SwiftlyMenuMotion.close),
                           value: shown && measured)
                .offset(x: bx, y: by)
                .opacity(measured ? 1 : 0)
        }
        .allowsHitTesting(shown)
    }
}

// MARK: - Modifiers used by the shells

/// The host's content for the press layer (`PressMenu.swift`): one controller per window instead of a cover per row. The look
/// travels with it, as the cover used to inherit it from the trigger.
@MainActor func swiftlyPressHost(kind: SwiftlyMenuHostKind, trigger: CGRect, entries: AnyView, look: SwiftlyMenuLook,
                                 dismiss: @escaping () -> Void) -> some View {
    MenuHost(kind: kind, trigger: trigger, entries: entries, dismiss: dismiss)
        .environment(\.swiftlyMenuLook, look)
}

struct HostedPresentation<Entries: View>: ViewModifier {
    @Binding var isPresented: Bool
    let kind: SwiftlyMenuHostKind
    let trigger: CGRect
    let entries: Entries

    func body(content: Content) -> some View {
        content.fullScreenCover(isPresented: $isPresented) {
            MenuHost(kind: kind, trigger: trigger, entries: entries) {
                var t = Transaction(); t.disablesAnimations = true
                withTransaction(t) { isPresented = false }
            }
        }
    }
}

/// A label that opens a pick list; with `primary` a tap runs it and a long press opens the list.
struct SwiftlyHostedPopup<Label: View, Entries: View>: View {
    let label: Label
    let entries: Entries
    let primary: (() -> Void)?
    @State private var open = false
    @State private var trigger: CGRect = .zero
    @State private var probe = SwiftlyMenuProbeBox()
    @State private var focus = SwiftlyFocusMemory()
    /// The current touch was held long enough to open the list, so its release is not a tap.
    @State private var held = false
    @Environment(\.swiftlyMenuFloats) private var floats

    private func present() {
        guard !floats else { presentBox(); return }
        guard !open else { return }
        SwiftlyHaptics.tap(.light)
        open = true
    }

    private func presentBox() {
        guard !open, let got = probe.capture(picture: false) else { return }
        focus.remember()
        trigger = got.frame
        SwiftlyHaptics.tap(.light)
        var t = Transaction(); t.disablesAnimations = true
        withTransaction(t) { open = true }
    }

    var body: some View {
        Group {
            if let primary {
                // **A real button, so the caller's button style draws it** (the Play button's fill was missing on a
                // title with several versions: a bare label with a tap gesture ignores `.buttonStyle`). The long press
                // opens the list and marks the touch, so its release does not start playback as well.
                Button {
                    if held { held = false } else { primary() }
                } label: {
                    label
                }
                .simultaneousGesture(
                    LongPressGesture(minimumDuration: 0.4)
                        .onChanged { _ in held = false }
                        .onEnded { _ in held = true; present() })
                .accessibilityAction(named: Text("Aktionen")) { present() }
            } else {
                Button(action: present) { label }
            }
        }
        .background(MenuProbe(box: probe))
        .modifier(PopupCarrier(floats: floats, isPresented: $open, trigger: trigger, entries: entries))
        .onChange(of: open) { _, now in if floats, !now { focus.restore() } }
    }
}

/// Where a pick list opens: the box under its button in the big player, the sheet from below everywhere else.
private struct PopupCarrier<Entries: View>: ViewModifier {
    let floats: Bool
    @Binding var isPresented: Bool
    let trigger: CGRect
    let entries: Entries

    func body(content: Content) -> some View {
        if floats {
            content.modifier(HostedPresentation(isPresented: $isPresented, kind: .popup, trigger: trigger, entries: entries))
        } else {
            content.modifier(SwiftlyHostedActionList(isPresented: $isPresented, title: Text(verbatim: ""), showsTitle: false,
                                                     message: nil, entries: entries))
        }
    }
}

/// A list of actions: not a box of its own but the family's sheet (flush to the bottom, one surface, one hairline, the
/// cancel row). The entries are the caller's buttons in the host's row; the sheet closes after the one that ran.
/// A transparent full-screen cover carries it, so a call inside a card still gets the whole screen and its scrim.
struct SwiftlyHostedActionList<Entries: View>: ViewModifier {
    @Binding var isPresented: Bool
    let title: Text
    let showsTitle: Bool
    let message: AnyView?
    let entries: Entries
    @State private var covered = false
    @State private var focus = SwiftlyFocusMemory()

    private func still(_ change: () -> Void) {
        var t = Transaction(); t.disablesAnimations = true
        withTransaction(t, change)
    }

    func body(content: Content) -> some View {
        content
            .onChange(of: isPresented) { _, now in if now { focus.remember(); still { covered = true } } }
            .onChange(of: covered) { _, now in if !now { focus.restore() } }
            .fullScreenCover(isPresented: $covered) {
                ActionSheetCover(title: title, showsTitle: showsTitle, message: message, entries: entries) {
                    still { covered = false; isPresented = false }
                }
            }
    }
}

private struct ActionSheetCover<Entries: View>: View {
    let title: Text
    let showsTitle: Bool
    let message: AnyView?
    let entries: Entries
    let finished: () -> Void
    @State private var opened = false
    /// The card has been told to leave: the cover stays for its animation but takes no touch.
    @State private var leaving = false

    /// The entries with the family's line between them (the app's minimum is iOS 18; the package's is lower).
    @ViewBuilder private var lines: some View {
        if #available(iOS 18.0, *) {
            Group(subviews: entries) { rows in
                ForEach(Array(rows.enumerated()), id: \.offset) { pair in
                    if pair.offset > 0 { SwiftlySheetLine() }
                    pair.element
                }
            }
        } else {
            entries
        }
    }

    var body: some View {
        Color.clear
            .swiftlySheet(opened: $opened, onGone: { finished() }) {
                if showsTitle { SwiftlySheetTitle(text: title, lines: 4) }
                if let message {
                    message
                        .partText(SwiftlyPartsTheme.sheetNote)
                        .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, SwiftlyTokens.Spacing.page)
                        .padding(.bottom, SwiftlyPartsTheme.sheetTitleBottom)
                }
                lines
                    .buttonStyle(HostRowStyle(inset: SwiftlyTokens.Spacing.page))
                    .environment(\.swiftlyMenuHostClose) { opened = false }
                SwiftlySheetEnd { opened = false }
            }
            .presentationBackground(.clear)
            .background(SwiftlyCoverTouchGate(deaf: leaving))
            .onAppear { opened = true }
            .onChange(of: opened) { _, now in
                guard !now else { return }
                // Deaf at once; the card leaves with the close spring and the cover goes when the card reports it is gone.
                leaving = true
            }
    }
}

/// Switches the presented controller's view off for touches while the cover is only waiting to be removed: a touch then
/// reaches the page beneath (UIKit looks past a view that takes no interaction), instead of a transparent full screen.
private struct SwiftlyCoverTouchGate: UIViewRepresentable {
    let deaf: Bool
    func makeUIView(context: Context) -> UIView {
        let v = UIView()
        v.isUserInteractionEnabled = false
        v.backgroundColor = .clear
        return v
    }
    func updateUIView(_ uiView: UIView, context: Context) {
        var r: UIResponder? = uiView
        var vc: UIViewController?
        while let n = r?.next { if let c = n as? UIViewController { vc = c; break }; r = n }
        while let p = vc?.parent { vc = p }
        guard let top = vc else { return }
        if top.view.isUserInteractionEnabled == deaf { top.view.isUserInteractionEnabled = !deaf }
    }
}
#endif
