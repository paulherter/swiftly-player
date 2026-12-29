import JellyfinKit
import struct SwiftlyCore.WhatsNewLine
import SwiftUI
import SwiftlyDesign

// **The looks, the Halloween gift and "What's new" on Apple TV.** The flow is the shared one
// (`GiftFlow` in `Sources/Shared/LookGiftSheet.swift`: when the gift is due, what "Grab it"
// stores, what a preview keeps); only the views are drawn here, for distance and a remote.
//
// - One full-screen page for every step, no sheet from below. Back closes it, from the
//   pick-up animation it skips to the looks.
// - The looks panel is a page of its own: the iPhone shows the real home page under the
//   panel, a full-screen page cannot, so a strip of mock tiles takes the look's colors live.
// - Not here, because Apple TV does not have them: the app icon that follows a look (no
//   alternate icons), the bats and the web over the home page (`BatLayer` is not in this
//   target), and the lock-screen style tile cache.
//
// Which looks may be worn, the purchase and the accent color follow iOS: a release build
// offers the original and the gift, only a debug build offers the supporter side.

// MARK: - Presentation

extension View {
    /// **The gift page and when it comes**, once at the root of the app (next to
    /// `tvSupportPresentation`). The timing is the iPhone's: a moment after the home page is
    /// up, again when the player or the support page that kept it back is gone.
    func tvGiftPresentation(model: AppModel) -> some View {
        modifier(TVGiftPresentation(model: model))
    }
}

private struct TVGiftPresentation: ViewModifier {
    let model: AppModel
    @Bindable private var flow = GiftFlow.shared

    private var blocked: Bool { flow.blocked(model) }

    func body(content: Content) -> some View {
        content
            .fullScreenCover(isPresented: Binding(get: { flow.presented },  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
                                                  set: { if !$0 { flow.close() } })) {
                TVGiftView(model: model)
            }
            .task(id: flow.homeSince) {
                guard flow.homeSince != nil else { return }
                try? await Task.sleep(for: .seconds(LookGift.quietAfterHome))
                flow.evaluate(model: model)
            }
            .onChange(of: blocked) { _, blocked in
                guard !blocked, flow.homeSince != nil else { return }
                Task {
                    try? await Task.sleep(for: .seconds(LookGift.quietAfterHome))
                    flow.evaluate(model: model)
                }
            }
            .task {
                #if DEBUG
                GiftFlow.debugLaunch()
                #endif
                LookStore.shared.endSeasonIfOver()
                await LookIcon.restore()
            }
    }
}

/// The support page: "Help Swiftly grow".
struct TVSupportPage: View {
    let model: AppModel

    var body: some View {
        TVSupportGrowView(model: model) { SupportModel.shared.presented = false }
    }
}

// MARK: - The page

/// The one page through its steps. It keeps the last step on screen while it closes.
private struct TVGiftView: View {
    let model: AppModel
    @Bindable private var support = SupportModel.shared
    @State private var lastStage: GiftFlow.Stage?
    private var flow: GiftFlow { .shared }
    private var stage: GiftFlow.Stage? { flow.stage ?? lastStage }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            LookGlowLayer(glow: .soft, anchoredToScreen: false).ignoresSafeArea()
            switch stage {
            case let .whatsNew(entry):
                TVWhatsNew(entry: entry, giftAvailable: entry.giftLook.map { flow.giftDue($0) } ?? false)
            case let .offer(look):
                TVGiftOffer(look: look)
            case let .claiming(look):
                TVGiftClaiming(look: look)
            case let .choosing(fromGift):
                TVLooksPage(fromGift: fromGift)
            case nil:
                Color.clear
            }
        }
        .ignoresSafeArea(edges: .horizontal)
        .tint(Theme.accent)
        .onChange(of: flow.stage) { _, new in if let new { lastStage = new } }
        .onAppear { if let current = flow.stage { lastStage = current } }
        .onExitCommand {
            // From the pick-up animation straight to the looks; everywhere else it closes.
            if case .claiming = flow.stage {
                flow.land()
            } else {
                flow.close()
            }
        }
        // "Become a supporter" in the looks page: the support page goes over this one.
        .fullScreenCover(isPresented: $support.presented, onDismiss: {  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
            support.closed()
            SupportFlow.shared.sheetClosed()
        }) {
            TVSupportPage(model: model)
        }
    }
}

// MARK: - Offer and pick-up

private struct TVGiftOffer: View {
    let look: Look
    @FocusState private var focus: Bool
    private var flow: GiftFlow { .shared }

    var body: some View {
        VStack(spacing: 0) {
            SwiftlyLookCard(look: look, size: 200)
            (LookEffects.kind(of: look) == .snow ? Text("Ein Look für dich ❄️") : Text("Ein Look für dich 🎃"))
                .font(Theme.titleLarge)
                .foregroundStyle(Theme.font)
                .padding(.top, SwiftlyTokens.TV.Spacing.lg)
                .accessibilityAddTraits(.isHeader)
            Text("Danke, dass du Swiftly benutzt. \(look.name) ist ein Geschenk an alle.")
                .font(Theme.body)
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 1100)
                .padding(.top, SwiftlyTokens.TV.Spacing.sm)
            LookClock.giftNote(for: look, permanent: Text("Bleibt für immer in deiner Sammlung."))
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
                .padding(.top, SwiftlyTokens.TV.Spacing.xs)
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Button { flow.grab(look) } label: { Text("Hol ihn dir") }
                    .buttonStyle(.tv())
                    .focused($focus)
                Button { flow.close() } label: { Text("Nicht jetzt") }
                    .buttonStyle(.tv())
            }
            .focusSection()
            .padding(.top, SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .defaultFocus($focus, true)
    }
}

/// **0.9 s: the icon grows, a thin ring runs out.** The app already turned to the look
/// (`LookStore`); the flow moves on to the looks by itself.
private struct TVGiftClaiming: View {
    let look: Look
    @State private var ring = false

    var body: some View {
        ZStack {
            Circle()
                .strokeBorder(Theme.accent.opacity(ring ? 0 : 0.8), lineWidth: 3)
                .frame(width: 260, height: 260)
                .scaleEffect(Theme.motionReduced ? 1 : (ring ? 1.9 : 0.8))
                .accessibilityHidden(true)
            SwiftlyLookCard(look: look, size: 240)
                .scaleEffect(Theme.motionReduced ? 1 : (ring ? 1 : 0.8))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear {
            withAnimation(Theme.motionReduced ? Theme.fadeReduced : SwiftlyMotion.emphasized) { ring = true }
        }
        .accessibilityElement()
        .accessibilityLabel(Text("\(look.name) gehört dir."))
    }
}

// MARK: - What's new

/// **"What's new": once after an update, from the version's JSON.** The same plain page as
/// on the iPhone: version line, title, a few entries, the gift when there is one.
private struct TVWhatsNew: View {
    let entry: WhatsNewPage
    let giftAvailable: Bool
    @FocusState private var focus: Bool

    private var gift: Look? { giftAvailable ? entry.giftLook : nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Neu in Version \(entry.version)")
                .font(Theme.small)
                .foregroundStyle(Theme.fontVeryQuiet)
            Text(verbatim: entry.title)
                .font(Theme.titleLarge)
                .foregroundStyle(Theme.font)
                .padding(.top, SwiftlyTokens.TV.Spacing.xs)
                .accessibilityAddTraits(.isHeader)

            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.md) {
                ForEach(entry.lines.indices, id: \.self) { index in
                    row(entry.lines[index])
                }
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.lg)

            if let gift {
                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    SwiftlyLookCard(look: gift, size: 88)
                    VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                        Text(verbatim: gift.name)
                            .font(Theme.button)
                            .foregroundStyle(Theme.font)
                        LookClock.giftNote(for: gift, permanent: Text("Geschenk, bleibt für immer in deiner Sammlung"))
                            .font(Theme.small)
                            .foregroundStyle(Theme.fontQuiet)
                    }
                    Spacer(minLength: 0)
                }
                .padding(SwiftlyTokens.TV.Spacing.md)
                .frame(maxWidth: 1100)
                .background(Theme.groupsArea,
                            in: RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
                .padding(.top, SwiftlyTokens.TV.Spacing.lg)
                .accessibilityElement(children: .combine)
            }

            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Button(action: primary) { Text(primaryTitle) }
                    .buttonStyle(.tv())
                    .focused($focus)
                if gift != nil {
                    Button { GiftFlow.shared.close() } label: { Text("Nicht jetzt") }
                        .buttonStyle(.tv())
                }
            }
            .focusSection()
            .padding(.top, SwiftlyTokens.TV.Spacing.xl)
        }
        .padding(.horizontal, Theme.edgePage)
        .padding(.vertical, Theme.edgeTop)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .defaultFocus($focus, true)
    }

    private func row(_ item: WhatsNewLine) -> some View {
        HStack(alignment: .center, spacing: SwiftlyTokens.TV.Spacing.md) {
            Image(icon: item.symbol)
                .font(.app(size: SwiftlyTokens.TV.Metrics.catFont))  // lint-components: allow tv type role pending (Design)
                .symbolRenderingMode(.monochrome)
                .foregroundStyle(Theme.fontQuiet)
                .frame(width: 52, height: 52)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                Text(verbatim: item.title)
                    .font(Theme.button)
                    .foregroundStyle(Theme.font)
                if let detail = item.detail {
                    Text(verbatim: detail)
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontQuiet)
                }
            }
            .frame(maxWidth: 1100, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
    }

    private var primaryTitle: LocalizedStringKey {
        switch gift == nil && entry.primaryLabel == "grab" ? "continue" : entry.primaryLabel {
        case "grab": "Hol ihn dir"
        case "try": "Ausprobieren"
        case "tryLook": "Look ausprobieren"
        default: "Verstanden"
        }
    }

    private func primary() {
        let action = entry.primaryAction
        if action.hasPrefix("applyLook:"), let gift {
            GiftFlow.shared.grab(gift)
        } else if action == "open:looks" {
            GiftFlow.shared.openLooks()
        } else {
            GiftFlow.shared.close()
        }
    }
}

// MARK: - The looks page

/// **"Choose your look": every look in one row, then "Use".** Pressing a look the person may
/// wear chooses it at once; any other one (a supporter look) is only previewed: the page
/// takes its colors, nothing is stored, and the button says why.
private struct TVLooksPage: View {
    let fromGift: Bool
    @FocusState private var focus: Target?

    private enum Target: Hashable {
        case look(String), glowChoice(String), accent(String), accentRow, use, effects
    }

    private var store: LookStore { .shared }

    /// For VoiceOver; the dots carry no text.
    static func accentName(_ accent: LookAccent) -> String {
        switch accent.id {
        case LookAccent.violet.id: String(localized: "Violett")
        case LookAccent.coral.id: String(localized: "Koralle")
        case LookAccent.gold.id: String(localized: "Gold")
        case LookAccent.emerald.id: String(localized: "Smaragd")
        default: String(localized: "Türkis")
        }
    }

    var body: some View {
        let selection = store.selection
        let look = selection.look
        let wearable = store.mayWear(selection)
        ScrollView {
            VStack(spacing: 0) {
                Text("Wähl deinen Look")
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)
                    .accessibilityAddTraits(.isHeader)

                mock
                    .padding(.top, SwiftlyTokens.TV.Spacing.md)

                HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.md) {
                    ForEach(store.pickerLooks()) { item in
                        choice(item, chosen: look == item, selection: selection)
                    }
                }
                .focusSection()
                .padding(.top, SwiftlyTokens.TV.Spacing.lg)

                settings(selection, look: look, wearable: wearable)
                    .padding(.top, SwiftlyTokens.TV.Spacing.md)

                button(wearable: wearable)
                    .frame(maxWidth: .infinity)
                    .focusSection()
                    .padding(.top, SwiftlyTokens.TV.Spacing.lg)
            }
            .padding(.horizontal, Theme.edgePage)
            .padding(.vertical, Theme.edgeTop)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.hidden)
        .scrollClipDisabled()
        .defaultFocus($focus, .look(look.id))
    }

    // MARK: Mock home

    /// **The real home page is not under this page, so a stand-in is:** poster tiles with a
    /// progress bar, the "keep watching" pill. It takes the colors of what is being tried.
    private var mock: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            ForEach(0..<4, id: \.self) { index in
                // A poster stand-in that shows the look: the picture area takes the accent, the
                // lines below are the title. Plain grey tiles on the grey card read as empty.
                VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    RoundedRectangle(cornerRadius: SwiftlyTVLook.button, style: .continuous)
                        .fill(LinearGradient(colors: [Theme.accent.opacity(0.55), Theme.accent.opacity(0.15)],
                                             startPoint: .topLeading, endPoint: .bottomTrailing))
                        .frame(height: 70)
                        .overlay(alignment: .bottomLeading) {
                            if index < 2 {
                                Capsule()
                                    .fill(Theme.accent)
                                    .frame(width: index == 0 ? 110 : 60, height: 6)
                                    .padding(SwiftlyTokens.TV.Spacing.xs)
                            }
                        }
                    Capsule().fill(Theme.font.opacity(0.7)).frame(width: 120, height: 8)
                    Capsule().fill(Theme.fontQuiet.opacity(0.6)).frame(width: 76, height: 6)
                }
                .padding(SwiftlyTokens.TV.Spacing.xs)
                .frame(width: 200, height: 136, alignment: .topLeading)
                .background(Theme.area, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.poster, style: .continuous))
            }
            Text("Weiterschauen")
                .font(Theme.small)
                .foregroundStyle(Theme.onAccent)
                .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
                .frame(height: 56)
                .background(Theme.accent, in: Capsule())
        }
        .padding(SwiftlyTokens.TV.Spacing.md)
        .background(Theme.groupsArea.opacity(0.7),
                    in: RoundedRectangle(cornerRadius: SwiftlyTVLook.card, style: .continuous))
        .accessibilityHidden(true)
    }

    // MARK: Looks

    private func allowed(_ look: Look) -> Bool {
        store.mayWear(LookSelection(lookID: look.id)) || (look.isGift && !store.owned.contains(look.id))
    }

    private func choice(_ item: Look, chosen: Bool, selection: LookSelection) -> some View {
        let locked = !allowed(item)
        return Button { pick(item, selection) } label: {
            VStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                SwiftlyLookCard(look: item, size: 136)
                    .overlay {
                        RoundedRectangle(cornerRadius: 136 * 0.225 + 8, style: .continuous)  // lint-components: allow tv odd radius pending (Design)
                            .strokeBorder(Theme.font, lineWidth: 4)
                            .padding(-8)
                            .opacity(chosen ? 1 : 0)
                    }
                    .opacity(locked ? 0.45 : 1)
                    .overlay(alignment: .bottomTrailing) {
                        if locked {
                            Image(icon: "lock.fill")
                                .font(.app(size: 20, weight: .bold))  // lint-components: allow tv type role pending (Design)
                                .foregroundStyle(Theme.font)
                                .frame(width: 40, height: 40)
                                .background(Theme.raised, in: Circle())
                                .offset(x: 8, y: 8)
                                .accessibilityHidden(true)
                        }
                    }
                Text(item.name)
                    .font(Theme.small)
                    .foregroundStyle(chosen ? Theme.font : Theme.fontQuiet)
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
            }
            // Ten looks at 164 were wider than the page: each takes its share, 164 at most.
            .frame(maxWidth: 164)
        }
        .buttonStyle(TileStyle(lifts: true))
        .focused($focus, equals: .look(item.id))
        .accessibilityLabel(Text(item.name))
        .accessibilityValue(locked ? Text("Nur für Unterstützer") : Text(verbatim: ""))
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }

    private func pick(_ item: Look, _ selection: LookSelection) {
        guard selection.look != item else { return }
        // A gift not picked up yet ("Not now" before): choosing it here picks it up.
        if item.isGift, !store.owned.contains(item.id) {
            GiftFlow.shared.grab(item)
            return
        }
        apply(selection.switching(to: item))
    }

    /// **Live**: the colors change with the same cross-fade as everywhere. What may be worn
    /// is stored; anything else is a preview.
    private func apply(_ next: LookSelection) {
        withAnimation(Motion.change) {
            if store.mayWear(next) {
                store.endPreview()
                _ = store.choose(next)
            } else {
                if !store.isPreviewing { store.beginPreview() }
                // A look being tried shows in its own colour, as on the iPhone.
                var shown = next
                if shown.glow == nil || shown.glow == .off { shown.glow = .soft }
                store.tryOn(shown)
            }
        }
    }

    // MARK: Settings

    /// Always the same rows, so the page does not jump between looks. A look that may not
    /// be worn yet shows them dimmed.
    private func settings(_ selection: LookSelection, look: Look, wearable: Bool) -> some View {
        VStack(spacing: 0) {
            // The season's extra (Winter: Schneefall) can be switched, as on the other devices: text left, state right.
            if look.availability.flatMap({ $0.isActive(at: LookClock.now) ? $0 : nil }) != nil {
                effectsRow(look: look)
                Rectangle().fill(Theme.line).frame(height: 1)
            }
            glowRow(selection, look: look)
            Rectangle().fill(Theme.line).frame(height: 1)
            accentRow(selection, look: look, wearable: wearable)
        }
        .padding(SwiftlyTokens.TV.Spacing.xs)
        .background(Theme.area, in: RoundedRectangle(cornerRadius: SwiftlyTVLook.group, style: .continuous))
        .frame(maxWidth: 1300)
        // The focus section spans the page, so Down from any look finds it (the box is narrower than the row of looks).
        .frame(maxWidth: .infinity)
        .focusSection()
    }

    private func effectsRow(look: Look) -> some View {
        Button { store.effectsOn.toggle() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                LookEffects.switchTitle(look)
                Spacer(minLength: 40)
                Text(store.effectsOn ? "Ein" : "Aus")
                    .foregroundStyle(focus == .effects ? Theme.reason.opacity(0.7) : Theme.fontQuiet)
            }
        }
        .buttonStyle(.tvRow())
        .focused($focus, equals: .effects)
        .accessibilityAddTraits(.isToggle)
        .accessibilityValue(Text(store.effectsOn ? "Ein" : "Aus"))
    }

    /// **The glow of the start page: Aus, Dynamisch, Farbe**, three pills in one row, the chosen one filled. Every pill
    /// stays reachable also while a look that may not be worn yet is tried (that is how one goes back); text and fill
    /// are set together so the focused or chosen pill never turns white on white.
    private func glowRow(_ selection: LookSelection, look: Look) -> some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
            Text("Startseiten-Schein")
                .font(.app(size: SwiftlyTokens.TV.Metrics.body, weight: .medium))  // lint-components: allow tv type role pending (Design)
                .foregroundStyle(Theme.font)
            Spacer(minLength: 40)
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                ForEach(LookGlow.choices, id: \.self) { glow in
                    let chosen = selection.palette.glow == glow
                    Button {
                        var next = selection
                        next.glow = glow == look.defaultGlow ? nil : glow
                        apply(next)
                    } label: {
                        Text(glow.name)
                            .font(Theme.small)
                            .foregroundStyle(chosen ? Theme.reason : Theme.font)
                            .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
                            .frame(height: 56)
                            .background(chosen ? Theme.font : Theme.raised, in: Capsule())
                    }
                    .buttonStyle(TileStyle(lifts: true))
                    .focused($focus, equals: .glowChoice(glow.rawValue))
                    .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
                }
            }
            .focusSection()
        }
        .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
        .frame(height: Theme.rowsHeight + 20)
    }

    /// **The accent color is a supporter's tool**: the choice for a supporter, the way to the
    /// support page for everyone else.
    @ViewBuilder
    private func accentRow(_ selection: LookSelection, look: Look, wearable: Bool) -> some View {
        if SupportModel.shared.isSupporter {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Text("Akzentfarbe")
                    .font(.app(size: SwiftlyTokens.TV.Metrics.body, weight: .medium))  // lint-components: allow tv type role pending (Design)
                    .foregroundStyle(Theme.font)
                Spacer(minLength: 40)
                HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                    ForEach(LookAccent.all) { accent in
                        let chosen = selection.palette.accent == accent
                        Button {
                            var next = selection
                            next.accentID = accent == look.accent ? nil : accent.id
                            apply(next)
                        } label: {
                            Circle()
                                .fill(accent.mainColor)
                                .frame(width: 44, height: 44)
                                .padding(SwiftlyTokens.TV.Spacing.xs)
                                .overlay { Circle().strokeBorder(Theme.font, lineWidth: 3).opacity(chosen ? 1 : 0) }
                        }
                        .buttonStyle(TileStyle(lifts: true))
                        .focused($focus, equals: .accent(accent.id))
                        .accessibilityLabel(Text(TVLooksPage.accentName(accent)))
                        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
                    }
                }
                .focusSection()
            }
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
            .frame(height: Theme.rowsHeight + 20)
            .disabled(!wearable)
            .opacity(wearable ? 1 : 0.5)
        } else {
            Button { SupportModel.shared.open() } label: {
                HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                    Text("Akzentfarbe")
                    Spacer(minLength: 40)
                    // On the lit row the quiet grey would vanish on white: the row's dark ink, softened, as in the menus.
                    Text("Unterstützer werden").foregroundStyle(focus == .accentRow ? Theme.reason.opacity(0.7) : Theme.fontQuiet)
                }
            }
            .buttonStyle(.tvRow())
            .focused($focus, equals: .accentRow)
        }
    }

    @ViewBuilder
    private func button(wearable: Bool) -> some View {
        if wearable {
            Button { GiftFlow.shared.use(store.saved) } label: { Text("Verwenden") }
                .buttonStyle(.tv())
                .focused($focus, equals: .use)
        } else {
            Button { SupportFlow.shared.keep() } label: { Text("Unterstützer werden") }
                .buttonStyle(.tv())
                .focused($focus, equals: .use)
        }
    }
}

// MARK: - The profile's entries

/// **What the profile shows about looks, by state** (`LookProfileEntry`): a line with the
/// look worn and "Change" for everyone who has one to choose, the teaser for the supporter
/// looks only in the debug prototype, nothing for everyone else.
@MainActor
enum TVLookEntry {
    static var current: LookProfileEntry {
        LookProfileEntry.at(supporterFeatures: true,
                                   isSupporter: SupportModel.shared.isSupporter,
                                   ownsLook: LookStore.shared.ownsLook)
    }

    /// The plain "Looks" row where the profile shows nothing and a gift can be picked up.
    static var showsPlainRow: Bool {
        LookProfileEntry.showsLooksRow(entry: current,
                                       giftAvailable: LookStore.shared.freeLooks().count > 1)
    }

    /// Whether the page has a looks row at all.
    static var shown: Bool { current != .none || showsPlainRow }
}

/// **"Dein Look" with "Change"**, or the teaser, as a row on the settings card.
struct TVLookEntryItem: View {
    var body: some View {
        let entry = TVLookEntry.current
        let saved = LookStore.shared.saved.look
        Button { GiftFlow.shared.openLooks() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                switch entry {
                case .current:
                    SwiftlyLookCard(look: saved, size: 52)
                    Text(saved.name)
                    Spacer(minLength: 40)
                    Text("Ändern").tvRowInk(Theme.accent)
                case .teaser:
                    SwiftlyLookCard(look: saved, size: 52)
                    VStack(alignment: .leading, spacing: 0) {
                        Text("Wähl deinen Look")
                        Text("Looks und Icons für alle, die Swiftly am Laufen halten.")
                            .font(Theme.small)
                            .tvRowInk(Theme.fontQuiet, quiet: true)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 40)
                    Image(icon: "chevron.right")
                        .font(.app(size: SwiftlyTokens.TV.Metrics.capFont, weight: .semibold))  // lint-components: allow tv type role pending (Design)
                        .tvRowInk(Theme.fontVeryQuiet, quiet: true)
                        .accessibilityHidden(true)
                case .none:
                    SwiftlyLookCard(look: saved, size: 52)
                    Text("Looks")
                    Spacer(minLength: 40)
                    Image(icon: "chevron.right")
                        .font(.app(size: SwiftlyTokens.TV.Metrics.capFont, weight: .semibold))  // lint-components: allow tv type role pending (Design)
                        .tvRowInk(Theme.fontVeryQuiet, quiet: true)
                        .accessibilityHidden(true)
                }
            }
        }
        .buttonStyle(.tvRow())
        .accessibilityLabel(entry == .current ? Text("Dein Look: \(saved.name)") : Text("Looks"))
    }
}
