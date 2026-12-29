import JellyfinKit
import StoreKit
import SwiftUI
import SwiftlyDesign

// **"Help Swiftly grow": the support page** on iPhone (a sheet), Mac and wide iPad (a window), and its thank-you page. The
// drawing is the package's (`SwiftlySupportOffer`, `SwiftlySupportThanks`), shared with Swiftly Music; here are the looks,
// the words, the prices and the purchase.
//
// The rules from App Review shape it: nothing is preselected, nothing is locked, closing is always there, and the
// subscription terms stand on the page itself. The purchase is `SupportModel.buy`; prices come from the App Store.

struct SupportGrowPage: View {
    let model: AppModel
    /// The room of the app's window: enough of it, and the page is a window over the app instead of a sheet.
    let room: CGSize

    @Environment(\.dismiss) private var close
    @Environment(\.openURL) private var openURL
    @Environment(\.purchase) private var purchase
    /// Nothing is preselected: choosing is the person's first step.
    @State private var chosen: SupportChoice?
    @State private var looks: [Look]
    @State private var shown: [SwiftlySupportLook]
    @State private var wheel: SwiftlyLookWheelState

    private var support: SupportModel { .shared }
    private var flow: SupportFlow { .shared }
    private var window: Bool { SwiftlySupportPageMetric.isWindow(in: room) }

    init(model: AppModel, room: CGSize) {
        self.model = model
        self.room = room
        let looks = SupportLooks.page()
        _looks = State(initialValue: looks)
        _shown = State(initialValue: looks.map(SupportLooks.part))
        // The page opens on the app's own icon, or on the look the person wants to keep.
        let first = flowLook(in: looks) ?? looks.firstIndex(of: .original) ?? 0
        _wheel = State(initialValue: SwiftlyLookWheelState(count: looks.count, start: first))
    }

    var body: some View {
        SwiftlySupportStage(window: window, looks: shown, wheel: wheel, done: support.showsDone) {
            offer
        } thanks: {
            thanks
        }
        .appParts()
        .closeCorner(area: Theme.scrimButton, top: SwiftlyTokens.Spacing.xs, symbolSize: 12, enabled: support.purchasing == nil) { close() }
        .modifier(SupportFrame(size: window ? SwiftlySupportPageMetric.window : SwiftlySupportPageMetric.isSheet(in: room) ? SwiftlySupportPageMetric.sheet : nil))
        // A running purchase finishes on the page, not behind it.
        .interactiveDismissDisabled(support.purchasing != nil)
        .presentationBackground(Theme.reason)
        .task { await support.loadProducts() }
        #if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
        .onAppear { if !support.showsDone { ReceiveRun.shared.start() } }
        .onDisappear { ReceiveRun.shared.close() }
        #endif
        .onChange(of: support.showsThanks) { _, on in if on { Theme.jerk(.medium) } }
    }

    // MARK: Offer

    @ViewBuilder private var offer: some View {
        #if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
        SwiftlySupportCodeOffer(window: window, looks: shown, wheel: wheel, words: SupportLooks.words(name: model.session?.userName),
                                scan: ShareWords.scan, state: ReceiveRun.shared.shown, act: actions)
        #else
        plansOffer
        #endif
    }

    private var actions: SwiftlySupportActions {
        SwiftlySupportActions(tryLook: { id in flow.openLooks(looks.first { $0.id == id }) },
                              leafed: { Theme.jerk(.lightweight) }, picked: { Theme.jerk(.lightweight) },
                              retry: retry, restore: { Task { await support.restore() } },
                              terms: { openURL(SupportLinks.termsURL) },
                              privacy: { openURL(SupportLinks.privacyURL) })
    }

    private var plansOffer: some View {
        SwiftlySupportOffer(window: window, looks: shown, wheel: wheel, words: SupportLooks.words(name: model.session?.userName),
                            plans: SupportLooks.plans(support), tips: SupportLooks.tips(support), chosen: $chosen, locked: support.purchasing != nil,
                            failed: support.pricesUnavailable, notice: support.notice?.text,
                            icon: { Image(icon: $0, size: $1) },
                            act: actions) {
            Button {
                guard let chosen else { return }
                buy(chosen)
            } label: {
                buyLabel
            }
            .buttonStyle(.primary(lockedArea: Theme.raised, size: .large))
            .disabled(chosen == nil || support.purchasing != nil || !support.pricesReady)
            .accessibilityAddTraits(support.purchasing != nil ? .updatesFrequently : [])
        }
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
            case .yearly:
                Text("Für \(support.price(.yearly) ?? "") im Jahr unterstützen")
            case .lifetime:
                Text(String(format: SupportCopy.supportWithPrice.localized, support.price(.lifetime) ?? ""))
            case let .tip(tip):
                Text("Mit \(support.price(.tip(tip)) ?? "") Danke sagen")
            }
        }
    }

    // MARK: Thank you

    private var thanks: some View {
        // The look switched on with the purchase, else the icon the person looked at last.
        let place = flow.keptWithPurchase.flatMap { looks.firstIndex(of: $0) } ?? wheel.chosen
        let words = SupportLooks.words(name: model.session?.userName)
        return SwiftlySupportThanks(window: window, looks: shown, chosen: place, ticket: SupportLooks.ticket(support, name: model.session?.userName),
                                    title: support.showsThanks ? words.thanks : words.already,
                                    text: support.isSupporter ? words.thanksText : words.text) {
            Button { flow.goHome() } label: { Text(verbatim: words.home) }
                .buttonStyle(.primary(lockedArea: Theme.raised, size: .large))
            Button { close() } label: { Text(verbatim: words.done) }
                .buttonStyle(.secondary(size: .large))
        }
    }

    // MARK: Actions

    private func buy(_ choice: SupportChoice) {
        guard support.purchasing == nil else { return }
        Theme.jerk(.medium)
        Task { await support.buy(choice, with: { try await purchase($0) }) }
    }

    /// "Ask the App Store again".
    private func retry() {
        #if DEBUG
        support.forcePricesUnavailable = false
        #endif
        #if SWIFTLY_SHARE && SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
        ReceiveRun.shared.start()
        #endif
        Task { await support.loadProducts(retry: true) }
    }
}

/// The look a "Keep" is waiting with, as a place in the wheel.
@MainActor private func flowLook(in looks: [Look]) -> Int? {
    let tried = SupportFlow.shared.trying.palette.look
    return tried == .original ? nil : looks.firstIndex(of: tried)
}

/// A sheet on the phone; on a Mac and a wide iPad a window of its own size.
private struct SupportFrame: ViewModifier {
    /// The page's own size on an iPad and the Mac; none on a phone, where it is a full sheet.
    let size: CGSize?

    func body(content: Content) -> some View {
        if let size {
            // The iPad gives the window a little more height than asked for; the page fills it.
            content
                .frame(minWidth: size.width, idealWidth: size.width, maxWidth: .infinity,
                       minHeight: size.height, idealHeight: size.height, maxHeight: .infinity)
                .presentationSizing(.fitted)
                .presentationDragIndicator(.hidden)
                .presentationCornerRadius(SwiftlyCorner.area)
        } else {
            content
                .presentationDetents([.large])
                .presentationDragIndicator(.visible)
                .presentationCornerRadius(Theme.cornerSheet)
        }
    }
}
