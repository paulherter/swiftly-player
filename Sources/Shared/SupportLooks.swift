import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **What the support parts show**: the looks in their order, the five of the fan, the words.
@MainActor enum SupportLooks {
    /// The wheel from left to right, the app's own in the middle. Winter joins in its season; Halloween waits for its new icon.
    static func page(now: Date = LookClock.now) -> [Look] {
        let all: [Look] = [.emerald, .gold, .ember, .sunset, .original, .neonNight, .aurora, .ice, .silver]
        return LookSeason.winter.isActive(at: now) ? all + [.winter] : all
    }

    /// The fan on the home page and in every row "Swiftly unterstützen".
    static var fan: [Image] { [Look.ember, .sunset, .original, .neonNight, .aurora].map { picture($0) } }

    static func picture(_ look: Look) -> Image {
        #if os(iOS) && !SWIFTLY_MUSIC
        if let ready = LookTileCache.image(look.tileName) { return Image(uiImage: ready) }
        #endif
        return Image(look.tileName)
    }

    static func part(_ look: Look) -> SwiftlySupportLook {
        SwiftlySupportLook(id: look.id, name: look.name, icon: picture(look), accent: look.accent.mainColor,
                           onAccent: look.accent.onColor, tone: look.glowColor.color,
                           tint: (look.glowTint ?? look.glowColor).color)
    }

    private static var kinds: [(SupportChoice, String, String)] {
        [(.monthly, String(localized: "Monatlich"), String(localized: "im Monat")),
         (.yearly, String(localized: "Jährlich"), String(localized: "im Jahr")),
         (.lifetime, String(localized: "Für immer"), String(localized: "einmalig"))]
    }

    /// The three plans, the year only where the store has it. Prices come from the store.
    static func plans(_ support: SupportModel) -> [SwiftlySupportOption<SupportChoice>] {
        kinds.filter { support.offers($0.0) }
            .map { SwiftlySupportOption(id: $0.0, title: $0.1, detail: $0.2, price: price($0.0, support)) }
    }

    /// None where the app sells none (Swiftly Music): the page leaves the row out then.
    static func tips(_ support: SupportModel) -> [SwiftlySupportOption<SupportChoice>] {
        SupportTip.ordered.filter { SupportProductID.all.contains($0.productID) }
            .map { SwiftlySupportOption(id: .tip($0), title: "", price: price(.tip($0), support)) }
    }

    private static func price(_ choice: SupportChoice, _ support: SupportModel) -> String? {
        support.pricesReady ? support.price(choice) ?? "" : nil
    }

    /// The cinema ticket of the thank-you page. A tip says nothing about a plan; without a name "Danke" stands there.
    static func ticket(_ support: SupportModel, name: String?) -> SwiftlyTicket {
        let plan: SupportChoice? = switch support.isSupporter ? support.shownPlan : nil {
        case .monthly: .monthly
        case .yearly: .yearly
        case .lifetime: .lifetime
        case .tip, nil: nil
        }
        #if SWIFTLY_MUSIC
        let brand = SwiftlyTicketBrand.music
        #else
        let brand = SwiftlyTicketBrand.player
        #endif
        return SwiftlyTicket(brand: brand, name: name.flatMap { $0.isEmpty ? nil : $0 } ?? String(localized: "Danke"),
                             plan: plan.flatMap { chosen in kinds.first { $0.0 == chosen }?.1 },
                             date: support.isSupporter ? support.supporterSince ?? .now : .now)
    }

    static func words(name: String?) -> SwiftlySupportWords {
        let thanks = name.flatMap { $0.isEmpty ? nil : String(localized: "Danke, \($0)") } ?? String(localized: "Danke")
        return SwiftlySupportWords(
            title: String(localized: "Hilf Swiftly zu wachsen"), text: String(localized: "Dein Beitrag hält Swiftly am Laufen."),
            tips: String(localized: "Nur Danke sagen"), chooser: String(localized: "Look"),
            kinds: String(localized: "Arten zu unterstützen"), tryLook: String(localized: "Look ausprobieren"),
            terms: String(localized: "Abos verlängern sich, bis du im Apple Account kündigst"),
            restore: String(localized: "Wiederherstellen"), legal: String(localized: "Bedingungen"),
            legalLong: String(localized: "Nutzungsbedingungen"), privacy: String(localized: "Datenschutz"),
            problem: String(localized: "App Store antwortet nicht"), problemText: String(localized: "Swiftly läuft wie immer."),
            retry: String(localized: "Erneut"), retryLong: String(localized: "App Store erneut fragen"),
            close: String(localized: "Schließen"), thanks: thanks,
            already: String(localized: "Du bist Unterstützer"),
            thanksText: String(localized: "Looks und Icons gehören jetzt dir."),
            home: String(localized: "Zeig mir meine Startseite"), done: SupportCopy.done.localized)
    }
}
