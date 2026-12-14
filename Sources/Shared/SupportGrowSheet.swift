import JellyfinKit
import StoreKit
import SwiftUI
import SwiftlyDesign

// **"Help Swiftly grow": the support sheet of the supporter prototype** (design v6 "Mix",
// board 3), and its thank-you page (board 6).
//
// Debug builds only; release builds keep `SupportSheet`. The rules from App Review shape
// it the same way: nothing is preselected, "Not now" sits right under the purchase with
// the same width and height, and the subscription terms stand on the sheet itself.
// The purchase is `SupportModel.buy`; prices come from the App Store.

struct SupportGrowPage: View {
    let model: AppModel

    @Environment(\.dismiss) private var close
    @Environment(\.openURL) private var openURL
    @Environment(\.purchase) private var purchase
    /// Nothing is preselected: choosing is the person's first step.
    @State private var chosen: SupportChoice?

    private var support: SupportModel { .shared }
    private var flow: SupportFlow { .shared }
    private var pricesShown: Bool { support.pricesReady }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            // Background B: the one tone of the look, a little lower on the offer, above the
            // screen on the thank-you page. It runs under the sheet's top safe area as well: on the iPad the page sheet
            // has an inset there, and the glow stopped below it, leaving a flat strip across the top.
            LookGlowLayer(glow: .soft, anchoredToScreen: false)
                .ignoresSafeArea()
                .allowsHitTesting(false)

            if support.showsThanks {
                SupportGrowThanks(name: model.session?.userName,
                                  look: flow.keptWithPurchase ?? LookStore.shared.palette.look,
                                  keptLook: flow.keptWithPurchase,
                                  home: { flow.goHome() },
                                  done: { close() })
                    .transition(.opacity)
            } else {
                offer
                    .transition(.opacity)
            }
        }
        .closeCorner(area: Theme.scrimButton, top: 0, symbolSize: 12, enabled: support.purchasing == nil) { close() }
        .animation(Theme.reveal, value: support.showsThanks)
        .presentationDetents([.large])
        // A running purchase finishes on the sheet, not behind it.
        .interactiveDismissDisabled(support.purchasing != nil)
        // No grabber on the Mac: nothing is dragged there, and the system slid the pill up from under the card on its own,
        // after the card already stood (seen in slowed window frames).
        .presentationDragIndicator(ProcessInfo.processInfo.isMacCatalystApp ? .hidden : .visible)
        .presentationBackground(Theme.reason)
        .presentationCornerRadius(Theme.cornerSheet)
        .task { await support.loadProducts() }
    }

    // MARK: Offer

    private var offer: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    LooksHero { flow.openLooks() }
                        .padding(.top, SwiftlyPlanMetric.offerHeroTop)
                        .disabled(support.purchasing != nil)

                    VStack(alignment: .leading, spacing: SwiftlyPlanMetric.offerTitleGap) {
                        Text("Hilf Swiftly zu wachsen")
                            .growing(22, .bold)
                            .tracking(-0.44)
                            .foregroundStyle(Theme.font)
                            .accessibilityAddTraits(.isHeader)
                        Text("Dein Beitrag hält Swiftly am Laufen.")
                            .growing(15)
                            .foregroundStyle(Theme.fontQuiet)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.top, SwiftlyPlanMetric.offerTitleTop)
                    .padding(.horizontal, SwiftlyTokens.Spacing.page)

                    if support.pricesUnavailable {
                        problemCard()
                            .padding(.top, SwiftlyPlanMetric.offerProblemTop)
                            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                            .transition(.opacity)
                    }

                    plans
                        .padding(.top, SwiftlyPlanMetric.offerPlansTop)
                        .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                    tips
                        .padding(.top, SwiftlyPlanMetric.offerTipsTop)
                        .padding(.horizontal, SwiftlyTokens.Spacing.lg)
                }
                .padding(.bottom, SwiftlyPlanMetric.offerBottom)
                .animation(Theme.reveal, value: pricesShown)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.hidden)

            footer
        }
    }

    /// The two plans side by side. A radio group: one choice at most, none at the start.
    private var plans: some View {
        // Both tiles as tall as the taller one, whatever the text wraps to.
        HStack(alignment: .top, spacing: SwiftlyPlanMetric.plansGap) {
            planCard(.monthly, badge: Text("Beliebt"), title: Text("Monatlich"), detail: Text("im Monat"))
            planCard(.lifetime, badge: nil, title: Text("Für immer"), detail: Text("einmalig"))
        }
        .fixedSize(horizontal: false, vertical: true)
        .disabled(support.purchasing != nil || !pricesShown)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Arten zu unterstützen"))
    }

    private func planCard(_ choice: SupportChoice, badge: Text?, title: Text, detail: Text) -> some View {
        SwiftlyPlanCard(plan: title, badge: badge, detail: detail,
                        price: pricesShown ? support.price(choice) ?? "" : nil, chosen: chosen == choice,
                        check: Image(icon: "checkmark", size: SwiftlyPlanMetric.indicatorGlyph), colors: .app) {
            choose(choice)
        }
    }

    private func tipCard(_ choice: SupportChoice) -> some View {
        SwiftlyPlanCard(tip: pricesShown ? support.price(choice) ?? "" : nil, label: Text("Einfach Danke ☕"),
                        chosen: chosen == choice, colors: .app) {
            choose(choice)
        }
    }

    /// Choosing is state: a light tap, and the ring and check spring in.
    private func choose(_ choice: SupportChoice) {
        Theme.jerk(.lightweight)
        withAnimation(SwiftlyPlanMetric.choiceAnimation(reduced: Theme.motionReduced, fallback: Theme.reveal)) {
            chosen = choice
        }
    }

    private var tips: some View {
        HStack(spacing: SwiftlyPlanMetric.tipsGap) {
            Text("Danke ☕")
                .growing(13)
                .foregroundStyle(Theme.fontVeryQuiet)
                .lineLimit(1)
                .fixedSize()
                .padding(.leading, SwiftlyPlanMetric.tipsLeadLabel)
                .padding(.trailing, SwiftlyTokens.Spacing.xs)
                .accessibilityHidden(true)
            ForEach(SupportTip.ordered, id: \.self) { tip in
                tipCard(.tip(tip))
            }
        }
        .disabled(support.purchasing != nil || !pricesShown)
    }

    /// **The purchase and the terms right below.** Closing is the X and the pull-down.
    private var footer: some View {
        VStack(spacing: SwiftlyPlanMetric.footerGap) {
            if let notice = support.notice {
                Text(notice.text)
                    .growing(13)
                    .foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: .infinity)
                    .transition(.opacity)
            }
            Button {
                guard let chosen else { return }
                buy(chosen)
            } label: {
                buyLabel
            }
            .buttonStyle(.play(lockedArea: Theme.raised))
            .disabled(chosen == nil || support.purchasing != nil || !pricesShown)
            .accessibilityAddTraits(support.purchasing != nil ? .updatesFrequently : [])
            .accessibilityHint(Text("Das Monatsabo verlängert sich, bis du in den Einstellungen deines Apple Accounts kündigst. Für immer ist eine einmalige Zahlung. Trinkgelder sind nur ein Dankeschön."))

            // No "Not now" here: the sheet closes with the X at the top or by pulling it
            // down, and a second button under the purchase only made the footer heavier.

            VStack(spacing: 0) {
                Text("Abo monatlich kündbar im Apple Account")
                    .growing(11)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: SwiftlyPlanMetric.legalGap) {
                    legalLink(Text("Wiederherstellen")) { restore() }
                    Text(verbatim: "·").foregroundStyle(Theme.fontVeryQuiet).accessibilityHidden(true)
                    legalLink(Text("Bedingungen"), label: Text("Nutzungsbedingungen")) { openURL(SupportLinks.termsURL) }
                    Text(verbatim: "·").foregroundStyle(Theme.fontVeryQuiet).accessibilityHidden(true)
                    legalLink(Text("Datenschutz")) { openURL(SupportLinks.privacyURL) }
                }
                .growing(11, .medium)
            }
            .padding(.top, SwiftlyPlanMetric.legalTop)
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.lg)
        .padding(.top, SwiftlyPlanMetric.footerTop)
        .padding(.bottom, SwiftlyPlanMetric.footerBottom)
        .animation(Theme.reveal, value: support.notice)
        .animation(Theme.reveal, value: chosen)
    }

    private func legalLink(_ title: Text, label: Text? = nil, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            title
                .underline(color: Theme.font.opacity(0.25))
                .foregroundStyle(Theme.fontQuiet)
                .frame(minHeight: SwiftlyPlanMetric.legalHeight)
                .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyWashPressStyle(.dim))
        .accessibilityLabel(label ?? title)
    }

    @ViewBuilder private var buyLabel: some View {
        if support.purchasing != nil {
            HStack(spacing: SwiftlyPlanMetric.waitGap) {
                Text("Warte auf den App Store")
                SwiftlyWaitingDots(reduced: Theme.motionReduced)
            }
        } else {
            switch chosen {
            case .none:
                Text("Wähl eine Option")
            case .monthly:
                Text("Für \(support.price(.monthly) ?? "") im Monat unterstützen")
            case .lifetime:
                Text(String(format: SupportCopy.supportWithPrice.localized, support.price(.lifetime) ?? ""))
            case let .tip(tip):
                Text("Mit \(support.price(.tip(tip)) ?? "") Danke sagen")
            }
        }
    }

    // MARK: Actions

    private func buy(_ choice: SupportChoice) {
        guard support.purchasing == nil else { return }
        Theme.jerk(.medium)
        Task { await support.buy(choice, with: { try await purchase($0) }) }
    }

    private func restore() {
        Task { await support.restore() }
    }

    /// "Ask the App Store again".
    private func retry() {
        #if DEBUG
        support.forcePricesUnavailable = false
        #endif
        Task { await support.loadProducts(retry: true) }
    }
}

// MARK: - Problem

/// **The App Store did not answer.** What happened, that nothing is lost, and one way to try again.
private extension SupportGrowPage {
    func problemCard() -> some View {
        SwiftlyPlanCard(problem: Text("App Store antwortet nicht"), detail: Text("Swiftly läuft wie immer."),
                        glyph: Image(icon: "icloud.slash", size: SwiftlyPlanMetric.problemGlyph),
                        retryTitle: Text("Erneut"), retryLabel: Text("App Store erneut fragen"),
                        colors: .app) { retry() }
    }
}

// MARK: - Hero

/// **Three small phones, each in a look, and the way to try one.** Every one of them is
/// something the looks preview can really set: the original with its glow on, Neon Night,
/// Neon Night with the coral accent.
struct LooksHero: View {
    let tryLooks: () -> Void

    private static let phones: [(selection: LookSelection, x: CGFloat, y: CGFloat, turn: Double, delay: Double)] = [
        (LookSelection(lookID: Look.original.id, glow: .soft), -104, 34, -8, 0),
        (LookSelection(lookID: Look.neonNight.id, accentID: LookAccent.coral.id), 104, 34, 8, 0.8),
        (LookSelection(lookID: Look.neonNight.id), 0, 16, 0, 0.4),
    ]

    var body: some View {
        VStack(spacing: SwiftlyTokens.Spacing.xs / 2) {
            // Calm: the phones stand on the normal background, no shadow, no bobbing, and
            // end softly above the pill.
            ZStack(alignment: .top) {
                ForEach(Self.phones.indices, id: \.self) { index in
                    let phone = Self.phones[index]
                    LookMiniPhone(palette: phone.selection.palette, delay: phone.delay)
                        .rotationEffect(.degrees(phone.turn))
                        .offset(x: phone.x, y: phone.y)
                        .zIndex(index == 2 ? 2 : 1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .top)
            .frame(height: 250, alignment: .top)
            .mask {
                LinearGradient(stops: [.init(color: .black, location: 0),
                                       .init(color: .black, location: 0.58),
                                       .init(color: .clear, location: 0.88)],
                               startPoint: .top, endPoint: .bottom)
            }
            SwiftlyLookCard(pill: Text("Look ausprobieren"),
                            mark: PlayTriangle(width: 8, height: 9).foregroundStyle(Theme.accent),
                            colors: .app, action: tryLooks)
                .frame(maxWidth: .infinity)
        }
    }
}

/// **A phone of 104 x 208 showing the home page in a look** (drawn by the package, in the look's own colours).
struct LookMiniPhone: View {
    let palette: LookPalette
    var delay: Double = 0

    var body: some View {
        var colors = SwiftlyLookColors.app
        colors.accent = palette.accent.mainColor
        return SwiftlyLookMiniature(colors: colors, title: Text("Start"), row: Text("Weiterschauen"),
                                    heart: Image(icon: "heart.fill", size: 10), corner: Theme.cornerCard)
    }
}

// MARK: - Thank you

/// **After the purchase: warmth, then the app.** The look's icon breathes, hearts rise
/// behind the words; the look is already on.
struct SupportGrowThanks: View {
    let name: String?
    /// Whose icon is shown: the look switched on with the purchase, or the active one.
    let look: Look
    /// Set when the purchase came from "Keep" in the looks preview.
    let keptLook: Look?
    let home: () -> Void
    let done: () -> Void

    @State private var hug = false
    @Environment(\.swiftlyLoopsStopped) private var loopsStopped

    var body: some View {
        ZStack(alignment: .top) {
            RisingHearts()
            VStack(spacing: 0) {
                Image(look.tileName)
                    .resizable()
                    .frame(width: SwiftlyPlanMetric.thanksIcon, height: SwiftlyPlanMetric.thanksIcon)
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyPlanMetric.thanksIconCorner, style: .continuous))
                    .shadow(color: SwiftlyTokens.Shadows.gift.color.color, radius: SwiftlyTokens.Shadows.gift.blur / 2, y: SwiftlyTokens.Shadows.gift.y)
                    .offset(y: hug ? -SwiftlyPlanMetric.thanksHug : 0)
                    .accessibilityLabel(Text(look.name))
                Text(title)
                    .growing(30, .bold)
                    .tracking(-0.6)
                    .foregroundStyle(Theme.font)
                    .multilineTextAlignment(.center)
                    .padding(.top, SwiftlyPlanMetric.thanksTitleTop)
                    .padding(.bottom, SwiftlyPlanMetric.thanksTitleBottom)
                    .accessibilityAddTraits(.isHeader)
                Text(message)
                    .growing(15)
                    .foregroundStyle(Theme.fontQuiet)
                    .multilineTextAlignment(.center)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                Text("Looks kannst du jederzeit im Profil wechseln.")
                    .growing(13)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    .multilineTextAlignment(.center)
                    .padding(.top, SwiftlyPlanMetric.thanksNoteTop)
                    .padding(.horizontal, SwiftlyPlanMetric.thanksNoteSide)
            }
            .padding(.horizontal, SwiftlyPlanMetric.thanksSide)
            // 150 from the top of the screen in the design; the sheet itself starts about 50
            // lower.
            .padding(.top, SwiftlyPlanMetric.thanksTop)
            .frame(maxHeight: .infinity, alignment: .top)

            VStack(spacing: SwiftlyPlanMetric.thanksButtonsGap) {
                Button { home() } label: { Text("Zeig mir meine Startseite") }
                    .buttonStyle(.play(lockedArea: Theme.raised))
                Button(SupportCopy.done.localized, action: done)
                    .buttonStyle(.secondary())
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
            .padding(.bottom, SwiftlyTokens.Spacing.md)
            .frame(maxHeight: .infinity, alignment: .bottom)
        }
        .onAppear {
            Theme.jerk(.medium)
            guard !Theme.motionReduced, !loopsStopped else { return }
            withAnimation(SwiftlyPlanMetric.hugAnimation()) { hug = true }
        }
    }

    private var title: String {
        if let name, !name.isEmpty {
            String(localized: "Danke, \(name) 🫶")
        } else {
            String(localized: "Danke 🫶")
        }
    }

    private var message: String {
        if let keptLook {
            String(localized: "Du hast Swiftly gerade beim Weitermachen geholfen. \(keptLook.name) ist an, dein Icon und Logo auch. Schau dich um.")
        } else {
            String(localized: "Du hast Swiftly gerade beim Weitermachen geholfen. Looks und Icons gehören jetzt dir. Schau dich um.")
        }
    }
}

/// **Four white hearts that rise and fade, one after the other, over and over.** The
/// design's `rise`: 4.6 s, ease-out, up 170 pt, from 60 to 100 percent size. Still when
/// motion is reduced.
private struct RisingHearts: View {
    private static let hearts: [(x: CGFloat, size: CGFloat, delay: Double)] = [
        (92, 22, 0), (272, 26, 1.2), (150, 16, 2.4), (236, 18, 3.3),
    ]
    @State private var start = Date.now

    var body: some View {
        if !Theme.motionReduced {
            GeometryReader { geometry in
                let scale = geometry.size.width / 390
                // 60 per second at most: the hearts rise for 4.6 s each, and an uncapped clock
                // holds a 120 Hz display at 120 for as long as the sheet is open.
                TimelineView(.animation(minimumInterval: 1.0 / 60)) { context in
                    let elapsed = context.date.timeIntervalSince(start)
                    ZStack(alignment: .topLeading) {
                        ForEach(Self.hearts.indices, id: \.self) { index in
                            let heart = Self.hearts[index]
                            let local = elapsed - heart.delay
                            let phase = local < 0 ? 0 : (local / 4.6).truncatingRemainder(dividingBy: 1)
                            let eased = 1 - pow(1 - phase, 3)
                            let opacity = local < 0 ? 0
                                : phase < 0.2 ? phase / 0.2 * 0.9 : 0.9 * (1 - (phase - 0.2) / 0.8)
                            Image(icon: "heart.fill", size: heart.size)
                                .font(.app(size: heart.size))
                                .foregroundStyle(Theme.font)
                                .scaleEffect(0.6 + 0.4 * eased)
                                .opacity(opacity)
                                .offset(x: heart.x * scale, y: 270 + 20 - 170 * eased)
                        }
                    }
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}
