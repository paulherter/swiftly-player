import JellyfinKit
import SwiftUI
import SwiftlyDesign
#if canImport(UIKit)
import UIKit
#endif
import SwiftlyDesign

// Music-side parts of the old Style.swift that the Player moved into SwiftlyDesign or dropped; kept for Sources/Music.

// MARK: - Buttons

/// The big white button at the top of every detail page. White with black text so
/// it stays readable over any poster.
struct PrimaryButtonStyle: ButtonStyle {
    /// Disabled means muted, not translucent.
    ///
    /// White at 40 percent over our background gives a strong gray, which looks like
    /// a button that simply does not respond, instead of one still waiting for
    /// input. A dark surface with quiet text says the same as everywhere else in
    /// the app.
    @Environment(\.isEnabled) private var released

    /// Full width, or only as wide as the label.
    ///
    /// Narrow, full width is right: the button stands alone in its row. Wide, it
    /// stands next to the action row and must not squeeze it out.
    var stretches = true

    /// **What the disabled button sits on.** Disabled, it falls back to `area`;
    /// on a sheet that is itself `area` it would vanish entirely, leaving quiet
    /// text without a button. There it sits one level higher, like the cards above it
    /// (load selection).
    var lockedArea: Color = Theme.area

    /// Corner radius; the detail page's main button passes `Theme.primaryDetailCorner` (16), the rest keep `Theme.corner`.
    var corner: CGFloat = Theme.corner

    /// Share already watched (0...1), drawn as a thin line inside the bottom edge of the button (prototype variant A:
    /// no text and no second bar under the button). `nil` draws nothing.
    var progress: Double?

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            // Primary button: 17 semibold. 16 is on no ladder; 17 is the sheet heading's
            // step, and a primary button is at least as loud.
            .font(.app(size: 17, weight: .semibold))
            .foregroundStyle(released ? Theme.onAccent : Theme.fontVeryQuiet)
            .padding(.horizontal, stretches ? 0 : 28)
            .frame(maxWidth: stretches ? .infinity : nil, minHeight: Theme.primaryHeight)
            .background {
                let shape = RoundedRectangle(cornerRadius: corner, style: .continuous)
                ZStack(alignment: .bottom) {
                    shape.fill(area(pressed: configuration.isPressed))
                    if released, let progress, progress > 0 {
                        Rectangle().fill(Color.black.opacity(0.08))
                            .frame(height: Theme.primaryProgressHeight)
                            .overlay(alignment: .leading) {
                                GeometryReader { box in
                                    Rectangle().fill(Theme.accent)
                                        .frame(width: box.size.width * min(max(progress, 0), 1))
                                }
                            }
                    }
                }
                .clipShape(shape)
            }
            // **The primary button shrinks too.** It used to signal the press only through
            // its surface, which made it the only button without a scale effect. The surface
            // stays: a white surface that darkens reads more clearly under the finger than a
            // scale effect alone.
            .scaleEffect(configuration.isPressed && !Theme.motionReduced ? 0.97 : 1)
            .animation(Theme.pressCurve(configuration.isPressed),
                       value: configuration.isPressed)
    }

    /// **White, everywhere.**
    ///
    /// For a while a different fill could be set here, for the Request button on
    /// Seerr, in accent. That is gone again: on a Seerr page the status already
    /// carries the accent, and a button in the same color next to it turns a signal
    /// for *state* into a base color.
    ///
    /// **the accent rule says exactly this:** the accent carries progress, selection and the
    /// Direct Play proof, never the base color of a button. The rule existed before
    /// the parameter did.
    private func area(pressed: Bool) -> Color {
        guard released else { return lockedArea }
        return Color.white.opacity(pressed ? 0.75 : 1)
    }
}


/// Secondary: muted surface, white text.
///
/// **The same height as the primary button.** It was two points shorter, and on
/// the movie page as on the sign-in page both stand directly on top of each
/// other, so the offset was visible. There was no reason for it; surface and font
/// size carry the difference, the height need not.
struct SecondaryButtonStyle: ButtonStyle {
    var stretches = true
    /// **The text in accent, the surface not.**
    ///
    /// For the second route to the same goal: Quick Connect sits below the sign-in
    /// button and is not a replacement for it but an offer. The accent on the text
    /// makes it visible without putting a second filled surface on the page; the
    /// one belongs to the primary button.
    ///
    /// Calculated: `accent` on `area` gives a contrast of 8.55:1.
    var accent = false
    /// The surface; one step up (`raised`) on a panel that is itself `area`.
    var area: Color = Theme.area
    /// Disabled means muted text, the same reasoning as on the primary button, and it
    /// was missing here entirely: "From start" looked usable while no plan existed,
    /// and did nothing.
    @Environment(\.isEnabled) private var released

    private var fontColor: Color {
        guard released else { return Theme.fontVeryQuiet }
        return accent ? Theme.accent : Theme.font
    }

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.app(size: 15, weight: .semibold))
            .foregroundStyle(fontColor)
            .padding(.horizontal, stretches ? 0 : 24)
            .frame(maxWidth: stretches ? .infinity : nil, minHeight: Theme.controlHeight)
            // **The press was invisible.** This used `Theme.erhoeht.opacity(1.6)`; opacity
            // above 1 clamps to 1.0, and `erhoeht` is opaque, so pressed looked pixel for
            // pixel like resting. Now a separate, lighter surface.
            .background(configuration.isPressed ? Theme.pressedArea : area,
                        in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
            // And the same scale effect as on every other button: without it, the secondary
            // button was the only one that stood still on press.
            .scaleEffect(configuration.isPressed && !Theme.motionReduced ? 0.97 : 1)
            .animation(Theme.pressCurve(configuration.isPressed),
                       value: configuration.isPressed)
    }
}


// MARK: - Small parts



// `ProgressBar` lives in `ProgressBar.swift` (iPhone and Mac share it; the TV draws a taller one).

/// The same bar, but only if the setting allows it.
///
/// The setting is called "Progress on tiles" and means exactly that; the bar under
/// the play button on the series page is unaffected and therefore keeps using the
/// bare `ProgressBar`.
///
/// Having the check here and not in `Picture` is no subtlety: `@AppStorage` attaches
/// an observer to the defaults, and in `Picture` every tile got one; with a hundred
/// visible posters that is a hundred observers for a setting that never changes
/// while scrolling. Here only the few titles that have any progress get one.
struct TileProgress: View {
    let share: Double
    @AppStorage("fortschritt") private var showItem = true

    var body: some View {
        if showItem { SwiftlyProgress(share, mode: .tile) }
    }
}


/// Own selection instead of `Menu` or `Picker`.
///
/// Apple's menu brings its own appearance: rounded glass, its own font, its own
/// spacing. Next to our flat, dark design it looks like a foreign body. This
/// selection belongs to us entirely: dimmed backdrop, flat surface, our font, our
/// accent.
struct SelectionSheet<Record: Identifiable>: View {
    @Binding var opened: Bool
    /// How tall the entries are together: measured, not assumed.
    @State private var contentHeight: CGFloat = 0
    let title: LocalizedStringKey
    let entries: [Record]
    let label: (Record) -> String
    let isSelected: (Record) -> Bool
    let select: (Record) -> Void
    /// **A heading before an entry**: separator line, heading below. In the title menu
    /// of Movies and Series, "Libraries" sits above the individual libraries, set off
    /// from "All" and "Collections", which are not libraries.
    var category: (Record) -> LocalizedStringKey? = { _ in nil }

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .sheet(opened: $opened) {
                SheetCategory(text: Text(title))

                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(entries) { entryRecord in
                            if let over = category(entryRecord) {
                                VStack(alignment: .leading, spacing: 0) {
                                    SeparatorLine()
                                    Text(over)
                                        .font(Theme.group)
                                        .tracking(Theme.lockGroup)
                                        .textCase(.uppercase)
                                        .foregroundStyle(Theme.fontVeryQuiet)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                        .padding(.horizontal, Theme.edgeSpacing)
                                        .padding(.top, Theme.tileSpacing)
                                        .padding(.bottom, 4)
                                        .accessibilityAddTraits(.isHeader)
                                }
                            }
                            Button {
                                select(entryRecord)
                                opened = false
                            } label: {
                                // **The selection row, as in the player.**
                                //
                                // The checkmark sits on the **left** and is always there as space, even when it
                                // shows nothing. Otherwise all labels shift as soon as the choice changes.
                                //
                                // Selected means **full white and semibold**, not accent: the accent carries
                                // state, never ranking, and "this is the one" is ranking. The checkmark used to
                                // sit on the right in turquoise, and the row was 50 tall.
                                // **17, not 15, and 52 tall, not 40.**
                                //
                                // A sheet that comes from below is not a list excerpt within a page: it stands on
                                // its own, has only a few rows and all the room for them. At 15 on 40 they sat on
                                // top of each other like fine print. Feedback: "the spacing between rows is too
                                // small, the rows themselves are so thin, it looks squeezed."
                                //
                                // 17 is Apple's `body` (read out with `Werkzeuge/systemcolors.sh`) and the size
                                // every system menu uses here; 52 gives the row a good 17 pt of air above and
                                // below.
                                HStack(spacing: 14) {
                                    Image(icon: "checkmark", size: 17)
                                        .font(.app(size: 17, weight: .semibold))
                                        .foregroundStyle(isSelected(entryRecord) ? Theme.font : .clear)
                                        .frame(width: 18)
                                        .accessibilityHidden(true)
                                    Text(label(entryRecord))
                                        .font(.app(size: 17,
                                                      weight: isSelected(entryRecord) ? .semibold : .regular))
                                        .foregroundStyle(isSelected(entryRecord) ? Theme.font
                                                                              : Theme.fontQuiet)
                                    Spacer(minLength: 0)
                                }
                                .padding(.horizontal, Theme.edgeSpacing)
                                // `minHeight`: with a larger font the row must be allowed to grow, otherwise it
                                // clips.
                                .frame(minHeight: Theme.rowHeight)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(Theme.PressRow())
                            // The checkmark is only an image; VoiceOver reports the selected state.
                            .accessibilityAddTraits(isSelected(entryRecord) ? .isSelected : [])
                        }
                    }
                    // Measured, not assumed; see below.
                    .onGeometryChange(for: CGFloat.self) { $0.size.height }
                        action: { contentHeight = $0 }
                }
                // **As tall as the entries, at most 340.**
                //
                // `.frame(maxHeight:)` alone is not enough: a `ScrollView` is vertically greedy
                // and takes the 340 even when four rows need only 204. What remained was an empty
                // space below the last row that does nothing.
                .frame(height: min(contentHeight, SwiftlyPartsTheme.sheetListMax))
                .scrollIndicators(.hidden)
                .swiftlySheetListFade()

                SheetLine()
                SheetCancel { opened = false }
            }
    }
}


/// Own switch instead of `Toggle`.
///
/// Apple's switch brings its own dimensions, radius and animation, and looks like
/// a foreign body next to flat surfaces.
struct ToggleSwitch: View {
    @Binding var an: Bool
    /// **Disabled means muted, not translucent**.
    ///
    /// Both button styles knew the state long ago; `Schalter` and `Eingabefeld`
    /// didn't know it at all: a disabled switch stood there in full accent and looked
    /// usable. The mapping is the same as on the primary button: the filled surface
    /// falls back to `area`, the white on it to `schriftSehrLeise`.
    @Environment(\.isEnabled) private var operable

    var body: some View {
        Button {
            // The light tick that Apple's switch also gives.
            Theme.jerk(.lightweight)
            an.toggle()
        } label: {
            ZStack(alignment: an ? .trailing : .leading) {
                Capsule()
                    // Off: `rand`, not an opacity of its own. The same role as every resting border,
                    // so the same token.
                    .fill(an ? (operable ? Theme.accent : Theme.area) : Theme.margin)
                    .frame(width: 46, height: 28)
            // **The hit area fills the row instead of inflating it.**
            //
            // This used `.frame(height: 44)`, meant as a minimum target, and it was a fixed
            // height. As a result the switch made **every row with a switch 72 pt tall**,
            // while one without sits at 47: 44 plus twice 14 padding. That was visible in the
            // settings. Feedback: "why is that so huge? They can go back to how they were."
            //
            // `maxHeight: .infinity` takes whatever height the row has anyway and demands
            // nothing. A row with a subtitle is a good 60 tall, one without just under 50; in
            // both cases more than the 44 that mattered, and the row determines its own
            // height again.
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
                Circle()
                    .fill(operable ? Color.white
                                    : Theme.fontVeryQuiet)
                    .frame(width: 22, height: 22)
                    .padding(.horizontal, 3)
            }
        }
        // **`.plain` stays here, on purpose.** A switch responds through its knob, which
        // moves; Apple's switches don't shrink on press, and `PressButton` would shrink
        // the whole pill. The three other `.plain` uses in the app (the "x" in the search
        // field, the expanding description, the eye in the password field) had no
        // response and now have one.
        .buttonStyle(.plain)
        .animation(Theme.toggle, value: an)
        // Custom controls are initially just "button" to VoiceOver. `isToggle` says what
        // this is and also reads out the state.
        .accessibilityRepresentation {
            Toggle(isOn: $an) { Text("Ein") }
        }
    }
}


/// How much of each edge of a sheet list fades (0 = none, 1 = full).
private struct ListEdges: Equatable {
    var top: Double = 0
    var bottom: Double = 0
}


private struct SubpageBackdrop: View {
    let distance: ScrollDistance

    var body: some View {
        let amount = Double(distance.value / 30)
        ZStack {
            HeaderBlur(strength: amount)
            HeaderHistory().opacity(amount)
        }
        .ignoresSafeArea(edges: .top)
    }
}


struct LoadingSpinner: View {
    var body: some View {
        ProgressView()
            .controlSize(.small)
            .tint(Theme.font)
            .accessibilityHidden(true)
    }
}


/// Seek bar in the player: 4 pt bar, 6 pt with a handle while scrubbing.
///
/// Own building block instead of Slider. Apple's slider brings a large shadowed
/// handle and its own track height; next to the rest of the player that looks like
/// a foreign body, and the design shows a thin line. The handle area still stays
/// 28 pt tall so a thumb can hit it; only three points of it are visible.
struct TimeSlider: View {
    /// "1 hour, 12 minutes" instead of "1:12:30": VoiceOver reads colons as colons.
    ///
    /// **Via the formatter, not as a sentence of our own.** This used a fixed German
    /// text "\(stunden) Stunden \(minuten) Minuten": on an English device VoiceOver
    /// said "12 Minuten" and "1 Stunden". The formatter speaks the device's language
    /// and knows the singular.
    static func spoken(_ seconds: Double) -> String {
        let whole = seconds.isFinite ? Int(max(0, min(seconds, 360_000))) : 0
        return (whole < 60 ? spokenSeconds : spokenHoursMinutes).string(from: TimeInterval(whole)) ?? ""
    }

    private static func spokenFormatter(_ units: NSCalendar.Unit) -> DateComponentsFormatter {
        let f = DateComponentsFormatter()
        f.unitsStyle = .full
        f.allowedUnits = units
        f.zeroFormattingBehavior = .dropLeading
        return f
    }
    private static let spokenSeconds = spokenFormatter([.second])
    private static let spokenHoursMinutes = spokenFormatter([.hour, .minute])

    @Binding var value: Double
    let until: Double
    /// **Where the sections begin, in seconds.**
    ///
    /// The player has long loaded them, for the skip card and the countdown, and the
    /// slider knew nothing about it. A slider that shows the notches says at a glance
    /// how the film is built: where the intro ends, where the credits begin. Empty
    /// means "none known", and then the slider looks as before.
    var marks: [Double] = []
    /// **The file's chapters** (``Kapitelleiste/brauchbar(_:)``); they divide the
    /// slider into pieces. Empty: one piece, as before.
    var chapter: [Chapter] = []
    /// **How far the hit area extends beyond the slider** (upward, never downward):
    /// below the slider sits the home indicator, and whoever swipes up there wants to
    /// leave the app, not scrub.
    var hitTop: CGFloat = 0
    var onPush: (Bool) -> Void

    @State private var width: CGFloat = 0
    @State private var atPush = false
    /// Runs as long as a finger is down. If the system cancels the gesture (swipe to
    /// the home screen), it resets itself; `onEnded` doesn't come then.
    @GestureState private var touched = false
    /// Whether this touch was taken over as scrubbing. `nil`: still open.
    @State private var adopted: Bool?
    /// The notch the slider is currently snapped to, so that the tick fires once on
    /// snapping, not on every movement on it.
    @State private var inSnapped: Double?

    private var share: CGFloat {
        guard until > 0 else { return 0 }
        return min(max(CGFloat(value / until), 0), 1)
    }

    /// The section boundaries as a fraction, without those at the two edges.
    private var notches: [CGFloat] {
        guard until > 0 else { return [] }
        return marks.map { CGFloat($0 / until) }
            .filter { $0 > 0.01 && $0 < 0.99 }
    }

    /// Gap between two chapters: as wide as a notch.
    private static let gap: CGFloat = 2
    /// No piece gets narrower; a tighter cut is dropped
    /// (``Kapitelleiste/stuecke(grenzen:dauer:breite:mindestbreite:)``).
    private static let minWidth: CGFloat = 8

    private var pieces: [ChapterBar.Piece] {
        ChapterBar.pieces(limits: ChapterBar.limits(chapter, duration: until), duration: until,
                              width: Double(width), minWidth: Double(Self.minWidth))
    }

    /// **What the slider snaps to:** the notches of the sections and the cuts between
    /// chapters, but only those that are visible and only with room next to them
    /// (``Kapitelleiste/fangschnitte(_:dauer:breite:)``). Otherwise, with densely set
    /// chapters, it would only jump from one to the next.
    private func snapMarks(_ pieces: [ChapterBar.Piece]) -> [Double] {
        marks + ChapterBar.snapCuts(pieces, duration: until, width: Double(width))
    }

    /// For VoiceOver: position, length and, if there is one, the chapter.
    private var spokenValue: String {
        let spot = String(localized: "\(Self.spoken(value)) von \(Self.spoken(until))")
        guard let name = ChapterBar.chapter(at: value, in: chapter)?.name, !name.isEmpty
        else { return spot }
        return String(localized: "\(spot), \(name)")
    }

    private static let thickness: CGFloat = 4
    private static let thicknessRaised: CGFloat = 6

    /// **Track, bar and notches, at full height, without shape.** The corners, the
    /// gaps and how thick each piece is are given only by the mask.
    private var track: some View {
        ZStack(alignment: .leading) {
            // **White 30 %.** The player controls sit on pure black, so the track
            // carries a light tone and the bar above it the full white. The note about a
            // *dark* track that stood here belonged to the sheet handle and has been moved
            // back there; the track stays dark only where it lies over a poster, on the tile
            // bar.
            Rectangle().fill(Color.white.opacity(0.3))
            // At the thickness of the slider, not of the mask: otherwise the end of the bar
            // at rest would be a flat arc instead of a round one.
            Capsule().fill(.white)
                .frame(width: width * share, height: atPush ? Self.thicknessRaised : Self.thickness)

            // **Notches at the section boundaries.**
            //
            // Two points wide, in `reason`, so dark, since they lie both on the light track
            // and on the white bar and must be visible on both. A light line would have
            // vanished on the bar.
            //
            // The boundary at 0 and the one at the total length are dropped: one coincides
            // with the start, the other with the end, and a notch right at the edge reads as
            // fraying.
            ForEach(notches, id: \.self) { spot in
                Rectangle().fill(Theme.reason)
                    .frame(width: 2)
                    .offset(x: width * spot - 1)
            }
        }
        .frame(height: Self.thicknessRaised)
    }

    var body: some View {
        // **At rest only the line, while scrubbing a handle in accent color.** That is
        // how the player design has it: four points without a handle, six points and a
        // handle when touched; the only place in the player where the accent color
        // appears.
        //
        // **With chapters only the piece under the finger rises** to six points, the
        // others stay at four: while scrubbing you see which chapter you are in without
        // having to read the preview. Without chapters the whole bar is the one piece,
        // and everything stays as in the design.
        let grip: CGFloat = 18
        let pieces = pieces

        ZStack(alignment: .leading) {
            track
                // The shape comes from the mask: a capsule, or one piece per chapter.
                .mask(alignment: .leading) {
                    ChapterMask(pieces: pieces, width: width, gap: Self.gap,
                                 thickness: Self.thickness,
                                 elevated: atPush
                                     ? ChapterBar.piece(at: Double(share), in: pieces) : nil,
                                 thicknessRaised: Self.thicknessRaised, motion: Theme.toggle)
                }

            Circle().fill(Theme.accent).frame(width: grip, height: grip)
                .scaleEffect(atPush ? 1 : 0.4)
                .opacity(atPush ? 1 : 0)
                .offset(x: width * share - grip / 2)
        }
        .animation(Theme.toggle, value: atPush)
        // For VoiceOver a slider, not a nameless surface: `adjustableAction` also lets
        // the position be changed by swiping.
        .accessibilityElement()
        .accessibilityLabel("Abspielstelle")
        .accessibilityValue(Text(verbatim: spokenValue))
        .accessibilityAdjustableAction { bearing in
            let step = max(until / 20, 10)
            switch bearing {
            case .increment: value = min(until, value + step)
            case .decrement: value = max(0, value - step)
            @unknown default: break
            }
            onPush(false)
        }
        // 44 instead of 28: the bar is three points tall, yet it must be hit with a
        // thumb. Only the line stays visible.
        .frame(height: 44)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        // **The hit area grows upward.** It hangs as a background at the bottom edge and
        // is `hitTop` taller than the slider.
        .background(alignment: .bottom) {
            Color.clear
                .frame(height: 44 + hitTop)
                .contentShape(Rectangle())
                .gesture(shove)
        }
        .onChange(of: touched) { _, now in
            // Cancelled by the system: clean up without jumping.
            if !now, atPush { complete() }
            if !now { adopted = nil }
        }
    }

    /// **Only a predominantly horizontal drag is taken over.**
    ///
    /// Until the finger has moved `decision` points, nothing happens. If it then
    /// moves more vertically than horizontally, the touch belongs to the system (home
    /// swipe, notifications) and the slider doesn't move. A tap without movement
    /// jumps to that position on release.
    private static let decision: CGFloat = 8

    private func pointSet(_ x: CGFloat) {
        guard width > 0 else { return }
        let raw = Double(min(max(x / width, 0), 1)) * until
        // **It snaps to the notches** (`NotchesSnap`): close enough to a section
        // boundary it stands exactly on it, with a light tick on snapping.
        if let notch = NotchesSnap.notch(value: raw, until: until, marks: snapMarks(pieces),
                                        width: Double(width)) {
            value = notch
            if inSnapped != notch {
                inSnapped = notch
                Theme.jerk(.lightweight)
            }
        } else {
            value = raw
            inSnapped = nil
        }
    }

    private func complete() {
        inSnapped = nil
        atPush = false
        onPush(false)
    }

    private var shove: some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($touched) { _, condition, _ in condition = true }
            .onChanged { gesture in
                if adopted == nil {
                    let dx = abs(gesture.translation.width), dy = abs(gesture.translation.height)
                    guard max(dx, dy) >= Self.decision else { return }
                    adopted = dx > dy
                    guard adopted == true else { return }
                    atPush = true
                    onPush(true)
                }
                guard adopted == true else { return }
                pointSet(gesture.location.x)
            }
            .onEnded { gesture in
                defer { adopted = nil }
                if adopted == nil {
                    // Tap: barely moved, so jump.
                    atPush = true
                    onPush(true)
                    pointSet(gesture.location.x)
                    complete()
                } else if adopted == true {
                    complete()
                }
            }
    }
}


/// **One soft blur behind a scrolling header**: strongest at the top edge (status bar),
/// gone toward the bottom of the header area. No glass, no hairline. It sits below
/// `HeaderHistory` and takes the same strength, so it only shows once content runs under it.
struct HeaderBlur: View {
    /// 0 to 1, the same value that drives the gradient next to it.
    var strength: Double
    var gift: CGFloat = 17

    var body: some View {
        // **Dark on top of the blur, not the blur alone** : every system
        // material carries a light layer, so the blur on its own brightened the header to
        // light grey. Our ground tone over it, almost opaque at the top and fading out,
        // makes the edge darker and glassy instead.
        //
        // **The dark tone leads, the blur follows** ("the first millimetre
        // flashes bright"). With both on the same ramp, the blur's light layer showed at
        // once while the tone did not cover yet. Now the tone is full after a third of the
        // ramp and the blur grows quadratically, so the edge can never be brighter than
        // before scrolling.
        ZStack {
            Blur(fullUntil: 0.3, strength: strength * strength)
            // Darker at the top ("noch ein Stück zu hell").
            LinearGradient(stops: [.init(color: Theme.reason.opacity(0.97), location: 0),
                                   .init(color: Theme.reason.opacity(0.78), location: 0.45),
                                   .init(color: Theme.reason.opacity(0), location: 1)],
                           startPoint: .top, endPoint: .bottom)
                .opacity(min(1, strength * 3))
        }
            .padding(.bottom, -gift)
            .ignoresSafeArea(edges: .top)
            .allowsHitTesting(false)
    }
}


/// **A pill that shows its value and opens a sheet.**
///
/// The difference to `SelectionChip` is the question it answers: the chip is *one
/// possibility among several open ones* and lights up when it applies; the pill is
/// *the applicable value itself*. A row of chips reads as an expanded menu someone
/// left open; a row of pills as a toolbar. That is what caused the unfinished
/// impression.
///
/// It had existed once before as a build, in the middle of the library page, only
/// for sorting. With the second need it would have stood there twice.
struct ValuePill: View {
    let symbol: String
    let text: String
    let perform: () -> Void

    var body: some View {
        Button(action: perform) {
            HStack(spacing: 6) {
                Image(icon: symbol, size: 11)
                    .font(.app(size: 11, weight: .medium))
                    .foregroundStyle(Theme.font)
                    .accessibilityHidden(true)
                Text(verbatim: text)
                    .font(.app(size: 13, weight: .medium))
                    .foregroundStyle(Theme.font)
            }
            .padding(.horizontal, 12)
            // `minHeight`: the pill carries text, and a fixed height clips it as soon as the
            // system font grows.
            .frame(minHeight: Theme.pillMinHeight)
            // **Fill without border.** They were the only buttons in the app with an outline
            // and therefore looked like a foreign kind. Feedback on "All" and "A-Z": "they
            // look so different, they have this outline that nothing else has." The surface
            // alone says "you can press here"; the border says the same a second time and
            // draws an edge no other button has.
            .background(Theme.area, in: Capsule())
                .padding(.vertical, 7)
                .contentShape(Rectangle())
                .padding(.vertical, -7)
        }
        .buttonStyle(Theme.PressButton())
    }
}


/// Selection chip: one possibility out of a few, without a list.
///
/// For filters and short value ranges. A list would be more effort than benefit
/// here, since you see everything at once anyway.
/// Chip surface. iPhone/iPad: the app's chip glass (`swiftlyGlass(.chip)`), selected = accent fill.
/// Other platforms keep the old flat fills.
struct ChipSurface: ViewModifier {
    let an: Bool
    func body(content: Content) -> some View {
        #if os(iOS)
        content.background {
            if an {
                Capsule().fill(Theme.accent)
            } else {
                Color.clear.swiftlyGlass(.chip, in: Capsule()).allowsHitTesting(false).transition(.swiftlyFade)
            }
        }
        #else
        content.background(an ? Theme.raised : Theme.area, in: Capsule())
        #endif
    }
}


struct SelectionChip: View {
    let text: String
    /// An icon before the word: the funnel at the selected sort value, as on the Mac.
    /// `nil` means: only the word.
    var symbol: String?
    let an: Bool
    let action: () -> Void

    private var chipLabel: Color {
        #if os(iOS)
        an ? Theme.onAccent : Theme.font
        #else
        an ? Theme.font : Theme.fontQuiet
        #endif
    }

    var body: some View {
        Button(action: action) {
            // **Selected is white, not accent.**
            //
            // It used to be the accent, which made the same chip row look different on iPad
            // than on Mac, where it is white. It also fits the rule better: the accent
            // carries state, and "this filter currently applies" is a selection. On the TV it
            // was changed for the same reason.
            HStack(spacing: 6) {
                if let symbol {
                    Image(icon: symbol, size: 11).font(.app(size: 11, weight: .semibold))
                        .accessibilityHidden(true)
                }
                Text(text)
                    // **One weight, not two.**
                    //
                    // This used `an ? .semibold : .regular`. Semibold is wider than Regular, and the
                    // chips stand **side by side horizontally**: when switching, every neighbor to
                    // its right shifted. With the accent that didn't happen, since color changes no
                    // width. 13 Medium is the step in between, and it applies in both states.
                    .font(.app(size: 13, weight: .medium))
            }
                .foregroundStyle(chipLabel)
                .padding(.horizontal, 12)
                // `minHeight`: a fixed height plus text is the trap that already struck at
                // `Schalter`.
                .frame(minHeight: Theme.pillMinHeight)
                // **No second primary button.**
                //
                // Selected used `Theme.font` as surface with `reason` as text: character for
                // character the primary button, and on the library page several chips stand
                // there, so several fully filled objects. Only one is allowed. When the
                // accent was removed, the inversion was chosen instead of the rule.
                //
                // Now the choice carries three quiet signs at once (surface `selected`, full
                // border, full text), and none of them changes a dimension.
                // **Two fills instead of fill and border.**
                //
                // Selected used to carry a full white border, which made the chip the only button
                // in the app with a drawn edge. `selected` (white at 8 percent) also came out
                // **darker** than `area` on the page: the choice made the chip darker instead
                // of lighter, exactly backwards.
                //
                // Now one step up the ladder and full text: two signs that both go in the right
                // direction, and none changes a dimension.
                .modifier(ChipSurface(an: an))
                .padding(.vertical, 7)
                .contentShape(Rectangle())
                .padding(.vertical, -7)
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(text)
        .accessibilityAddTraits(an ? [.isButton, .isSelected] : .isButton)
    }
}


#if DEBUG
/// DEBUG only: a seam for the Music app's motion meter (`BlattMeter`, Music/iOS/BlattDebug). The shared code only
/// calls these closures when somebody has set them, so the other apps see nothing.
enum BlattHook {
    nonisolated(unsafe) static var count: ((String) -> Void)?
    nonisolated(unsafe) static var value: ((String, CGFloat) -> Void)?
}


/// DEBUG only: reports the value it is given on every frame of an animation (an `Animatable` view gets the
/// interpolated value), so the meter sees what is really applied, not the target.
struct BlattValueProbe: View, Animatable {
    var name: String
    var v: CGFloat
    nonisolated var animatableData: CGFloat {
        get { v }
        set { v = newValue }
    }
    var body: some View {
        let _ = BlattHook.value?(name, v)
        Color.clear.frame(width: 0, height: 0).allowsHitTesting(false)
    }
}

#endif

/// **A sheet from below: ours, recalculated with Apple's physics.**
///
/// Three attempts, and the third is the one that stays. In order, since each
/// attempt contributed something:
///
/// 1. **Self-built, without sliding up.** `.transition(.move)` left the background
/// in the safe zone on closing; a strip remained under the sheet. 2. **Self-built,
/// with a measured card.** The strip was gone and the slide-up was there, but it
/// rightly felt wrong: everything that makes a motion smooth was missing, rubber
/// band, throw velocity, a spring that takes over the finger's momentum.
/// 3. **Apple's `sheet`.** That solved it but brought **iOS 26** along: there a
/// sheet with a partial height floats, with margin left and right and spacing at
/// the bottom; it goes to the edge only at full height. Checked, not guessed:
/// **there is no API against it.**
///
/// So ours again, but this time with what was missing in attempt 2, and that is
/// computable and no feeling:
///
/// - **Rubber band upward.** Upward there is nothing to see, so it may hardly
/// move, but it must move *something*, otherwise the finger feels like it is on
/// concrete. The same formula as `UIScrollView`.
/// - **The momentum goes into the spring.** `DragGesture` provides `velocity`
/// since iOS 17; the velocity at release is converted to the remaining distance
/// and passed as `initialVelocity`. That is the whole difference between "snaps
/// back" and "glides back".
/// - **A fast swipe closes, even if short.** Above 700 points per second a
/// centimeter is enough.
/// - **The threshold depends on the sheet height**, not on a fixed number: a sheet
/// with three rows must not demand the same distance as one with twelve.
struct SheetModifier<SheetContent: View>: ViewModifier {
    @Binding var opened: Bool
    /// `false`: no scrim and no tap-to-close, the page behind stays visible and reachable
    /// outside the card (the looks panel, which shows the page in the look being tried).
    var dimmed = true
    /// A tone of light at the top of the card, drawn on the whole card (handle strip
    /// included) and clipped to its rounded corners, so it fades out without an edge.
    var light: Color?
    /// A faint second tone mixed into `light` (the look's mark gradient); `nil` is one tone.
    var lightTint: Color?
    @ViewBuilder var sheetContent: () -> SheetContent

    /// How tall the card is: determines how far it travels out, how much the rubber
    /// band gives, and when a pull is enough to close. **Measured, not assumed.**
    @State private var cardsHeight: CGFloat = 400
    /// How far the finger has currently displaced it. **A reference, read only by the views that draw it** (the card's
    /// offset, the scrim): a touch event changes it without running this modifier's `body`, so the caller's
    /// `sheetContent()` is not built again for every event of a drag.
    @State private var pull = SheetPull()

    /// **The card's own state, one turn of the run loop behind `opened` when opening.** A step that changes
    /// the sheet's content in the same moment (the gift sheet goes from nothing to the looks panel) inserts its
    /// views inside the slide-up animation, and SwiftUI does not carry a freshly inserted view along with the
    /// animated offset of its parent: the card rose, the content stood at its end position and faded in
    /// (measured, simulator video, 19.10.2026). So the content is inserted while the card is still below the
    /// screen, and the slide starts in its own transaction right after, as one view. (It used to wait 40 ms for
    /// this; one turn of the run loop is enough, the insertion has been committed by then.)
    ///
    /// **Every move of the card is a spring on this value.** Opening, closing by `close(with:)` and closing by
    /// a caller that just sets `opened = false` all go through it, so the finger's speed is never replaced by
    /// a fixed curve that an inner `.animation` would put on the offset.
    @State private var shown = false

    /// On iPad (regular width) the card is a centered panel of sensible width instead of the
    /// full screen width; on iPhone and in compact iPad windows nothing changes.
    @Environment(\.horizontalSizeClass) private var sizeClass
    private var cardWidth: CGFloat { sizeClass == .regular ? 600 : .infinity }

    /// What the card's position follows.
    private var present: Bool { shown }

    func body(content: Content) -> some View {
        content
            .overlay {
                #if DEBUG
                let _ = BlattHook.count?("sheet.body")
                #endif
                sheet
            }
            .onChange(of: opened, initial: true) { _, now in
                #if DEBUG
                BlattHook.count?("sheet.opened=\(now)")
                #endif
                // A drag the system cancelled never reached onEnded: its zero point must not carry into the next one.
                pull.anchor = nil
                if now {
                    DispatchQueue.main.async {
                        guard opened, !shown else { return }
                        withAnimation(spring(to: 0, with: 0)) { shown = true }
                    }
                } else if shown {
                    // Closed by a caller (Cancel, a chosen row, the escape action), not by `close(with:)`.
                    withAnimation(spring(to: cardsHeight + 400, with: 0)) {
                        shown = false
                        pull.value = 0
                    }
                }
            }
    }

    private var sheet: some View {
        ZStack(alignment: .bottom) {
            SheetScrim(pull: pull, height: cardsHeight, on: present && dimmed)
                // The scrim opens with the pull: pulling the sheet down already brightens the
                // page behind it.
                .ignoresSafeArea()
                // It opens and closes with the card's spring (the transaction of `shown` carries it) and
                // follows the pull one to one while the finger is down.
                .animation(Theme.sheetMotion, value: dimmed)
                .allowsHitTesting(dimmed)
                .onTapGesture { close(with: 0) }

            VStack(spacing: 0) {
                // **White 18 %, not dark**.
                //
                // The handle used `reason` at 78 %; calculated on `area` that is about #0D0D0F
                // on #161619, so **darker than the card it lies on**. Putting something
                // darker into a lighter card reverses the direction and reads as a hole, not as a
                // handle. That the same value is right on the progress bar and the tile badge
                // changes nothing: those lie over a poster, not on a surface.
                Capsule()
                    .fill(Color.white.opacity(0.18))
                    .frame(width: 36, height: 5)
                    .padding(.top, 8)
                    // Too narrow to hit, and that doesn't matter: the whole sheet is dragged. For
                    // VoiceOver it is nothing.
                    .accessibilityHidden(true)

                #if DEBUG
                let _ = BlattHook.count?("sheet.content")
                #endif
                sheetContent()
            }
            .frame(maxWidth: cardWidth, alignment: .leading)
            .background {
                // **The surface extends further down than the card ever travels.** The spring
                // overshoots on opening, so the card lifts briefly. If the surface ended at its
                // bottom edge, the content underneath would flash through at that moment. "The
                // bounce on opening is great."
                UnevenRoundedRectangle(topLeadingRadius: Theme.cornerSheet,
                                       topTrailingRadius: Theme.cornerSheet,
                                       style: .continuous)
                    .fill(Theme.area)
                    .overlay(alignment: .top) {
                        if let light {
                            CardLight(tone: light, tint: lightTint)
                        }
                    }
                    .clipShape(UnevenRoundedRectangle(topLeadingRadius: Theme.cornerSheet,
                                                      topTrailingRadius: Theme.cornerSheet,
                                                      style: .continuous))
                    // Hairline (UI kit 2026-11-05). **No shadow:** the card is 400 pt taller than the
                    // screen, and a 30 pt blur on it was redrawn every frame of the slide-in (choppy).
                    .overlay {
                        UnevenRoundedRectangle(topLeadingRadius: Theme.cornerSheet,
                                               topTrailingRadius: Theme.cornerSheet,
                                               style: .continuous)
                            .strokeBorder(Theme.margin, lineWidth: 1)
                    }
                    .padding(.bottom, -400)
                    .ignoresSafeArea(edges: .bottom)
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height }
                action: { cardsHeight = $0 }
            .modifier(SheetPullOffset(pull: pull, shown: present, hidden: cardsHeight + 400))
            // **The slide-up belongs here, not at the call sites**, and it is a spring on `shown` (see there)
            // in both directions: whoever presses "Cancel" or selects something sets `opened` without any
            // animation and the sheet still slides out. There is no `.animation` on the offset: it would
            // replace the spring of `close(with:)` and drop the finger's speed.
            .gesture(drag)
            // **Closed means gone, for VoiceOver too.** The closed sheet lay only below the
            // screen edge; VoiceOver found its buttons anyway and read "Remove all" in the
            // settings (checked with a font sample). When open, `isModal` keeps the focus in
            // the sheet.
            .accessibilityElement(children: .contain)
            .accessibilityHidden(!opened)
            .accessibilityAddTraits(opened ? .isModal : [])
        }
        // The stack must fill the screen; otherwise the overlay is sized to its content
        // and the card sits at the top.
        //
        // **Without `ignoresSafeArea` on the stack**, and that is the difference between
        // a button above the home indicator and one below it: the content ends at the
        // safe area, only the surface runs beyond.
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .allowsHitTesting(opened)
        // **Otherwise VoiceOver users can't get out.** Closing happens by dragging or by
        // a tap on the scrim, and neither exists with VoiceOver, and not every sheet
        // carries a Cancel row. `.escape` is the gesture the system knows for this; the
        // player already does it at its three levels.
        .accessibilityAction(.escape) { if opened { close(with: 0) } }
    }

    private var drag: some Gesture {
        // The global space: the card moves under the finger, a local translation would measure against the moving card.
        DragGesture(coordinateSpace: .global)
            .onChanged { value in
                // A new drag has a new start point; one the system cancelled never reached onEnded and left its anchor.
                if pull.startY != value.startLocation.y {
                    pull.startY = value.startLocation.y
                    pull.anchor = nil
                }
                // **The pull starts at the finger, not at the slop.** The first event already carries about
                // 10 pt of translation (the gesture's minimum distance); taking it over made the sheet jump
                // by that much when the drag began. The first event is the zero point instead.
                let start = pull.anchor ?? value.translation.height
                pull.anchor = start
                let distance = value.translation.height - start
                // Downward one to one, upward with resistance.
                pull.value = distance >= 0 ? distance : -rubber(-distance)
            }
            .onEnded { value in
                let distance = value.translation.height - (pull.anchor ?? 0)
                pull.anchor = nil
                let fast = value.velocity.height
                // A quarter of the sheet height, or a fast swipe.
                if distance > cardsHeight * 0.25 || fast > 700 {
                    close(with: fast)
                } else {
                    withAnimation(spring(to: 0, with: fast)) { pull.value = 0 }
                }
            }
    }

    /// `UIScrollView`'s rubber band: the further you pull, the less it gives. `c =
    /// 0.55` is Apple's coefficient.
    private func rubber(_ distance: CGFloat) -> CGFloat {
        let d = max(cardsHeight, 1)
        return (1 - (1 / (distance * 0.55 / d + 1))) * d
    }

    /// A spring that takes over the finger's momentum.
    ///
    /// `initialVelocity` counts in **units of value change per second**, not in
    /// points; hence divide by the remaining distance. Without this conversion the
    /// number is either ineffective or flings.
    private func spring(to target: CGFloat, with momentum: CGFloat) -> Animation {
        if Theme.motionReduced { return Theme.sheetMotion }
        let leg = max(abs(target - pull.value), 1)
        let beginning = min(max(Double(momentum / leg), -25), 25)
        return .interpolatingSpring(mass: 1, stiffness: 280, damping: 32,
                                    initialVelocity: beginning)
    }

    private func close(with momentum: CGFloat) {
        pull.anchor = nil
        withAnimation(spring(to: cardsHeight + 400, with: momentum)) {
            shown = false
            opened = false
            pull.value = 0
        }
    }
}


/// How far the finger has pulled the card down, and where its drag began. Read by `SheetPullOffset` and `SheetScrim`
/// only, so a touch event redraws those two and nothing else.
@Observable
final class SheetPull {
    var value: CGFloat = 0
    /// The translation of the drag's first event (not observed: only the gesture reads it).
    @ObservationIgnored var anchor: CGFloat?
    /// Where the drag that set `anchor` began, to tell a new drag from the same one.
    @ObservationIgnored var startY: CGFloat?
}


/// The card's place: at the finger while it is up, below the screen edge while it is not.
private struct SheetPullOffset: ViewModifier {
    let pull: SheetPull
    let shown: Bool
    let hidden: CGFloat

    func body(content: Content) -> some View {
        let y = shown ? pull.value : hidden
        content
            .offset(y: y)
            #if DEBUG
            .background(BlattValueProbe(name: "sheet.y", v: y))
            #endif
    }
}


/// The page behind the card, dimmed less the further the card is pulled down.
private struct SheetScrim: View {
    let pull: SheetPull
    let height: CGFloat
    let on: Bool

    var body: some View {
        let share = Double(min(max(pull.value, 0) / max(height, 1), 1))
        Rectangle().fill(.black.opacity(on ? Theme.sheetScrimAlpha * (1 - share) : 0))
    }
}


/// The heading above a sheet's content.
///
/// Takes `Text` and no key: sometimes a fixed title ("Sort") stands there,
/// sometimes a movie title from the server, which must not be translated.
///
/// **13 pt gray was too quiet.** The size was built for a sheet with four rows; a
/// filter sheet takes half the screen, and there the same title read like a
/// footnote above the main thing. Now 17 semibold in white, with an edge below;
/// Plex's sheets do the same, only centered. **We don't adopt the centering:** our
/// headers are left-aligned everywhere, and the left-alignment rule says so for headers too.
struct SheetCategory: View {
    let text: Text

    var body: some View {
        VStack(spacing: 0) {
            text
                .font(Theme.section)
                .tracking(Theme.lockSection)
                .foregroundStyle(Theme.font)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Theme.edgeSpacing)
                // 8 for the handle, 5 for its height, 5 here: together the same 18 as before,
                // when nothing stood above the title.
                .padding(.top, 4)
                .padding(.bottom, 14)
            // **No line below the heading.** It used to be here and separated the title from
            // what it announces: two means for the same statement, and the spacing already
            // does it. The spec says so explicitly: "Heading 17 Semibold without a line
            // below."
        }
    }
}


/// The badge at the top right of a tile.
///
/// **White on dark, not accent.** The accent carries progress and selection; a
/// badge is a statement.
///
/// Which statement is on it is decided by `DisplayRules.tileMark` in the
/// package; here only the wording and the look live.
struct TileBadge: View {
    let mark: TileMark

    var body: some View {
        HStack(spacing: 3) {
            if mark == .watched {
                // Checkmark of the tile badge: 10, like its text. Before 9.
                Image(icon: "checkmark", size: 10).font(.app(size: 10, weight: .semibold))
            }
            if let text = wording {
                // **Without tracking.**
                //
                // The ladder gives the badge step +0.10 em, and that is right for **uppercase**.
                // What otherwise clumps together as a block is tracked; capitals do that,
                // lowercase doesn't. This mark carries "3 open" and "2 seasons", ordinary words,
                // and 1.0 pt on a size of 10 visibly pulls them apart. Feedback: "remove the gaps
                // in O P E N."
                //
                // The token stays: it still applies to the step, this mark just has no
                // uppercase.
                Text(verbatim: text)
                    .font(Theme.badge)
            }
        }
        .foregroundStyle(Theme.font)
        .padding(.horizontal, wording == nil ? 5 : 6)
        .padding(.vertical, 3)
        .background {
            // 9, not 6: the tile beneath has 10, and a mark more angular than its ground
            // stands out.
            RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous)
                .fill(Theme.reason.opacity(0.78))

        }
        .padding(6)
    }

    private var wording: String? {
        switch mark {
        case .watched: nil
        case .opened(let n): String(localized: "\(n) offen")
        case .seasons(let n): n == 1 ? String(localized: "1 Staffel")
                                      : String(localized: "\(n) Staffeln")
        }
    }
}


/// The line above a sheet's footer, **across the full width.**
///
/// `SeparatorLine` indents 18 points because it sits between rows with icons. Above a
/// button that takes the full width, the same line looks like a mistake;
/// **The divider in a sheet, and continuous.**
///
/// Three builds ran side by side in the sheets: `SeparatorLine` with its side inset
/// of 18, the same with an additional 38 for indented episodes, and a calculated
/// one that started after the icon (`separatorInset - edgeSpacing`). Three starts in
/// one sheet, and none coincided with an edge. Feedback: "the lines don't go all
/// the way through, they stop at the icon, that looks very messy."
///
/// An inset is right in a **list** that stands at the screen edge: it says the
/// rows belong together and the icon in front leads the group. In a sheet the card
/// itself is already the group; its rounded edge says it louder than an inset
/// could. Then the inset is only a second edge that aligns with no other.
///
/// Continuous means: from card edge to card edge, without exception.
struct SheetLine: View {
    var body: some View {
        Rectangle().fill(Theme.line).frame(height: 1)
    }
}


/// The Cancel row at the foot of a sheet.
struct SheetCancel: View {
    /// The word, when the core gives it (the report sheet); `nil` keeps the app's own "Abbrechen".
    var text: String?
    let perform: () -> Void

    private var cancelWord: Text {
        text.map { Text(verbatim: $0) } ?? Text("Abbrechen")
    }

    var body: some View {
        Button(action: perform) {
            cancelWord
                // Cancel is a secondary button: 15 semibold. Before 16.
                .font(.app(size: 15, weight: .semibold))
                .foregroundStyle(Theme.fontQuiet)
                .frame(maxWidth: .infinity, minHeight: Theme.rowHeight)
        }
        .buttonStyle(Theme.PressRow())
    }
}


/// Short feedback at the bottom edge.
///
/// For things the server does in the background: there is nothing to confirm, only
/// to say that it arrived.
struct HintStrip: View {
    let text: String
    let close: () -> Void

    var body: some View {
        VStack {
            Spacer(minLength: 0)
            Text(text)
                // Empty-state text in a panel: 13, not 14; 14 is on
                                // no ladder. It used to be 14.
                .font(.app(size: 13, weight: .medium))
                .foregroundStyle(Theme.font)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 18)
                .padding(.vertical, 12)
                // Fill without border, like every other button; see `ValuePill`.
                .background(Theme.area, in: Capsule())
                .padding(.bottom, 34)
                .padding(.horizontal, 24)
        }
        .allowsHitTesting(false)
        .transition(.opacity)
        .id(text)
        .task(id: text) {
            // For VoiceOver: the strip appears without focus, so announce it.
            #if os(iOS)
            AccessibilityNotification.Announcement(text).post()
            #endif
            // Longer texts take longer to read: 3 s, at most 6.
            try? await Task.sleep(for: .seconds(min(6, max(3, Double(text.count) / 18))))
            guard !Task.isCancelled else { return }
            close()
        }
    }
}


// MARK: - Empty and disturbed views

/// What to see when there is nothing to see.
///
/// Before, something like this hung directly below the header: a small system
/// icon, gray text, a gray pill, and below it two thirds black. That reads as a
/// crash, not as a hint. Here the block sits centered in the available space, the
/// icon stands in the same circular surface that otherwise carries surfaces, and
/// the text names names.
struct EmptyState: View {
    let symbol: String
    let headerLine: LocalizedStringKey
    let text: LocalizedStringKey
    /// `loads` lets the icon breathe, for "being tried right now".
    ///
    /// Here it said "instead of the icon a ring spins", while the implementation forty
    /// lines further down says: "No ring, not here either: the icon itself breathes."
    /// Two notes in the same type that contradict each other; the code breathes, so
    /// the second is right.
    var loads = false
    var primaryButton: (title: LocalizedStringKey, perform: () -> Void)?
    var quietButton: (title: LocalizedStringKey, perform: () -> Void)?

    var body: some View {
        // **The spacings are in the spec, not in feeling:** icon, 22, heading, 7, text,
        // 24, primary button, 16, quiet button. Before, everything went through a
        // `spacing: 16` plus two manual additions, and heading and text stood as far
        // apart as text and button, although the two above belong together.
        VStack(spacing: 0) {
            Spacer(minLength: 0)

            ZStack {
                Circle()
                    .fill(Theme.area)
                    .frame(width: Theme.emptyDisc, height: Theme.emptyDisc)
                // No ring, not here either: the icon itself breathes while it runs. A ring would
                // have said "wait"; the icon keeps saying what it is about.
                // `.light` no longer exists: three weights, and Regular is the lightest.
                // 44, not 30: "icon **or** emoji (44)", one size for both, otherwise they are two
                // empty states.
                Image(icon: symbol, size: Theme.emptySymbol)
                    .font(.app(size: Theme.emptySymbol))
                    .foregroundStyle(Theme.font)
                    // Limited to the opacity, the same trap as in `Ladefeld`: an endless loop via
                    // `value:` captures everything that changes on the view in the same pass.
                    // The breathing is dropped under Reduce Motion.
                    .animation(loads && !Theme.motionReduced
                               ? .easeInOut(duration: 0.9).repeatForever(autoreverses: true)
                               : Theme.reveal) {
                        $0.opacity(loads ? 0.45 : 1)
                    }
            }
            .padding(.bottom, 24)

            Text(headerLine)
                .padding(.bottom, 8)
                .growing(28, .bold)
                .tracking(Theme.lockSubpage)
                .foregroundStyle(Theme.font)
                .multilineTextAlignment(.center)

            Text(text)
                .growing(15)
                .foregroundStyle(Theme.fontQuiet)
                .lineSpacing(3)
                .multilineTextAlignment(.center)
                .frame(maxWidth: Theme.emptyTextWidth)
                .padding(.bottom, 24)

            // The primary button is otherwise as wide as the page. Here it stands centered
            // and only as wide as its text; a disturbance is not a form to fill out.
            //
            // **`stretches: false`, not `fixedSize` alone.** The stretching style has no inner
            // padding; squeezed, the white surface lay flush against the text, without margin
            // left and right ("Try again" didn't look like a button). Narrow, it brings its
            // 28 along, like Mac and TV.
            if let primaryButton {
                Button(primaryButton.title, action: primaryButton.perform)
                    .buttonStyle(PrimaryButtonStyle(stretches: false))
                    .fixedSize()
                    .padding(.bottom, 16)
            }
            if let quietButton {
                Button(quietButton.title, action: quietButton.perform)
                    .buttonStyle(Theme.PressButton())
                    .font(.app(size: 15, weight: .semibold))
                    // The quiet button carries the accent: it is the second action, and the accent
                    // marks it as one.
                    .foregroundStyle(Theme.accent)
                    // **44 tall**. It carried only 15 pt of text, so a good 20 pt of hit
                    // area, and on the home page this is "Switch server", the way out of an error
                    // state. The width stays at the text.
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
            }

            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(.horizontal, 34)
        // **The entry belongs in the component, not with the callers.**
        //
        // An empty state is rare and emotional: the server doesn't answer, or the
        // library is empty. That is exactly where the bit of budget for motion lies, and
        // until now it jumped hard into view. With the curve here, all call sites get it
        // and none can invent its own.
        //
        // The *timing* stays with the caller: a `.transition` only works if the insertion
        // itself is animated. That is the division SwiftUI prescribes: the how here, the
        // when there.
        .transition(.opacity.combined(with: .scale(scale: 0.97)))
    }
}




// MARK: - Placeholders instead of a spinner

/// A surface in the shape of what comes next.
///
/// Called `Ladefeld` and not `Placeholder`, because `Picture` already uses that
/// generic name for itself: two identical names in one file are not told apart by
/// anyone, the compiler least of all.
///
/// **Why no spinning ring.** A ring says "wait"; a placeholder says *what* is
/// coming and how much: the page already stands, it is just still empty. That is
/// the difference between "the app hangs" and "almost there", and it costs
/// nothing.
///
/// The pulsing runs via `.opacity` with `repeatForever`: Core Animation takes that
/// over and keeps computing on the render server without SwiftUI having to
/// rebuild anything per frame. A `TimelineView` per tile would be thirty clocks
/// for thirty placeholders.
struct LoadField: View {
    var corner: CGFloat = Theme.cornerTile
    @State private var bright = false

    var body: some View {
        RoundedRectangle(cornerRadius: corner, style: .continuous)
            .fill(Theme.area)
            // **The endless loop applies only to the opacity.** Before, `onAppear` started it
            // with `withAnimation(...repeatForever)`, and whoever had just come from sign-in
            // stood in the middle of the animated phase change (`RootView`,
            // `.animation(value: model.phase)`). Under iOS 18 the endless transaction took
            // the frames and margins of that transition along: the whole home page moved up
            // and down in a permanent loop (iOS 18.6 simulator: top margin 120 to 58, height
            // 654 to 640, content still). After a restart there was no transition, hence no
            // oscillation. The scoped `animation(_:body:)` cannot capture anything outside
            // its block.
            // Likewise: a placeholder that doesn't pulse is still a placeholder; permanent
            // pulsing against the setting is not.
            .animation(Theme.motionReduced ? nil
                       : .easeInOut(duration: 0.9).repeatForever(autoreverses: true)) {
                $0.opacity(bright ? 1 : 0.5)
            }
            // Set without a transaction, not in the transition: `task` runs after insertion,
            // not in its animation.
            .task { bright = true }
            // To speech output a placeholder is nothing; it should hear "Loading", and so the
            // frame says that.
            .accessibilityHidden(true)
    }
}


extension Theme {
    /// Dimming layer behind a sheet: token `surface.overlay` alpha (0.5).
    static let sheetScrimAlpha: Double = Double(SwiftlyDesignTokens.Palette.surfaceOverlay & 0xFF) / 255
}

extension View {
    /// A sheet from below. See ``Blattmodifikator``.
    ///
    /// **Always attach, never inside an `if opened`.** In an `if`, `opened` is already
    /// true when it is attached, the card sits at its place at once, and the slide-up
    /// doesn't happen.
    ///
    /// **This is the only bottom sheet of the app that sits flush with the screen's
    /// edge.** Apple's `.sheet` with a partial height floats on iOS 26 (margin all around,
    /// the page showing under it). Every sheet that is not full
    /// height comes through here, and the maintainers' Apple check fails on one that does not.
    func sheet<ContentBody: View>(opened: Binding<Bool>, dimmed: Bool = true, light: Color? = nil, lightTint: Color? = nil,
                             centeredOnMac: Bool = false,
                             @ViewBuilder content: @escaping () -> ContentBody) -> some View {
        modifier(SheetModifier(opened: opened, dimmed: dimmed, light: light, lightTint: lightTint, sheetContent: content))
    }
}


// Music's type steps from the old Style.swift (the Player's Style.swift has no steps).
extension Theme {
    /// Wide layout: a regular size class on a roomy screen (iPad, a phone's inner display).
    @MainActor static func isWide(_ sizeClass: UserInterfaceSizeClass?) -> Bool { sizeClass == .regular && roomy }
    static let bodyStep = TypeStep(size: 15, weight: .regular)
    static let smallStep = TypeStep(size: 12, weight: .regular)
    static let listTitleStep = TypeStep(size: 15, weight: .semibold)
    static let categoryLargeStep = TypeStep(size: 17, weight: .semibold)
    static let bodyLargeStep = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textBodyLargeSize), weight: TypeStep.weight(SwiftlyDesignTokens.Touch.textBodyLargeWeight))   // token body.large
    static let bodyLarge = bodyLargeStep.font
    static let captionDefaultStep = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textCaptionDefaultSize), weight: TypeStep.weight(SwiftlyDesignTokens.Touch.textCaptionDefaultWeight))   // token caption.default
    static let captionDefault = captionDefaultStep.font
    static let labelControlStep = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textLabelControlSize), weight: TypeStep.weight(SwiftlyDesignTokens.Touch.textLabelControlWeight))   // token label.control
    static let labelControl = labelControlStep.font
    static let labelPillStep = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textLabelPillSize), weight: TypeStep.weight(SwiftlyDesignTokens.Touch.textLabelPillWeight))   // token label.pill
    static let labelPill = labelPillStep.font
    static let labelBannerStep = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textLabelBannerSize), weight: TypeStep.weight(SwiftlyDesignTokens.Touch.textLabelBannerWeight))   // token label.banner
    static let labelBanner = labelBannerStep.font
    static let glyphBadge = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphBadgeSize), weight: .regular).font   // token glyph.badge
    static let glyphInline = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphInlineSize), weight: .regular).font   // token glyph.inline
    static let glyphRow = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphRowSize), weight: .regular).font   // token glyph.row
    static let glyphControlSmall = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphControlSmallSize), weight: .regular).font   // token glyph.controlsmall
    static let glyphControl = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphControlSize), weight: .regular).font   // token glyph.control
    static let glyphBar = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphBarSize), weight: .regular).font   // token glyph.bar
    static let glyphTile = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphTileSize), weight: .regular).font   // token glyph.tile
    static let glyphAction = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphActionSize), weight: .regular).font   // token glyph.action
    static let glyphEmpty = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphEmptySize), weight: .regular).font   // token glyph.empty
    static let glyphHero = TypeStep(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphHeroSize), weight: .regular).font   // token glyph.hero
}

struct TypeStep {
    let size: CGFloat
    let weight: Font.Weight

    var font: Font { .app(size: size, weight: weight) }

    /// Weight number from `tokens.json` to a SwiftUI weight.
    static func weight(_ number: Int) -> Font.Weight {
        switch number {
        case ..<350: .light
        case ..<450: .regular
        case ..<550: .medium
        case ..<650: .semibold
        case ..<750: .bold
        default: .heavy
        }
    }
}

extension View {
    /// Like `.font(step.font)`, except the size follows the system setting (`Theme.bodyLargeStep`).
    func growing(_ step: TypeStep) -> some View {
        modifier(Growing(size: step.size, weight: step.weight))
    }
}

#if canImport(UIKit)
/// Blurred background that fades out softly downward.
///
/// **The mask must live in UIKit, not in SwiftUI.** A `UIVisualEffectView` blurs
/// what is *behind* it in the layer hierarchy. SwiftUI's `.mask` moves it into a
/// separate drawing layer, where there is no background any more, and only the
/// material's own color remains. That is exactly what was visible before: a gray
/// strip, but never blur.
///
/// As `layer.mask` on the same view the background is kept.
struct Blur: UIViewRepresentable {
    /// The thinnest material; any thicker one visibly brightens.
    ///
    /// It gets dark not through the choice of material but through the base tone on
    /// top. All materials carry a light layer, the thicker the more. `.dark` would be
    /// dark by itself, but has been deprecated since iOS 13 and does not draw at all
    /// with a layer mask.
    var style: UIBlurEffect.Style = .systemUltraThinMaterialDark
    /// Fraction of the height up to which the blur is at full strength. Below that it
    /// fades out. `nil` means: over the whole area, without a gradient.
    var fullUntil: CGFloat? = nil
    /// 0 to 1. Controlled via the **mask**, not via `.opacity`; the latter moves the
    /// view into a separate drawing layer, and then it has no background left to blur.
    var strength: Double = 1
    /// The blur is full at the **bottom** and fades upward (the bottom bar), instead of full at the top.
    var flipped = false

    final class HostView: UIVisualEffectView {
        let history = CAGradientLayer()
        var appliedStyle: UIBlurEffect.Style?

        override func layoutSubviews() {
            super.layoutSubviews()
            // Without this the mask stays at size zero and the whole view is invisible.
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            history.frame = bounds
            CATransaction.commit()
        }
    }

    func makeUIView(context: Context) -> HostView {
        let viewRef = HostView(effect: UIBlurEffect(style: style))
        viewRef.isUserInteractionEnabled = false
        viewRef.history.startPoint = CGPoint(x: 0.5, y: 0)
        viewRef.history.endPoint = CGPoint(x: 0.5, y: 1)
        viewRef.appliedStyle = style
        // **The mask is installed once and never removed.** It used to be added and dropped
        // at `strength == 1` (no-gradient branch), which re-creates the blur's offscreen
        // pass at that threshold: one visible frame of flash while scrolling a little up and
        // down near the top.
        viewRef.layer.mask = viewRef.history
        assign(viewRef)
        return viewRef
    }

    func updateUIView(_ viewRef: HostView, context: Context) { assign(viewRef) }

    private func assign(_ viewRef: HostView) {
        // **Only when the style really changed.** Assigning `effect` on a
        // `UIVisualEffectView` rebuilds the effect (and animates inside a running SwiftUI
        // transaction); `updateUIView` runs on every scroll tick, so it flickered on every
        // tick. The style is constant in practice.
        if viewRef.appliedStyle != style {
            viewRef.effect = UIBlurEffect(style: style)
            viewRef.appliedStyle = style
        }
        let a = CGFloat(min(max(strength, 0), 1))
        viewRef.history.startPoint = CGPoint(x: 0.5, y: flipped ? 1 : 0)
        viewRef.history.endPoint = CGPoint(x: 0.5, y: flipped ? 0 : 1)
        // **No implicit animations**: every layer property change on a mask layer is
        // animated by Core Animation over 0.25 s unless switched off, and that fights the
        // scroll tick that sets the next value.
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        guard let fullUntil else {
            viewRef.history.colors = [UIColor.black.withAlphaComponent(a).cgColor,
                                      UIColor.black.withAlphaComponent(a).cgColor]
            viewRef.history.locations = [0, 1]
            return
        }
        viewRef.history.colors = [UIColor.black.withAlphaComponent(a).cgColor,
                                  UIColor.black.withAlphaComponent(a).cgColor,
                                  UIColor.black.withAlphaComponent(a * 0.45).cgColor,
                                  UIColor.clear.cgColor]
        viewRef.history.locations = [0, NSNumber(value: Double(fullUntil)),
                                     NSNumber(value: Double((fullUntil + 1) / 2)), 1]
    }
}
#endif
