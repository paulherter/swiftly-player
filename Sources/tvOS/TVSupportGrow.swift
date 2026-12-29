import JellyfinKit
import StoreKit
import SwiftUI
import SwiftlyDesign

// **"Help Swiftly grow" on Apple TV** (the counterpart of `Sources/Shared/SupportGrowSheet.swift`): the package's page for a
// television. Nothing is preselected; a press on a plan or a tip asks the App Store, whose dialog is the confirmation. Back
// closes, not while a purchase runs. Purchases run through `SupportModel` (StoreKit 2).
//
// The legal links of the iPhone page are not here: Apple TV has no browser. The terms are part of the page, "Restore" stays.

struct TVSupportGrowView: View {
    let model: AppModel
    let close: () -> Void

    @Environment(\.purchase) private var purchase
    private let looks = SupportLooks.page()
    /// The remote leafs through looks on the looks page; here the app's own (or the worn one) stands still.
    @State private var wheel: SwiftlyLookWheelState

    private var support: SupportModel { .shared }
    private var flow: SupportFlow { .shared }
    private var busy: Bool { support.purchasing != nil }

    init(model: AppModel, close: @escaping () -> Void) {
        self.model = model
        self.close = close
        let looks = SupportLooks.page()
        _wheel = State(initialValue: SwiftlyLookWheelState(count: looks.count, start: looks.firstIndex(of: .original) ?? 0))
    }

    var body: some View {
        let shown = looks.map(SupportLooks.part), words = SupportLooks.words(name: model.session?.userName)
        SwiftlySupportStage(window: true, looks: shown, wheel: wheel, done: support.showsDone) {
            SwiftlySupportTVOffer(icons: SupportLooks.fan, look: shown[wheel.chosen], words: words, plans: SupportLooks.plans(support),
                                  tips: SupportLooks.tips(support), status: busy ? String(localized: "Warte auf den App Store") : support.notice?.text,
                                  locked: busy, failed: support.pricesUnavailable,
                                  act: SwiftlySupportActions(tryLook: { _ in close(); GiftFlow.shared.openLooks() }, leafed: {}, picked: {},
                                                             retry: retry, restore: { Task { await support.restore() } }, terms: {}, privacy: {})) { buy($0) }
        } thanks: {
            SwiftlySupportThanks(window: true, looks: shown, chosen: flow.keptWithPurchase.flatMap { looks.firstIndex(of: $0) } ?? wheel.chosen,
                                 ticket: SupportLooks.ticket(support, name: model.session?.userName), title: support.showsThanks ? words.thanks : words.already, text: support.isSupporter ? words.thanksText : words.text) {
                SwiftlySupportTVButton(words.home) { flow.goHome() }
                SwiftlySupportTVButton(words.done, action: close)
            }
            .focusSection()
        }
        .appParts()
        .ignoresSafeArea()
        .tint(Theme.accent)
        .task { await support.loadProducts() }
        .onExitCommand { if !busy { close() } }
    }

    private func buy(_ choice: SupportChoice) {
        guard !busy else { return }
        Task { await support.buy(choice, with: { try await purchase($0) }) }
    }

    private func retry() {
        #if DEBUG
        support.forcePricesUnavailable = false
        #endif
        Task { await support.loadProducts(retry: true) }
    }
}

/// The status line on the profile for a supporter: what kind of support, since when.
struct TVSupportStatusEntry: View {
    var body: some View {
        let support = SupportModel.shared
        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
            Image(icon: "heart.fill")
                .foregroundStyle(Theme.accent)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                Text(title(support.shownPlan))
                if let since = support.supporterSince {
                    Text(since, format: .dateTime.day().month(.wide).year())
                        .font(Theme.small)
                        .foregroundStyle(Theme.fontQuiet)
                }
            }
            Spacer(minLength: 0)
        }
        .font(.app(size: 30, weight: .medium))  // lint-components: allow tv type role pending (Design)
        .foregroundStyle(Theme.font)
        .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
        .frame(height: Theme.rowsHeight + 10)
        .accessibilityElement(children: .combine)
    }

    private func title(_ plan: SupportPlan?) -> LocalizedStringKey {
        switch plan {
        case .monthly: "Monatlich"
        case .yearly: "Jährlich"
        case .lifetime: "Für immer"
        default: "Einfach Danke ☕"
        }
    }
}
