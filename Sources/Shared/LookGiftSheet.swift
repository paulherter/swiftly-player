import JellyfinKit
import class SwiftlyCore.GiftFlowModel
import struct SwiftlyCore.GiftEvalInput
import func SwiftlyCore.giftClaimMs
import func SwiftlyCore.lookSeasonActive
import SwiftUI
import SwiftlyDesign
#if os(iOS)
import UIKit
#endif

// **The Halloween gift, and the looks sheet everyone can use** (design "Halloween look",
// version 2, boards G1 to G3).
//
// One system sheet goes through the steps: the offer ("A look for you"), picking it up (the
// icon springs to the middle, the app turns orange under it), and the looks sheet with the
// original and the gift. The same looks sheet opens from the profile and from Settings →
// Appearance. Also "What's new" after an update lives in this sheet, so there is only ever
// one sheet from below.
//
// **One looks panel for everything** (profile "Change", "Try a look", Settings): the real
// home page under it, a row with every look. Looks this person may not wear (supporter
// looks) show greyed; a tap previews them, nothing is stored, and only a debug build offers
// the purchase.
//
// Included in the iPhone/iPad, Mac and Apple TV targets (on TV: the flow and the tile only).

/// **Where the gift sheet stands, for the whole app**, and the one rule that keeps big
/// asks apart: at most one per session (the gift, What's New, the support sheet, the rating
/// prompt, the Discord hint).
@MainActor
@Observable
final class GiftFlow {
    static let shared = GiftFlow()

    enum Stage: Equatable {
        case whatsNew(WhatsNewPage)
        case offer(Look)
        /// "Grab it" was pressed: the short animation before the looks sheet.
        case claiming(Look)
        /// The looks sheet; `fromGift`: the icon lands in its row.
        case choosing(fromGift: Bool)
    }

    /// The sheet is open on this step; `nil`: closed. A copy of the core's flow for the views
    /// (`sync`); every change goes through the core, which holds the rules and the steps.
    private(set) var stage: Stage?
    /// The looks panel is up, over the real home page: nothing on the page reacts to a tap.
    var looksOpen: Bool {
        if case .choosing = stage { return true }
        return false
    }
    /// One big ask showed this session (a copy of the core's flow).
    private(set) var bigAskShown = false
    /// Since when the loaded home page is on screen; `nil` while it is not.
    private(set) var homeSince: Date?
    /// How many pages lie above Start (the profile, the settings, a detail page); `MainView` reports it.
    /// The gift sheet and "What's new" come only while this is zero: the page the person opened stays theirs.
    private(set) var pagesAboveStart = 0
    /// Counts "go to the home page, and close whatever lies above it"; `MainView` steps
    /// there on every change. The profile slides away to the right as it does on "back".
    private(set) var homeRequests = 0

    /// The rules of the offer and the steps of the sheet, shared with every app
    /// (`swiftly-support`, `gift_flow.rs`): when What's New or the gift comes, once per
    /// season, the pick-up and the looks panel. This class keeps the clock, the sleeping,
    /// the stored "version seen" and the drawing.
    private let core = GiftFlowModel()

    private init() {}

    var presented: Bool {
        get { stage != nil }
        set { if !newValue { close() } }
    }

    /// Takes over what the core's flow says now.
    private func sync(page: WhatsNewPage? = nil) {
        bigAskShown = core.bigAskShown()
        guard let info = core.stage() else {
            if stage != nil { stage = nil }
            return
        }
        let next: Stage
        switch info {
        case .whatsNew:
            var shown = page
            if shown == nil, case let .whatsNew(current) = stage { shown = current }
            guard let shown else {
                _ = core.dismiss()
                stage = nil
                return
            }
            next = .whatsNew(shown)
        case let .offer(lookId): next = .offer(Look.with(id: lookId))
        case let .claiming(lookId): next = .claiming(Look.with(id: lookId))
        case let .choosing(fromGift): next = .choosing(fromGift: fromGift)
        }
        if stage != next { stage = next }
    }

    // MARK: Asks

    /// Another big ask showed (support sheet, rating, Discord hint): the gift waits.
    func noteBigAsk() {
        core.noteBigAsk()
        sync()
    }

    /// The home page has its rows, or went away.
    func homeVisible(_ visible: Bool) {
        if visible {
            if homeSince == nil { homeSince = .now }
        } else {
            homeSince = nil
        }
    }

    /// The depth of the Start stack changed (`MainView`). Back on a bare Start, the presenters ask again (`blocked` changes).
    func startDepth(_ depth: Int) {
        if pagesAboveStart != depth { pagesAboveStart = depth }
    }

    /// **Called a moment after the home page came up.** Shows What's New after an update,
    /// else the gift once in its window. Nothing during playback, nothing on top of another
    /// sheet, nothing when the session already asked. The core decides; this passes in the
    /// clock, what the app is doing, and the version file.
    func evaluate(model: AppModel) {
        guard let homeSince else { return }
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        let defaults = UserDefaults.standard
        let now = LookClock.now
        let result = core.evaluate(
            looks: LookStore.shared.core,
            input: GiftEvalInput(
                now: now.timeIntervalSince1970, utcOffset: LookStore.offset(at: now),
                homeReady: model.phase == .ready,
                blocked: model.playerOpen || model.ratingDue || model.discordHintDue
                    || SupportModel.shared.presented || pagesAboveStart > 0,
                secondsOnHome: Date.now.timeIntervalSince(homeSince),
                lastSeen: defaults.string(forKey: WhatsNew.lastSeenKey),
                usedBefore: SupportModel.shared.usedBeforeThisLaunch,
                current: version, entryJson: WhatsNewPage.bundledJson(for: version)))
        #if DEBUG
        AppLog.writeOut("[Geschenk] Prüfung: \(result.outcome), Startseite \(model.phase == .ready), gesperrt Player \(model.playerOpen) Bewertung \(model.ratingDue) Discord \(model.discordHintDue) Unterstützen \(SupportModel.shared.presented) Seiten über Start \(pagesAboveStart), schon gefragt \(core.bigAskShown())")
        #endif
        if result.markSeen { defaults.set(version, forKey: WhatsNew.lastSeenKey) }
        if case .whatsNew = result.outcome {
            sync(page: WhatsNewPage.bundled(for: version))
        } else {
            sync()
        }
    }

    /// Whether a sheet with this gift may still offer it (in the window, not owned).
    func giftDue(_ look: Look, store: LookStore = .shared) -> Bool {
        let now = LookClock.now
        return !store.owned.contains(look.id)
            && lookSeasonActive(lookId: look.id, now: now.timeIntervalSince1970,
                                utcOffset: LookStore.offset(at: now))
    }

    /// Shows a step (a tap that opens the sheet, a debug entry); it counts as the session's ask.
    func show(_ stage: Stage) {
        switch stage {
        case let .whatsNew(entry):
            core.show(stage: .whatsNew(giftLookId: entry.giftLook?.id))
            sync(page: entry)
        case let .offer(look):
            core.show(stage: .offer(lookId: look.id))
            sync()
        case let .claiming(look):
            core.show(stage: .claiming(lookId: look.id))
            sync()
        case let .choosing(fromGift):
            core.show(stage: .choosing(fromGift: fromGift))
            sync()
        }
    }

    // MARK: Actions

    /// The looks sheet over the page that is showing (from What's New, from the home page).
    func openLooks() {
        core.openLooks()
        sync()
    }

    /// **The looks sheet from a page deeper in the app** (profile, settings): that page
    /// slides away to the right, the home page shows, and the sheet comes up over it, so
    /// closing the sheet leaves the person on the home page. One movement after the
    /// other, never two at once (`Motion.pageBeforeSheet`).
    func goHome() { homeRequests += 1 }

    func openLooksOnHome(trying look: Look? = nil) {
        goHome()
        Task {
            try? await Task.sleep(for: .seconds(Theme.motionReduced ? 0 : Motion.pageBeforeSheet))
            openLooks()
            // A look that may not be worn: the panel opens with it as a preview.
            if let look {
                let store = LookStore.shared
                let next = store.saved.switching(to: look)
                guard !store.mayWear(next) else { return }
                var shown = next
                if shown.glow == nil || shown.glow == .off { shown.glow = .soft }
                Motion.recolor {
                    store.beginPreview()
                    store.tryOn(shown)
                }
            }
        }
    }

    /// "Grab it": picked up for good the moment it is pressed; the app turns to the look
    /// while the icon springs to the middle, then the looks sheet comes.
    func grab(_ look: Look) {
        let reduced = Theme.motionReduced
        // A second tap while the icon is on its way must not claim again (the core says so).
        guard let id = core.grab(lookId: look.id, reduceMotion: reduced) else { return }
        #if os(iOS)
        Theme.jerk(.lightweight)
        #endif
        withAnimation(Motion.change) {
            _ = LookStore.shared.claim(Look.with(id: id))
            sync()
        }
        // The icon follows when the looks sheet closes: the system's notice about a new
        // icon would land in the middle of the animation.
        guard !reduced else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(giftClaimMs()))
            guard stage == .claiming(look) else { return }
            land()
            #if os(iOS)
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            #endif
        }
    }

    /// The pick-up animation ended, or a tap on it: the looks sheet.
    func land() {
        withAnimation(Motion.land) {
            core.land()
            sync()
        }
    }

    /// "Use" in the looks sheet.
    func use(_ selection: LookSelection) {
        let store = LookStore.shared
        if selection != store.saved {
            Motion.recolor { _ = store.choose(selection) }
        }
        close()
    }

    func close() {
        // Pulled down or X on the looks sheet: the icon follows what is worn, as on "Use".
        // A look only previewed (not allowed) goes back first.
        if core.dismiss() {
            // **The stage goes first, then the preview ends.** The other way round there was a moment with the panel still
            // open and no preview any more, and the looks panel came up for it: the preview ends in a transaction of its own, which SwiftUI works off
            // before the stage's change.
            var stageFirst = true
            #if DEBUG
            // Proof: `SWIFTLY_PROOF_GIFT_OLD_ORDER` runs the order from before, for the log line below.
            if ProcessInfo.processInfo.environment["SWIFTLY_PROOF_GIFT_OLD_ORDER"] != nil { stageFirst = false }
            #endif
            let previewing = LookStore.shared.isPreviewing
            if stageFirst { sync() }
            if previewing {
                Motion.recolor { LookStore.shared.endPreview() }
            }
            let icon = LookStore.shared.palette.iconName
            Task { await LookIcon.apply(icon) }
        }
        sync()
    }

    #if DEBUG
    /// **Launch arguments for looking at the steps without tapping** (debug builds):
    /// `-lookReset` starts from before the gift; `-lookDemo whatsnew|offer|looks` opens
    /// that step a moment after launch. With `-lookDate` (see `LookClock`) for the season.
    static func debugLaunch() {
        let arguments = ProcessInfo.processInfo.arguments
        AppLog.writeOut("[Geschenk] Startschalter: \(arguments.filter { $0.hasPrefix("-look") })")
        if arguments.contains("-lookReset") {
            LookStore.shared.reset()
            shared.reset()
        }
        guard let index = arguments.firstIndex(of: "-lookDemo"), index + 1 < arguments.count else { return }
        let step = arguments[index + 1]
        // `grab`: nothing is opened; when the offer came by itself (with `-lookDate`, `-lookReset`), the same calls
        // as "Hol ihn dir" and then "Verwenden" a moment later each, for a proof run that takes no input.
        if step == "grab" {
            Task {
                for _ in 0..<120 {
                    if case let .offer(look) = shared.stage {
                        try? await Task.sleep(for: .seconds(3))
                        shared.grab(look)
                        break
                    }
                    try? await Task.sleep(for: .milliseconds(500))
                }
                for _ in 0..<40 {
                    if case .choosing = shared.stage {
                        try? await Task.sleep(for: .seconds(3))
                        shared.use(LookStore.shared.saved)
                        return
                    }
                    try? await Task.sleep(for: .milliseconds(250))
                }
            }
            return
        }
        Task {
            try? await Task.sleep(for: .seconds(4))
            switch step {
            case "whatsnew":
                if let entry = WhatsNewPage.bundled(for: "1.0.8") { shared.show(.whatsNew(entry)) }
            case "offer":
                shared.show(.offer(.halloween))
            case "looks":
                shared.openLooks()
            case "previewclose":
                // The looks panel, then a look that may not be worn (the preview bar), then the bar's X.
                shared.openLooks()
                try? await Task.sleep(for: .seconds(3))
                let store = LookStore.shared
                let look = store.pickerLooks().first { !store.mayWear(store.selection.switching(to: $0)) && !($0.isGift && !store.owned.contains($0.id)) }
                NSLog("GiftProof: preview of %@", look.map { "\($0.id)" } ?? "no look that may not be worn")
                if let look {
                    Motion.recolor {
                        if !store.isPreviewing { store.beginPreview() }
                        store.tryOn(store.selection.switching(to: look))
                    }
                }
                try? await Task.sleep(for: .seconds(4))
                #if os(iOS)
                NSLog("GiftProof: X, bar shown %d", shared.showsPreviewBar ? 1 : 0)
                #endif
                shared.close()
                try? await Task.sleep(for: .seconds(2))
                NSLog("GiftProof: end, stage open %d", shared.presented ? 1 : 0)
            default:
                break
            }
        }
    }

    /// Back to before the gift (Settings → Swiftly → Preview → Reset).
    func reset() {
        core.reset()
        sync()
        UserDefaults.standard.removeObject(forKey: LookStorageKey.giftOffered)
        UserDefaults.standard.removeObject(forKey: WhatsNew.lastSeenKey)
    }
    #endif
}

// Everything from here to `LookTile` is views for iPhone, iPad and Mac; Apple TV has its own
// (`Sources/tvOS/TVLooks.swift`) and only takes the flow above and the tile.
#if !os(tvOS)
// MARK: - Presentation

extension View {
    /// **The gift sheet and when it comes**, once at the root of the app.
    func giftPresentation(model: AppModel) -> some View {
        modifier(GiftPresentation(model: model))
    }
}

private struct GiftPresentation: ViewModifier {
    let model: AppModel
    @Bindable private var flow = GiftFlow.shared

    /// Something on screen that the gift must not land on.
    private var blocked: Bool {
        model.playerOpen || SupportModel.shared.presented || flow.pagesAboveStart > 0
    }

    func body(content: Content) -> some View {
        content
            .environment(\.looksPreviewing, flow.looksOpen)
            .modifier(GiftSheetPresenter(flow: flow))
            #if os(iOS)
            .overlay(alignment: .bottom) {
                if flow.showsPreviewBar {
                    LookPreviewBar()
                        // sheet-anim-ok: the bar is no part of the card. It shows only while the card is
                        // down (the sheet binding below is `presented && !showsPreviewBar`), so nothing
                        // of the card's content is cut off from its slide-up.
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .animation(Theme.motionReduced ? nil : Theme.reveal, value: flow.showsPreviewBar)
            #endif
            // A moment after the home page came up, and again when nothing showed then
            // because the player or another sheet was open.
            .task(id: flow.homeSince) {
                guard flow.homeSince != nil else { return }
                try? await Task.sleep(for: .seconds(LookGift.quietAfterHome))
                flow.evaluate(model: model)
            }
            // Again when what kept it back is gone: the player, or a sheet opened by a tap
            // (a sheet opened by the rules counts as this session's ask and keeps it back).
            .onChange(of: blocked) { _, blocked in
                guard !blocked, flow.homeSince != nil else { return }
                Task {
                    try? await Task.sleep(for: .seconds(LookGift.quietAfterHome))
                    flow.evaluate(model: model)
                }
            }
            .task {
                // The look icons are decoded now, not when the panel opens.
                #if os(iOS)
                LookTileCache.prewarm()
                #endif
                #if DEBUG
                GiftFlow.debugLaunch()
                #endif
                // A season's look whose window is over goes quietly back to the look worn before it.
                LookStore.shared.endSeasonIfOver()
                // The Dock icon is not kept by the system, and a gift's icon whose look is no
                // longer worn goes back.
                await LookIcon.restore()
            }
    }
}

// MARK: - The sheet

/// **Where the sheet hangs.** On iPhone and iPad it is the app's own flush sheet
/// (`.sheet(opened:)`): Apple's sheet with a partial height floats on iOS 26 and leaves a
/// strip of the page under it. On the Mac the system sheet is flush already. The looks
/// panel has no scrim: the home page under it stays in its colors.
private struct GiftSheetPresenter: ViewModifier {
    let flow: GiftFlow
    @State private var lastTone = Color.clear
    @State private var lastTint: Color?

    /// The light at the top of the card: the look being offered, else the look worn now.
    private var tone: Color {
        let offered: Look? = switch flow.stage {
        case let .offer(look): look
        case let .whatsNew(entry): entry.giftLook
        default: nil
        }
        return (offered?.glowColor ?? LookStore.shared.palette.glowColor).color
    }

    /// The faint second tone of the same light, from the look's mark gradient.
    private var tint: Color? {
        let offered: Look? = switch flow.stage {
        case let .offer(look): look
        case let .whatsNew(entry): entry.giftLook
        default: nil
        }
        return (offered?.glowTint ?? (offered == nil ? LookStore.shared.palette.glowTint : nil))?.color
    }

    func body(content: Content) -> some View {
        #if os(iOS)
        content
            .sheet(opened: Binding(get: { flow.presented && !flow.showsPreviewBar },
                                   set: { if !$0 { flow.close() } }),
                   dimmed: !flow.looksOpen,
                   light: flow.stage == nil ? lastTone : tone,
                   lightTint: flow.stage == nil ? lastTint : tint,
                   centeredOnMac: true) {
                GiftSteps()
            }
            #if DEBUG
            .onChange(of: flow.presented && !flow.showsPreviewBar) { _, new in
                NSLog("GiftProof: looks sheet wanted %d (stage open %d, bar %d)", new ? 1 : 0, flow.presented ? 1 : 0, flow.showsPreviewBar ? 1 : 0)
            }
            #endif
            .onChange(of: tone, initial: true) { _, new in
                if flow.stage != nil { lastTone = new }
            }
            .onChange(of: tint, initial: true) { _, new in
                if flow.stage != nil { lastTint = new }
            }
        #else
        // **Our own panel, not the system sheet.** While a window sheet comes in or goes,
        // macOS holds every frame of the window under it: the page stood still for 300 to
        // 380 ms (probe "looks öffnen", "look nehmen"). The panel is a view like any other
        // and moves on the same clock as the page. It hangs under the toolbar where the
        // sheet hung, keeps the page from clicks, and Escape closes it as before.
        content.overlay {
            ZStack(alignment: .top) {
                if flow.presented {
                    // Dimmed for the gift and What's New; for the looks the page under it stays
                    // in its colors (no scrim), but it still takes no clicks.
                    Theme.reason.opacity(flow.looksOpen ? 0.001 : 0.35)
                        .ignoresSafeArea()
                        .contentShape(Rectangle())
                        .onTapGesture {}
                        .transition(.opacity)
                    GiftSteps()
                        .background(Theme.area)
                        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
                        .overlay {
                            RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous)
                                .strokeBorder(Theme.line, lineWidth: 1)
                        }
                        .shadow(color: Theme.reason.opacity(0.5), radius: 28, y: 12)
                        .padding(.top, Theme.toolbarHeight)
                        .swiftlyEscapeLayer { flow.close() }
                        .transition(.move(edge: .top).combined(with: .opacity))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            .animation(Motion.sheet, value: flow.presented)
        }
        #endif
    }
}

/// The one sheet, through its steps. **It is as tall as its content**: nothing is cut off,
/// whatever the text size; a change of step slides the sheet to the new height.
private struct GiftSteps: View {
    @Namespace private var icon
    @Environment(\.dynamicTypeSize) private var typeSize
    private var flow: GiftFlow { .shared }
    /// The last step that was on screen: while the sheet slides out, `stage` is already
    /// `nil` and the content must not go blank under the closing card.
    @State private var lastStage: GiftFlow.Stage?
    /// How tall the offer is, so the pick-up animation keeps that height.
    @State private var offerHeight: CGFloat = 400

    private var stage: GiftFlow.Stage? { flow.stage ?? lastStage }

    var body: some View {
        #if os(iOS)
        Group {
            // At the accessibility text sizes the sheet is tall and scrolls.
            if typeSize.isAccessibilitySize {
                ScrollView { steps.padding(.bottom, SwiftlyLookMetric.sheetBottomRoom) }
                    .scrollBounceBehavior(.basedOnSize)
                    .containerRelativeFrame(.vertical) { height, _ in height * 0.8 }
            } else {
                steps
                    .frame(maxWidth: .infinity, alignment: .top)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .onChange(of: flow.stage) { _, new in if let new { lastStage = new } }
        .onAppear { if let current = flow.stage { lastStage = current } }
        #else
        steps
            .frame(width: 480, alignment: .top)
            .fixedSize(horizontal: false, vertical: true)
            .background(alignment: .top) { MacTopLight() }
            // While the panel slides out, `stage` is already `nil`; the last step stays.
            .onChange(of: flow.stage) { _, new in if let new { lastStage = new } }
            .onAppear { if let current = flow.stage { lastStage = current } }
        #endif
    }

    private var steps: some View {
        // **No `.animation(nil, …)` and no `.transaction` here.** The content travels with the
        // card because `SwiftlySheet` inserts it while the card is still below the screen
        // (`settled`), not inside the slide-up animation.
        content
    }

    private var content: some View {
        Group {
            switch stage {
            case let .whatsNew(entry):
                WhatsNewPane(entry: entry, giftAvailable: entry.giftLook.map { flow.giftDue($0) } ?? false,
                              icon: icon)
            case let .offer(look):
                GiftOffer(look: look, icon: icon)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { offerHeight = $0 }
            case let .claiming(look):
                GiftClaiming(look: look, icon: icon)
                    .frame(height: offerHeight)
            case let .choosing(fromGift):
                LooksPanel(fromGift: fromGift, icon: icon)
            case nil:
                Color.clear.frame(height: 300)
            }
        }
    }
}

#if os(macOS)
/// **The light at the top of the Mac sheet**, in the tone of the look worn now: one
/// gradient, gone at about a quarter of the height. (On iPhone and iPad the sheet draws it
/// itself, over the whole card: `SwiftlySheet.light`.)
private struct MacTopLight: View {
    var body: some View {
        let offered: Look? = switch GiftFlow.shared.stage {
        case let .offer(look): look
        case let .whatsNew(entry): entry.giftLook
        default: nil
        }
        let tone = (offered?.glowColor ?? LookStore.shared.palette.glowColor).color
        let tint = (offered?.glowTint ?? (offered == nil ? LookStore.shared.palette.glowTint : nil))?.color
        CardLight(tone: tone, tint: tint)
            .frame(maxWidth: .infinity)
    }
}
#endif

// MARK: G1: the offer

private struct GiftOffer: View {
    let look: Look
    let icon: Namespace.ID
    private var flow: GiftFlow { .shared }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SwiftlyLookCard(look: look, size: SwiftlyLookMetric.giftIcon)
                .matchedGeometryEffect(id: "gift", in: icon)
                .padding(.top, SwiftlyLookMetric.giftIconTop)
            (LookEffects.kind(of: look) == .snow ? Text("Ein Look für dich ❄️") : Text("Ein Look für dich 🎃"))
                .giftFont(24, .semibold)
                .foregroundStyle(Theme.font)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, SwiftlyLookMetric.giftTitleTop)
            Text("Danke, dass du Swiftly benutzt. \(look.name) ist ein Geschenk an alle.")
                .giftFont(15)
                .foregroundStyle(Theme.fontQuiet)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, SwiftlyLookMetric.giftTextTop)
            Text("Bleibt für immer in deiner Sammlung.")
                .giftFont(13)
                .foregroundStyle(Theme.fontVeryQuiet)
                .padding(.top, SwiftlyLookMetric.giftNoteTop)
            Color.clear.frame(height: SwiftlyLookMetric.giftButtonsTop)
            VStack(spacing: SwiftlyLookMetric.giftButtonsGap) {
                Button { flow.grab(look) } label: { Text("Hol ihn dir") }
                    .buttonStyle(.primary(lockedArea: Theme.raised))
                Button { flow.close() } label: { Text("Nicht jetzt") }
                    .buttonStyle(.secondary(area: Theme.raised))
            }
        }
        .padding(.horizontal, Theme.sheetInset)
        .padding(.bottom, SwiftlyLookMetric.giftBottom)
        .closeCorner { flow.close() }
    }
}

// MARK: G2: picking it up

/// **0.9 s: the icon springs to the middle, a thin ring runs out, a bat crosses the light.**
/// The app under the sheet turns to the look at the same time (`LookStore`, 0.45 s).
private struct GiftClaiming: View {
    let look: Look
    let icon: Namespace.ID
    @State private var ring = false
    @State private var batStart = Date.now
    /// The bat's 0.85 s flight is over; the clock below then stops instead of redrawing an empty canvas at 30 fps for as long as the sheet stays open.
    @State private var batDone = false

    var body: some View {
        ZStack {
            Circle()
                .strokeBorder(Theme.accent.opacity(ring ? 0 : 0.8), lineWidth: SwiftlyLookMetric.giftRingLine)
                .frame(width: SwiftlyLookMetric.giftRing, height: SwiftlyLookMetric.giftRing)
                .scaleEffect(ring ? 1.9 : 0.8)
                .accessibilityHidden(true)
            SwiftlyLookCard(look: look, size: SwiftlyLookMetric.giftClaimIcon)
                .matchedGeometryEffect(id: "gift", in: icon)
            TimelineView(.animation(minimumInterval: 1.0 / 30, paused: batDone)) { timeline in
                Canvas { context, size in
                    let progress = timeline.date.timeIntervalSince(batStart) / 0.85
                    guard progress >= 0, progress <= 1 else { return }
                    BatShape.draw(in: &context,
                                  at: CGPoint(x: -20 + (size.width + 40) * progress,
                                              y: 50 + sin(progress * .pi * 2) * 8),
                                  span: 22, beat: cos(timeline.date.timeIntervalSince(batStart) / 0.32 * .pi * 2),
                                  facingRight: true)
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .contentShape(Rectangle())
        // A tap during the animation goes straight to the end.
        .onTapGesture {
            GiftFlow.shared.land()
        }
        .onAppear {
            batStart = .now
            batDone = false
            withAnimation(Theme.motionReduced ? Theme.fadeReduced : .easeOut(duration: SwiftlyLookMetric.giftRingSpan)) { ring = true }
        }
        .task {
            try? await Task.sleep(for: .seconds(1))
            batDone = true
        }
        .accessibilityElement()
        .accessibilityLabel(Text("\(look.name) gehört dir."))
        .accessibilityAddTraits(.isButton)
    }
}

// MARK: G3: the looks panel

/// **"Choose your look": every look in one row, then "Use".** The one view behind "Change"
/// in the profile, "Try a look", and Settings. A look this person may wear is chosen at once;
/// any other one (a supporter look) is only previewed: the page under the panel takes its
/// colors, nothing is stored, and the button says why. Only a debug build offers the
/// purchase. As tall as its content.
struct LooksPanel: View {
    var fromGift: Bool
    let icon: Namespace.ID

    private var store: LookStore { .shared }

    var body: some View {
        let selection = store.selection
        let look = selection.look
        let wearable = store.mayWear(selection)
        VStack(alignment: .leading, spacing: 0) {
            Text("Wähl deinen Look")
                .giftFont(22, .bold)
                .tracking(-0.44)
                .foregroundStyle(Theme.font)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, SwiftlyLookMetric.panelTop)
                .padding(.trailing, SwiftlyLookMetric.panelTitleTrailing)

            // A look only for supporters (the Mac still previews in the panel) says so, quietly.
            HStack(spacing: SwiftlyLookMetric.panelNoteGap) {
                if !wearable {
                    Image(icon: "lock.fill", size: 12)
                        .giftFont(12)
                        .accessibilityHidden(true)
                    Text("Nur für Unterstützer")
                }
            }
            .giftFont(13)
            .foregroundStyle(Theme.fontVeryQuiet)
            .frame(minHeight: SwiftlyLookMetric.panelNoteHeight, alignment: .leading)
            .padding(.top, SwiftlyLookMetric.panelNoteTop)

            // **A strip of its own that scrolls sideways**: every look has a column of the
            // same fixed width. The row used to share the panel's width evenly, and its
            // names were `fixedSize`: with nine looks the row asked for more than the screen
            // and pushed the whole panel wider, cut off left and right. The strip takes the
            // panel's width and never more; it runs to the sheet's edges, its first look
            // starts on the page margin, and the chosen look is in view when it opens.
            ScrollViewReader { reader in
                ScrollView(.horizontal) {
                    HStack(alignment: .top, spacing: SwiftlyLookMetric.stripGap) {
                        ForEach(store.pickerLooks()) { item in
                            LookChoice(look: item, chosen: look == item, locked: !allowed(item),
                                       icon: fromGift && item.isGift ? icon : nil) { pick(item, selection) }
                                .id(item.id)
                        }
                    }
                    // Room for the ring and the lock, which reach past the tile.
                    .padding(.top, SwiftlyLookMetric.stripTop)
                    .padding(.bottom, SwiftlyLookMetric.stripBottom)
                }
                .scrollIndicators(.hidden)
                .contentMargins(.horizontal, Theme.sheetInset, for: .scrollContent)
                .frame(maxWidth: .infinity)
                .padding(.horizontal, -Theme.sheetInset)
                .onAppear { reader.scrollTo(look.id, anchor: .center) }
            }
            .padding(.top, SwiftlyLookMetric.panelStripTop)
            .accessibilityElement(children: .contain)

            settings(selection, look: look, wearable: wearable)

            button(wearable: wearable)
                .padding(.top, SwiftlyLookMetric.panelButtonTop)
                .padding(.bottom, SwiftlyLookMetric.panelBottom)
        }
        // **One side margin for the whole panel**: heading, settings group and button end on
        // the same line left and right.
        .padding(.horizontal, Theme.sheetInset)
        .tint(Theme.accent)
        .closeCorner { GiftFlow.shared.close() }
    }

    /// Whether this person may wear the look as it comes (the original, a gift).
    private func allowed(_ look: Look) -> Bool {
        store.mayWear(LookSelection(lookID: look.id)) || (look.isGift && !store.owned.contains(look.id))
    }

    private func pick(_ item: Look, _ selection: LookSelection) {
        guard selection.look != item else { return }
        #if os(iOS)
        SwiftlyHaptics.select()
        #endif
        // A gift not picked up yet ("Not now" before): picking it here picks it up, with
        // its moment.
        if item.isGift, !store.owned.contains(item.id) {
            GiftFlow.shared.grab(item)
            return
        }
        apply(selection.switching(to: item))
    }

    /// **Live**: the app under the sheet changes with the same 0.25 s cross-fade as
    /// everywhere. What may be worn is stored (the icon follows on "Use" or on closing, so
    /// the system's icon notice comes once); anything else is a preview.
    private func apply(_ next: LookSelection) {
        Motion.recolor {
            if store.mayWear(next) {
                store.endPreview()
                _ = store.choose(next)
            } else {
                if !store.isPreviewing { store.beginPreview() }
                // A look being tried shows in its own colour: from "Dynamisch" (or the default) the preview switches to "Farbe"
                // by itself.
                var shown = next
                if shown.glow == nil || shown.glow == .off { shown.glow = .soft }
                store.tryOn(shown)
            }
        }
    }

    /// **The settings under the row of looks: always the same rows, the same height.**
    /// Everyone can set the glow on the home page and whether the app icon follows the look;
    /// the accent color is the supporters' (a greyed line until the support update).
    /// A look that may not be worn yet (a preview) shows the rows greyed.
    @ViewBuilder
    private func settings(_ selection: LookSelection, look: Look, wearable: Bool) -> some View {
        let season = look.availability.flatMap { $0.isActive(at: LookClock.now) ? $0 : nil }
        VStack(spacing: 0) {
            if season != nil {
                toggleRow(LookEffects.switchTitle(look),
                          isOn: Binding(get: { store.effectsOn }, set: { store.effectsOn = $0 }))
                divider
            }
            toolRow(Text("Startseiten-Schein")) {
                glowChoice(selection, look: look)
            }
            // The Mac has no switchable app icon: the row stays away there instead of standing there dimmed.
            if !ProcessInfo.processInfo.isMacCatalystApp {
                divider
                toggleRow(Text("App-Icon zum Look"), enabled: look.iconName != nil,
                          isOn: Binding(get: { look.iconName != nil && selection.usesLookIcon != false },
                                        set: { on in
                                            var next = selection
                                            next.usesLookIcon = on ? nil : false
                                            apply(next)
                                        }))
            }
            divider
            accentRow(selection, look: look)
        }
        .swiftlyLookGroup(.app, wearable: wearable)
        .padding(.top, SwiftlyLookMetric.panelGroupTop)
    }

    @ViewBuilder
    private func glowChoice(_ selection: LookSelection, look: Look) -> some View {
        let change: (LookGlow) -> Void = { glow in
            var next = selection
            next.glow = glow == look.defaultGlow ? nil : glow
            apply(next)
        }
        #if os(iOS)
        AppParts.segments(options: LookGlow.choices, value: selection.palette.glow, title: \.name, choose: change)
        #else
        Picker(selection: Binding(get: { selection.palette.glow }, set: change)) {
            ForEach(LookGlow.choices, id: \.self) { Text($0.name).tag($0) }
        } label: { EmptyView() }
            .pickerStyle(.segmented)
            .labelsHidden()
            .frame(width: SwiftlyLookMetric.macSegments)
        #endif
    }

    /// **The accent color is a supporter's tool:** the dots for a supporter, "Become a
    /// supporter" (opens the support sheet) for everyone else.
    @ViewBuilder
    private func accentRow(_ selection: LookSelection, look: Look) -> some View {
        if SupportModel.shared.isSupporter {
            toolRow(Text("Akzentfarbe")) {
                AccentDots(chosen: selection.palette.accent) { accent in
                    var next = selection
                    next.accentID = accent == look.accent ? nil : accent.id
                    apply(next)
                }
            }
        } else {
            toolRow(Text("Akzentfarbe")) {
                SwiftlyLookCard(pill: Text("Unterstützer werden"), mark: EmptyView?.none, fill: Theme.area,
                                colors: .app) { SupportModel.shared.open() }
            }
        }
    }

    @ViewBuilder
    private func button(wearable: Bool) -> some View {
        if wearable {
            Button { GiftFlow.shared.use(store.saved) } label: { Text("Verwenden") }
                .buttonStyle(.play(lockedArea: Theme.raised))
        } else {
            Button { SupportFlow.shared.keep() } label: { Text("Unterstützer werden") }
                .buttonStyle(.play(lockedArea: Theme.raised))
        }
    }

    private var divider: some View { SwiftlyLookDivider(colors: .app) }

    private func toggleRow(_ title: Text, enabled: Bool = true, isOn: Binding<Bool>) -> some View {
        SwiftlyLookRow(toggle: title, enabled: enabled, isOn: isOn, colors: .app)
    }

    private func toolRow<Trailing: View>(_ title: Text, enabled: Bool = true,
                                         @ViewBuilder trailing: () -> Trailing) -> some View {
        SwiftlyLookRow(title, enabled: enabled, colors: .app, trailing: trailing)
    }

    /// "2 Nov": the last day of the window this year.
    static func end(of season: LookSeason, now: Date = LookClock.now) -> String {
        let calendar = Calendar.current
        var year = calendar.component(.year, from: now)
        if season.crossesNewYear, calendar.component(.month, from: now) >= season.from.month { year += 1 }
        let date = calendar.date(from: DateComponents(year: year, month: season.to.month, day: season.to.day)) ?? now
        return date.formatted(.dateTime.day().month(.abbreviated))
    }
}

/// **One look in the row: its icon, its name.** The chosen one gets a white ring; a look
/// that is not allowed is greyed with a small lock.
private struct LookChoice: View {
    let look: Look
    let chosen: Bool
    let locked: Bool
    let icon: Namespace.ID?
    let action: () -> Void

    var body: some View {
        SwiftlyLookCard(choice: look.name, tile: tile, chosen: chosen, locked: locked,
                        lockedNote: Text("Nur für Unterstützer"), lockGlyph: Image(icon: "lock.fill", size: 10),
                        colors: .app, action: action)
    }

    @ViewBuilder private var tile: some View {
        if let icon {
            SwiftlyLookCard(look: look, size: SwiftlyLookMetric.choiceIcon).matchedGeometryEffect(id: "gift", in: icon)
        } else {
            SwiftlyLookCard(look: look, size: SwiftlyLookMetric.choiceIcon)
        }
    }
}

// MARK: - Parts

#if os(iOS)
/// **The look icons, decoded ahead of time** (at launch), so the panel has them when it opens
/// and nothing is read or decoded while the sheet slides up.
@MainActor
enum LookTileCache {
    private static var images: [String: UIImage] = [:]

    static func image(_ name: String) -> UIImage? { images[name] }

    static func prewarm() {
        guard images.isEmpty else { return }
        let names = Look.all.map(\.tileName)
        Task.detached(priority: .utility) {
            var made: [String: UIImage] = [:]
            for name in names {
                if let image = UIImage(named: name) { made[name] = image.preparingForDisplay() ?? image }
            }
            await MainActor.run { images = made }
        }
    }
}
#endif

#endif

extension SwiftlyLookColors {
    /// The colours of the user's look, as the app's `Theme` hands them out.
    static var app: SwiftlyLookColors {
        SwiftlyLookColors(page: Theme.reason, surface: Theme.groupsArea, control: Theme.area, raised: Theme.raised,
                          text: Theme.font, quiet: Theme.fontQuiet, veryQuiet: Theme.fontVeryQuiet, line: Theme.line,
                          border: Theme.tileBorder, accent: Theme.accent, onAccent: Theme.onAccent)
    }
}

extension SwiftlyLookCard {
    /// The look's icon as a tile, rounded like an app icon.
    init(look: Look, size: CGFloat) {
        self.init(tile: Self.picture(of: look), size: size, colors: .app)
    }

    private static func picture(of look: Look) -> Image {
        #if os(iOS)
        if let ready = LookTileCache.image(look.tileName) { return Image(uiImage: ready) }
        #endif
        return Image(look.tileName)
    }
}

#if !os(tvOS)
extension View {
    /// The X in the top corner: the family's compact icon button on a surface, 44 pt to hit.
    func closeCorner(area: Color = Theme.raised, top: CGFloat = SwiftlyTokens.Spacing.md,
                     symbolSize: CGFloat = 13, enabled: Bool = true, action: @escaping () -> Void) -> some View {
        overlay(alignment: .topTrailing) {
            SwiftlyButton("Schließen", symbol: "xmark", symbolSize: symbolSize, style: .icon(area: area, size: .compact), action: action)
                .disabled(!enabled)
                // Esc closes this card (`EscapeLayers`): the look card, the gift, who-watches.
                .swiftlyEscapeLayer { if enabled { action() } }
                .padding(SwiftlyTokens.Spacing.xs)
                .padding(.trailing, SwiftlyTokens.Spacing.sm)
                .padding(.top, top)
        }
    }
}

extension View {
    /// The app's text sizes, growing with the system setting on iPhone and iPad.
    @ViewBuilder
    func giftFont(_ size: CGFloat, _ weight: Font.Weight = .regular) -> some View {
        #if os(iOS)
        growing(size, weight)
        #else
        font(.app(size: size, weight: weight))
        #endif
    }
}

// MARK: - The profile's look line

/// **"Your look: Halloween · Change"**, a quiet card at the top of the profile for anyone
/// who has a look to choose. During the season a web hangs in its corner.
struct CurrentLook: View {
    let playing: Bool
    let action: () -> Void

    var body: some View {
        let look = LookStore.shared.palette.look
        let details = LookEffects.details(on: .profile, .current(playing: playing))
        SwiftlyLookCard(current: SwiftlyLookCard(look: look, size: SwiftlyLookMetric.currentIcon),
                        caption: Text("Dein Look"), name: look.name, actionTitle: Text("Ändern"), reserve: details,
                        decoration: AnyView(Color.clear.seasonWeb(cornerRadius: Theme.cornerArea, shown: details)),
                        accessibility: Text("Dein Look: \(look.name)"), colors: .app, action: action)
    }
}

#endif

extension EnvironmentValues {
    /// The home page is shown under the looks panel: it scrolls, but nothing on it can be
    /// tapped.
    @Entry var looksPreviewing = false
}

extension LookGlow {
    var name: String {
        switch self {
        case .none: String(localized: "Aus")
        case .off: String(localized: "Dynamisch")
        // Supporters only: a non-supporter can pick it to look at it, wearing it asks for support (as a look does).
        case .soft, .bright: String(localized: "Farbe")
        }
    }
}

extension LookEffects {
    /// The name of the season's switch in the looks sheet (here, not in SnowFall.swift: the Mac builds this sheet without the snow layer): the extra the worn look brings.
    static func switchTitle(_ look: Look) -> Text {
        kind(of: look) == .snow ? Text("Schneefall") : Text("Fledermäuse und Spinnennetz")
    }
}
