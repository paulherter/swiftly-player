import JellyfinKit
import SwiftUI
import SwiftlyDesign

// **Support on the profile page** (design v6 "Mix", board 2): the looks card at the top,
// the support status under it, and the pop-up on the first visit.

/// **"Make Swiftly yours": glass over the page's glow, a fan of icons, the way to the
/// looks.** The whole card is the button.
struct SupportLooks: View {
    var body: some View {
        SwiftlyLookCard(invite: IconFan(), title: Text("Wähl deinen Look"),
                        caption: Text("Looks und Icons für alle, die Swiftly am Laufen halten."),
                        pill: Text("Look ausprobieren"), chevron: Image(icon: "chevron.right", size: 11), colors: .app) {
            SupportFlow.shared.openLooks()
        }
    }
}

/// **Five icons in a fan, bobbing gently; the middle one gets a white ring now and then**
/// (the design's `bob` and `pick`).
///
/// Plain repeating animations of offset and opacity on each icon, nothing that rebuilds
/// the whole fan each frame (it used to be a 30 fps `TimelineView`).
private struct IconFan: View {
    private static let icons = [
        SwiftlyLookFanIcon(name: "LookFan-Sunset", turn: -10, drop: 12, size: 60, delay: 0),
        SwiftlyLookFanIcon(name: "LookIcon-NeonNight", turn: -4, drop: 4, size: 60, delay: 0.3),
        SwiftlyLookFanIcon(name: "LookIcon-Original", turn: 0, drop: 0, size: 70, delay: 0.6),
        SwiftlyLookFanIcon(name: "LookFan-Aurora", turn: 4, drop: 4, size: 60, delay: 0.9),
        SwiftlyLookFanIcon(name: "LookFan-Gold", turn: 10, drop: 12, size: 60, delay: 1.2),
    ]

    var body: some View {
        SwiftlyLookFan(icons: Self.icons, stopped: FanLoop.stopped, colors: .app, corner: Theme.cornerCard)
    }
}

/// Loops stand still under Reduce Motion and in the gate runs (`GATES_OUT` is set), so two still frames of a page can be compared.
private enum FanLoop {
    static var stopped: Bool { Theme.motionReduced || ProcessInfo.processInfo.environment["GATES_OUT"] != nil }
}

/// **What kind of supporter you are**, only for supporters.
struct SupporterStanding: View {
    var body: some View {
        let support = SupportModel.shared
        if support.isSupporter {
            SwiftlyPlanCard(status: Text(verbatim: title), detail: Text(verbatim: detail(since: support.supporterSince ?? .now)),
                            glyph: Image(icon: support.plan == .tip ? "cup.and.saucer.fill" : "heart.fill",
                                         size: SwiftlyPlanMetric.statusGlyph),
                            colors: .app)
                .transition(.opacity)
        }
    }

    private var title: String {
        switch SupportModel.shared.plan {
        case .monthly: String(localized: "Monatlich dabei")
        case .tip: String(localized: "Danke für den Kaffee")
        default: String(localized: "Unterstützer für immer")
        }
    }

    private func detail(since: Date) -> String {
        let day = since.formatted(.dateTime.day().month(.wide).year())
        switch SupportModel.shared.plan {
        case .monthly:
            let support = SupportModel.shared
            guard let renewsOn = support.renewsOn else {
                return String(localized: "Unterstützer seit \(day). Danke, dass du dabeibleibst.")
            }
            let date = renewsOn.formatted(.dateTime.day().month(.wide))
            if support.autoRenews == false {
                return String(localized: "Läuft bis zum \(date). Danach verlängert sich nichts, deine Extras gehen zurück auf Standard.")
            }
            if let price = support.price(.monthly) {
                return String(localized: "Verlängert sich am \(date) für \(price). Danke, dass du dabeibleibst.")
            }
            return String(localized: "Verlängert sich am \(date). Danke, dass du dabeibleibst.")
        case .tip:
            return String(localized: "Unterstützer seit \(day). Noch ein Trinkgeld freut uns immer, erwartet wird keins.")
        default:
            return String(localized: "Seit \(day). Nichts verlängert sich, deine Extras bleiben.")
        }
    }
}

// MARK: - First visit

extension View {
    /// **Once, on the first visit to the profile:** what Swiftly costs (nothing) and how it
    /// stays that way. The one ask this page shows by itself.
    /// `asks: false` keeps the same view type but never shows the sheet (the display-only profile of `FirstOpenPrewarm`).
    func supportProfileIntro(asks: Bool = true) -> some View {
        modifier(SupportProfileIntro(asks: asks))
    }
}

private struct SupportProfileIntro: ViewModifier {
    let asks: Bool
    @State private var shown = false
    /// The page depth (`GiftFlow.pagesAboveStart`) the sheet opened at: the sheet belongs to the profile.
    @State private var shownDepth = 0
    /// Once per launch, besides the stored key: if the preferences cannot be read or written (a stuck system
    /// preferences daemon), the key reads back as unset and the sheet would come back on every visit to the profile.
    @MainActor private static var shownThisLaunch = false

    func body(content: Content) -> some View {
        content
            // **The app's own flush sheet**, like every sheet that is not full height: a system
            // sheet of this height floats above the bottom edge in iOS 26, with the page
            // showing below it.
            .sheet(opened: $shown) {
                ProfileIntroPanel {
                    shown = false
                    SupportModel.shared.open()
                } later: {
                    shown = false
                }
            }
            // A page pushed over the profile while the sheet is up (Settings, a server) takes the sheet away with it:
            // it is the profile's sheet, not one to leave lying over another page.
            .onChange(of: GiftFlow.shared.pagesAboveStart) { _, now in
                guard shown, now != shownDepth else { return }
                AppLog.writeOut("[Profil] Willkommensblatt: zu, Seitentiefe \(shownDepth) -> \(now)")
                shown = false
            }
            .task {
                guard asks else { return }
                #if DEBUG
                // Proof hook (same as the Mac's other asks): `-SwiftlyNoSupportAsk` keeps it off a window capture.
                if ProcessInfo.processInfo.arguments.contains("-SwiftlyNoSupportAsk") { return }
                #endif
                // Once, and only for someone who does not support yet.
                let stored = UserDefaults.standard.bool(forKey: SupportLinks.profileIntroKey)
                // **Not in the very first session** (same rule as the gift, `GiftFlow.evaluate`): someone who just signed in
                // and opens Settings is not asked what Swiftly costs; it comes on a later launch, on the first visit.
                guard !stored, !Self.shownThisLaunch, !SupportModel.shared.isSupporter,
                      SupportModel.shared.usedBeforeThisLaunch, SupportModel.shared.launchCount >= SupportModel.introAfterLaunches else {
                    AppLog.writeOut("[Profil] Willkommensblatt: nicht gezeigt, Schlüssel \(stored), in dieser Sitzung \(Self.shownThisLaunch), schon benutzt \(SupportModel.shared.usedBeforeThisLaunch)")
                    return
                }
                // **Only while the profile is the page on top** (`GiftFlow.pagesAboveStart`): a page opened over it
                // within the wait (Settings, a server) is not covered, and no other ask is stacked on. It comes on the
                // next visit instead, since the key is set only when it shows.
                let depth = GiftFlow.shared.pagesAboveStart
                try? await Task.sleep(for: .milliseconds(450))
                let gift = GiftFlow.shared
                guard !Task.isCancelled, !SupportModel.shared.isSupporter,
                      gift.pagesAboveStart == depth, gift.stage == nil, !SupportModel.shared.presented else {
                    AppLog.writeOut("[Profil] Willkommensblatt: aufgeschoben, Seitentiefe \(depth) -> \(gift.pagesAboveStart)")
                    return
                }
                AppLog.writeOut("[Profil] Willkommensblatt: zeigt, Seitentiefe \(depth)")
                UserDefaults.standard.set(true, forKey: SupportLinks.profileIntroKey)
                Self.shownThisLaunch = true
                shownDepth = depth
                // One big ask per session: the gift, the rating and the Discord hint wait.
                gift.noteBigAsk()
                shown = true
            }
    }
}

private struct ProfileIntroPanel: View {
    let look: () -> Void
    let later: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyPlanMetric.introGap) {
            SwiftlyLookGlow(glyph: Image(icon: "heart.fill", size: SwiftlyPlanMetric.introHeart),
                            size: SwiftlyPlanMetric.introDisc, glyphSize: SwiftlyPlanMetric.introHeart, colors: .app)
            Text("Swiftly ist kostenlos.\nSo bleibt es dabei.")
                .growing(22, .semibold)
                .tracking(-0.3)
                .foregroundStyle(Theme.font)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            Text("Keine Werbung, kein Tracking, kein Konto bei uns. Swiftly entsteht offen, und wer es mag, legt etwas dazu, damit es weiterwachsen kann.")
                .growing(15)
                .foregroundStyle(Theme.fontQuiet)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: SwiftlyPlanMetric.introFactsGap) {
                fact("checkmark", accent: false, Text("Jede Funktion bleibt kostenlos, für alle."))
                fact("sparkle", accent: true, Text("Wer unterstützt, bekommt ein paar persönliche Extras als Dankeschön."))
                fact("heart.fill", accent: false, Text("Wann du magst: übers Herz auf der Startseite oder in den Einstellungen."))
            }
            .padding(.top, SwiftlyPlanMetric.introFactsTop)
            VStack(spacing: SwiftlyPlanMetric.introButtonsGap) {
                Button(action: look) { Text("Schau's dir an") }
                    .buttonStyle(.primary())
                Button(action: later) { Text("Nicht jetzt") }
                    .buttonStyle(.secondary(area: Theme.raised))
            }
            .padding(.top, SwiftlyPlanMetric.introButtonsGap)
        }
        .padding(.horizontal, Theme.sheetInset)
        .padding(.top, SwiftlyPlanMetric.introTop)
        .padding(.bottom, SwiftlyPlanMetric.introBottom)
        .frame(maxWidth: .infinity, alignment: .leading)
        .closeCorner(top: SwiftlyTokens.Spacing.xs, action: later)
    }

    private func fact(_ symbol: String, accent: Bool, _ text: Text) -> some View {
        SwiftlyPlanCard(fact: Image(icon: symbol, size: SwiftlyPlanMetric.factGlyph), text: text, accented: accent,
                        colors: .app)
    }
}
