import SwiftlyDesign
import Foundation
import JellyfinKit
import Observation
import SwiftUI
import Synchronization
#if SWIFTLY_MUSIC
#if canImport(SwiftlyMusicCore)
import SwiftlyMusicCore
#endif
#else
import class SwiftlyCore.LookModel
import enum SwiftlyCore.LookKeep
import struct SwiftlyCore.LookSelectionInfo
#endif
#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

/// **The look the app draws with: the stored choice, the one being tried on, or for
/// someone who does not support: the original.**
///
/// `Theme.accent` and its tones read from here, so the 160 places that use the accent
/// follow a look without being touched: SwiftUI notes the read while it builds a body and
/// draws again when the look changes.
///
/// **Observable by hand, not with the macro.** `Theme` is read from everywhere, also from
/// code that is not on the main actor (image tone, UIKit layers). A main-actor store would
/// make every one of those reads a compile error. So the state sits behind a lock and the
/// observation calls are made here directly; reads are safe from any thread, and views
/// still update.
///
/// Included in all three Apple targets, like `Colors.swift`.
final class LookStore: Observable, Sendable {
    static let shared = LookStore()

    /// What every read needs, copied from the core after each change so the hot reads (`Theme`
    /// asks from any thread) are one lock and no call into Rust.
    private struct Mirror: Sendable {
        var shown: LookSelection
        var saved: LookSelection
        var isPreviewing: Bool
        var owned: Set<String>
        var isSupporter: Bool
        var effectsOn: Bool
    }

    /// The rules of what shows and what is stored live in the core (`LookModel`, with its
    /// tests, over the old UserDefaults keys); this class keeps the mirror and tells SwiftUI.
    private let model: LookModel
    private let state: Mutex<Mirror>
    private let registrar = ObservationRegistrar()

    private init() {
        // `AppCore` is main-actor; the first read can come from anywhere.
        model = Thread.isMainThread
            ? MainActor.assumeIsolated { AppCore.shared.raw.lookModel() }
            : DispatchQueue.main.sync { MainActor.assumeIsolated { AppCore.shared.raw.lookModel() } }
        state = Mutex(Self.mirror(of: model))
    }

    /// For tests: a store over its own model.
    init(model: LookModel) {
        self.model = model
        state = Mutex(Self.mirror(of: model))
    }

    private static func mirror(of model: LookModel) -> Mirror {
        Mirror(shown: LookSelection(model.selection()), saved: LookSelection(model.saved()),
               isPreviewing: model.isPreviewing(), owned: Set(model.owned()),
               isSupporter: model.isSupporter(), effectsOn: model.effectsOn())
    }

    // MARK: Reading

    /// What the app shows right now.
    var selection: LookSelection {
        registrar.access(self, keyPath: \.selection)
        return state.withLock { $0.shown }
    }

    /// What is stored, whatever is being tried on.
    var saved: LookSelection {
        registrar.access(self, keyPath: \.selection)
        return state.withLock { $0.saved }
    }

    var isPreviewing: Bool {
        registrar.access(self, keyPath: \.selection)
        return state.withLock { $0.isPreviewing }
    }

    var palette: LookPalette { selection.palette }

    /// The gifts picked up.
    var owned: Set<String> {
        registrar.access(self, keyPath: \.selection)
        return state.withLock { $0.owned }
    }

    var ownsLook: Bool { !owned.isEmpty }

    var isSupporter: Bool {
        registrar.access(self, keyPath: \.selection)
        return state.withLock { $0.isSupporter }
    }

    /// "Bats and details" of a seasonal look.
    var effectsOn: Bool {
        get {
            registrar.access(self, keyPath: \.effectsOn)
            return state.withLock { $0.effectsOn }
        }
        set {
            registrar.withMutation(of: self, keyPath: \.effectsOn) {
                try? model.setEffectsOn(on: newValue)
                state.withLock { $0.effectsOn = model.effectsOn() }
            }
        }
    }

    /// The looks this person can pick from right now: the original, gifts picked up or
    /// in their window (supporter looks are not part of this list).
    func freeLooks(now: Date = LookClock.now) -> [Look] {
        model.freeLooks(now: now.timeIntervalSince1970, utcOffset: Self.offset(at: now)).map(Look.with(id:))
    }

    /// **A season is over: back to the look worn before it** (or the original), quietly, once at
    /// launch. The core decides (`LookModel.endSeason`); the icon follows through `LookIcon.restore()`.
    func endSeasonIfOver(now: Date = LookClock.now) {
        let switched = change { (try? $0.endSeason(now: now.timeIntervalSince1970, utcOffset: Self.offset(at: now))) ?? false }
        if switched { AppLog.writeOut("[Looks] Saison vorbei, zurück auf \(saved.look.id)") }
    }

    /// **Every look the picker shows**, the locked ones too: the original, gifts in their
    /// window or picked up, and the supporter looks.
    func pickerLooks(now: Date = LookClock.now) -> [Look] {
        model.pickerLooks(now: now.timeIntervalSince1970, utcOffset: Self.offset(at: now)).map(Look.with(id:))
    }

    /// The core's look state, for the gift flow's evaluation (`GiftFlow`).
    var core: LookModel { model }

    static func offset(at date: Date) -> Int64 {
        Int64(Calendar.current.timeZone.secondsFromGMT(for: date))
    }

    /// Whether this person may wear the selection (otherwise it can only be previewed).
    func mayWear(_ selection: LookSelection) -> Bool {
        registrar.access(self, keyPath: \.selection)
        return model.mayWear(selection: LookSelectionInfo(selection))
    }

    // MARK: Changing

    /// From the support state: only supporters wear a stored look.
    func setSupporter(_ supporter: Bool) {
        change { try? $0.setSupporter(supporter: supporter) }
    }

    /// Opens a preview.
    func beginPreview() { change { try? $0.beginPreview() } }

    /// One change inside the preview. Nothing is stored.
    func tryOn(_ selection: LookSelection) { change { try? $0.tryOn(selection: LookSelectionInfo(selection)) } }

    /// Closes the preview without storing anything.
    func endPreview() { change { try? $0.endPreview() } }

    /// "Keep": stored for a supporter, a wish for everyone else.
    func keep() -> LookTryOn.KeepResult {
        switch change({ try? $0.keep() }) {
        case .kept: .kept
        case .needsSupport: .needsSupport
        case .nothing, nil: .nothing
        }
    }

    func supportSheetClosed() { change { try? $0.supportSheetClosed() } }

    /// A purchase went through; returns the look stored with it.
    func purchaseCompleted() -> LookSelection? {
        change { try? $0.purchaseCompleted() }.flatMap { $0 }.map(LookSelection.init)
    }

    /// A supporter picks a look outside the preview (Settings → Appearance).
    @discardableResult
    func choose(_ selection: LookSelection) -> Bool {
        change { try? $0.choose(selection: LookSelectionInfo(selection)) } ?? false
    }

    /// "Grab it": the gift is picked up for good and worn right away.
    @discardableResult
    func claim(_ look: Look) -> LookSelection? {
        change { try? $0.claim(lookId: look.id) }.flatMap { $0 }.map(LookSelection.init)
    }

    /// Back to a fresh install: the original, no gifts, no offers, effects on.
    func reset() { change { try? $0.reset() } }

    @discardableResult
    private func change<Result>(_ body: (LookModel) -> Result) -> Result {
        let before = state.withLock { ($0.saved, $0.owned) }
        let result = registrar.withMutation(of: self, keyPath: \.selection) {
            let result = body(model)
            state.withLock { $0 = Self.mirror(of: model) }
            return result
        }
        #if !SWIFTLY_MUSIC
        if state.withLock({ ($0.saved, $0.owned) }) != before, self === LookStore.shared {
            Task { @MainActor in SupportModel.shared.passOn() }
        }
        #endif
        return result
    }
}

extension LookSelection {
    init(_ info: LookSelectionInfo) {
        self.init(lookID: info.lookId, accentID: info.accentId,
                  glow: info.glow.flatMap(LookGlow.init(rawValue:)), usesLookIcon: info.usesLookIcon)
    }
}

extension LookSelectionInfo {
    init(_ selection: LookSelection) {
        self.init(lookId: selection.lookID, accentId: selection.accentID,
                  glow: selection.glow?.rawValue, usesLookIcon: selection.usesLookIcon)
    }
}

// MARK: - Colors

extension LookColor {
    // lint-components: allow data colour of the look record, no token
    var color: Color { Color(red: red, green: green, blue: blue) }
}

extension LookAccent {
    /// The original tones come from `Theme`'s own constants, so a non-supporter's app is
    /// the same to the last bit, not just to the eye.
    var mainColor: Color { self == .teal ? Theme.originalAccent : main.color }
    var lightColor: Color { self == .teal ? Theme.originalAccentLight : light.color }
    var quietColor: Color { self == .teal ? Theme.originalAccentQuiet : quiet.color }
    var onColor: Color { self == .teal ? Theme.originalOnAccent : on.color }
    /// The app's warning unless this accent brings its own (an orange accent).
    var warningColor: Color { warning?.color ?? Theme.originalWarning }
}

extension LookPalette {
    /// The play mark of the wordmark. The original is the flat `Mark.markAccent`.
    var logoStyle: AnyShapeStyle {
        let colors = logoGradient.map(\.color)
        guard colors.count > 1 else {
            return look == .original ? AnyShapeStyle(Mark.markAccent) : AnyShapeStyle(colors.first ?? Mark.markAccent)
        }
        return AnyShapeStyle(LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing))
    }
}

extension Look {
    /// The name in the app's language. A `switch` and not the stored key, so the catalog
    /// check finds every name.
    var name: String {
        switch id {
        case Look.neonNight.id: String(localized: "Neon")
        case Look.winter.id: String(localized: "Winter")
        case Look.halloween.id: String(localized: "Halloween")
        case Look.sunset.id: String(localized: "Abendrot")
        case Look.aurora.id: String(localized: "Polarlicht")
        case Look.ice.id: String(localized: "Mondlicht")
        case Look.ember.id: String(localized: "Kino")
        case Look.gold.id: String(localized: "Gold")
        case Look.emerald.id: String(localized: "Smaragd")
        case Look.silver.id: String(localized: "Silber")
        default: String(localized: "Original")
        }
    }

    /// The tile of the look in the pickers. Alternate app icons cannot be loaded as images,
    /// hence a copy of each as an image set.
    var tileName: String {
        switch id {
        case Look.neonNight.id: "LookIcon-NeonNight"
        case Look.winter.id: "LookIcon-Winter"
        case Look.halloween.id: "LookIcon-Halloween"
        case Look.sunset.id: "LookIcon-Sunset"
        case Look.aurora.id: "LookIcon-Aurora"
        case Look.ice.id: "LookIcon-Ice"
        case Look.ember.id: "LookIcon-Ember"
        case Look.gold.id: "LookIcon-Gold"
        case Look.emerald.id: "LookIcon-Emerald"
        case Look.silver.id: "LookIcon-Silver"
        default: "LookIcon-Original"
        }
    }
}

// MARK: - Glow

/// **The look's glow: one tone at the top of the screen**, the same on every main page and
/// the profile.
///
/// A plain elliptical gradient, drawn once: no real-time blur, no mask, no material. At
/// "soft" it starts at 20 percent at the top edge of the screen and is gone at about a
/// quarter of the screen height. Nothing at all when the glow is off, which is the
/// original look's default: someone who never picked a look sees today's page.
///
/// **Anchored to the screen, not clipped.** It reads where its own frame sits on screen and
/// moves up by that much, so it always starts behind the status bar and the Dynamic Island,
/// also when the view it hangs on starts lower (the results under the search field). It
/// draws outside its frame on purpose; there is no edge where a frame ends.
struct LookGlowLayer: View {
    /// How far the page has scrolled; the glow goes up with the content.
    var scrolled: CGFloat = 0
    /// The strength; `nil` is the active look's own.
    var glow: LookGlow?
    /// `false`: measured from this view's own top instead of the screen's (the support
    /// sheet, which moves as a whole).
    var anchoredToScreen = true
    /// The page's first picture. Where the look has no glow of its own (the original look, everyone who is not a
    /// supporter), the glow takes its colour from this picture, with the same shape but weaker
    /// (`backdrop.glow-content-strength`). `nil`: no glow then.
    var image: URL?
    /// The page has failed: the glow takes the error colour (`glow.error`) and fades over from the look's or the image's.
    var error = false

    var body: some View {
        ZStack {
            normal.opacity(error ? 0 : 1)
            if error { SwiftlyPageBackdrop(.error, scrolled: scrolled) }
        }
        // Slow fade only into the error colour; back out it is the standard motion.
        .animation(Theme.motionReduced ? Theme.fadeReduced
                   : error ? SwiftlyMotion.crossfade : SwiftlyMotion.standard,
                   value: error)
    }

    @ViewBuilder private var normal: some View {
        let palette = LookStore.shared.palette
        if (glow ?? palette.glow) == .none {
            // "Aus": no glow at all.
            EmptyView()
        } else if (glow ?? palette.glow).opacity <= 0 {
            if let image {
                ContentGlow(image: image, scrolled: scrolled, anchoredToScreen: anchoredToScreen)
            }
        } else {
            lookGlow(palette)
        }
    }

    private func lookGlow(_ palette: LookPalette) -> some View {
        // The drawing (stops, reach, radii) is the page backdrop part's, in `.home` / `.support` mode.
        SwiftlyPageBackdrop(anchoredToScreen ? .home : .support, scrolled: scrolled,
                            glow: SwiftlyBackdropGlow(tone: palette.glowColor.color, tint: palette.glowTint?.color,
                                                      strength: (glow ?? palette.glow).opacity))
    }
}

/// The glow of a page without a look of its own: the page's first picture gives the colour; it fades in when the
/// tones arrive (at once when they are known already), the same soft reveal as the detail pages' colour.
private struct ContentGlow: View {
    let image: URL
    let scrolled: CGFloat
    let anchoredToScreen: Bool
    @State private var tones: [Double]

    init(image: URL, scrolled: CGFloat, anchoredToScreen: Bool) {
        self.image = image
        self.scrolled = scrolled
        self.anchoredToScreen = anchoredToScreen
        _tones = State(initialValue: ImageTone.shared.remembered(for: image) ?? [])
    }

    var body: some View {
        SwiftlyPageBackdrop(anchoredToScreen ? .home : .support, scrolled: scrolled,
                            glow: SwiftlyBackdropGlow(tone: ImageTone.glowTone(tones),
                                                      strength: tones.isEmpty ? 0 : SwiftlyTokens.Glow.content))
            .animation(Theme.motionReduced ? Theme.fadeReduced : SwiftlyMotion.crossfade,
                       value: tones)
            .task(id: image) {
                if let known = ImageTone.shared.remembered(for: image) { tones = known; return }
                let new = await ImageTone.shared.tones(for: image)
                if !Task.isCancelled { tones = new }
            }
    }
}

/// The picture the Start page last took its top glow from. Search glows in Start's colour until a hit brings a picture of
/// its own, instead of staying black.
@MainActor enum StartGlow {
    static var image: URL?
}

extension View {
    /// **The look's glow behind a scroll view, going up with its content.** One modifier
    /// for every main page and the profile, so all of them glow the same way. Hang it on
    /// the `ScrollView`; nothing changes for the original look.
    func lookGlow(image: URL? = nil, error: Bool = false) -> some View {
        modifier(LookGlowScroll(image: image, error: error))
    }
}

private struct LookGlowScroll: ViewModifier {
    let image: URL?
    let error: Bool
    /// Only the first 300 pt count: by then the glow is gone, and further scrolling does
    /// not touch this view again.
    @State private var scrolled: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: CGFloat.self) { geometry in
                min(max(geometry.contentOffset.y + geometry.contentInsets.top, 0), 300).rounded()
            } action: { _, new in
                if new != scrolled { scrolled = new }
            }
            .background(alignment: .top) {
                LookGlowLayer(scrolled: scrolled, image: image, error: error)
            }
    }
}

// MARK: - App icon

/// **The app icon of a look.** iPhone and iPad switch the alternate icon (the system asks
/// nothing for it, but shows a short notice); the Mac changes the Dock icon while the app
/// runs, since it has no alternate icons. Apple TV keeps its icon.
enum LookIcon {
    /// The icon always follows the look; without one of its own the regular icon comes back,
    /// also from an alternate icon an older version had set and this one no longer has.
    @MainActor static func apply(_ name: String?) async {
        #if os(iOS)
        let app = UIApplication.shared
        guard app.supportsAlternateIcons else { return }
        guard app.alternateIconName != name else { return }
        do {
            try await app.setAlternateIconName(name)
        } catch {
            AppLog.writeOut("[Looks] Icon nicht gewechselt: \(error)")
        }
        #elseif os(macOS) && !SWIFTLY_MUSIC   // the Dock icon looks at the Player's supporter state; Music has none
        // `nil` brings back the bundle's icon.
        //
        // **After the look's motion.** Setting the Dock icon decodes an image and talks to
        // the Dock on the main thread; called right from "Use" it landed in the middle of
        // the recolour and the closing panel. A newer call wins over one still waiting.
        dockTurn += 1
        let turn = dockTurn
        try? await Task.sleep(for: .seconds(0.45))
        guard turn == dockTurn else { return }
        NSApp.applicationIconImage = name.flatMap { NSImage(named: $0.replacingOccurrences(of: "AppIcon-", with: "DockIcon-")) }
        #endif
    }

    /// At launch: the Dock icon is not stored by the system, and on iPhone a gift's icon
    /// whose look is no longer worn goes back.
    @MainActor static func restore() async {
        await apply(LookStore.shared.palette.iconName)
    }

    #if os(macOS)
    @MainActor private static var dockTurn = 0
    #endif
}

// MARK: - Clock

/// **The date the seasonal looks ask.** The device clock; for a free gift that is enough.
///
/// Debug builds take a stand-in day from the launch arguments, to see the season outside
/// it, and can start from before the gift:
///
/// xcrun simctl launch <device> de.paulherter.swiftly -lookDate 2026-10-26 -lookReset
enum LookClock {
    static func giftNote(for look: Look, permanent: Text) -> Text {
        guard let season = look.availability else { return permanent }
        return seasonNote(for: season)
    }

    static func seasonNote(for season: LookSeason) -> Text {
        Text("Gilt bis \(season.lastDay(now: now)).")
    }

    static var now: Date {
        #if DEBUG
        if let stand = standIn { return stand }
        if seasonOverride {
            return Calendar.current.date(from: DateComponents(year: 2026, month: 10, day: 26, hour: 12)) ?? .now
        }
        #endif
        if testBuild, winterOverride {
            let year = Calendar.current.component(.year, from: .now)
            return Calendar.current.date(from: DateComponents(year: year, month: 12, day: 24, hour: 12)) ?? .now
        }
        return .now
    }

    /// **A build installed straight onto a device** (Xcode, `to-iphone.sh`): it carries its provisioning
    /// profile. App Store and TestFlight builds do not, so the test rows below never reach other people.
    /// Debug builds (simulator tests) count too; they are never shipped.
    static let testBuild: Bool = {
        #if DEBUG
        return true
        #else
        return Bundle.main.path(forResource: "embedded", ofType: "mobileprovision") != nil
        #endif
    }()

    /// Settings → Darstellung → Looks: "Winter jetzt" (test builds only). The clock of the looks stands on
    /// 24 December, so Winter, its gift and its snow can be judged before the 20th.
    static var winterOverride: Bool {
        get { testBuild && UserDefaults.standard.bool(forKey: "look.test.winter") }
        set { UserDefaults.standard.set(newValue, forKey: "look.test.winter") }
    }

    #if DEBUG
    /// Settings → Swiftly → Preview: "Halloween season now", for the device.
    static var seasonOverride: Bool {
        get { UserDefaults.standard.bool(forKey: "look.debug.season") }
        set { UserDefaults.standard.set(newValue, forKey: "look.debug.season") }
    }

    private static let standIn: Date? = {
        let arguments = ProcessInfo.processInfo.arguments
        guard let index = arguments.firstIndex(of: "-lookDate"), index + 1 < arguments.count else { return nil }
        let parser = DateFormatter()
        parser.dateFormat = "yyyy-MM-dd"
        parser.timeZone = .current
        guard let day = parser.date(from: arguments[index + 1]) else { return nil }
        // Noon of that day, at the current time would cross midnight in some zones.
        return Calendar.current.date(byAdding: .hour, value: 12, to: day)
    }()
    #endif
}

/// **The light at the top of a card**: one tone, and under it, only if there is one, a faint
/// second tone (about a third of the strength) that reaches a little further and sits to
/// one side, so the glow shifts softly from one color to the other like the app icon.
// lint-components: allow glow layer handed to the package sheet as `light`, not a part
struct CardLight: View {
    let tone: Color
    var tint: Color?

    var body: some View {
        ZStack(alignment: .top) {
            if let tint {
                EllipticalGradient(stops: [
                    .init(color: tint.opacity(0.11), location: 0),
                    .init(color: tint.opacity(0.05), location: 0.5),
                    .init(color: tint.opacity(0), location: 1),
                ], center: .topTrailing, startRadiusFraction: 0, endRadiusFraction: 0.6)
            }
            EllipticalGradient(stops: [
                .init(color: tone.opacity(0.30), location: 0),
                .init(color: tone.opacity(0.12), location: 0.45),
                .init(color: tone.opacity(0.03), location: 0.75),
                .init(color: tone.opacity(0), location: 1),
            ], center: .top, startRadiusFraction: 0, endRadiusFraction: 0.5)
        }
        .frame(height: 260)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
