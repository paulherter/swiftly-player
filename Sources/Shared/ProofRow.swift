import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// The line under the play button: rating, age rating, and last the playback mark ("Umgewandelt" only when the server
/// converts; Direct Play, the normal case, shows no chip).
///
/// It used to sit above the button, together with year, runtime and genres in two
/// lines, which was overloaded. Year and runtime now sit in the hero image; only
/// what concerns playback stays here.
///
/// **The playback mark stands last, because its width is the only one that is not known while the row waits.** It
/// settles as "Direct Play" or as a hint ("Transcode", ...), words of different widths, and a chip with chips to its
/// right moved them when it settled. Stars and age rating are known from the title in hand (`expectedRating`,
/// `expectedAge`), so they keep their place and width; nothing stands to the right of the mark that could move.
// lint-components: allow playback-proof chip line (skeleton chips, ratings, share); the package chip is used inside, no line part exists
struct ProofRow: View {
    /// **The chips are not known yet.** The row then stands as skeleton chips with the size of the real ones, and
    /// turns into the real chips in the same frame, in place: no fade, no slide, no shift of what is next to them.
    var waiting = false
    var directPlayFlag: Bool = false
    var hint: String?
    var rating: Double?
    /// The stars as the core words them ("8,1"); wins over `rating`.
    var ratingText: String? = nil
    var sharing: String?
    /// **A free proof instead of the playback plan.**
    ///
    /// Nobody knows how a title will play that the own server doesn't have at all; on
    /// the Seerr page the status stands at this spot instead. Before, the same line
    /// stood there a second time, with the same numbers: icon 11 semibold, word 13
    /// medium, spacing 6 and 8. If someone changes a size, two lines drift apart that
    /// should look the same side by side.
    var own: (symbol: String, word: String, color: Color)?
    var body: some View {
        // Small quiet badges (the package's tinted badge), as in v1.1.1: stars, age rating, playback mark.
        // While waiting, the playback mark keeps its place, invisible, so nothing moves when it arrives.
        HStack(spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.sm)) {
            ForEach(facts) { fact in
                SwiftlyBadge(.tinted, fact.text, icon: fact.glyph, tint: tint(fact.tone))
            }
            if waiting {
                SwiftlyBadge(.tinted, String(localized: "Umgewandelt")).hidden()
            }
            Spacer(minLength: 0)
        }
    }

    private func tint(_ tone: SwiftlyFact.Tone) -> Color {
        switch tone {
        case .quiet: SwiftlyTokens.Colors.textSecondary.color
        case .ok: SwiftlyTokens.Colors.accentSelection.color
        case .warning: SwiftlyTokens.Colors.stateWarning.color
        }
    }

    private var facts: [SwiftlyFact] {
        let age = sharing.map { Self.ageWords($0) }
        var facts: [SwiftlyFact] = []
        if let ratingText { facts.append(SwiftlyFact(glyph: Image(icon: "star.fill", size: SwiftlyPartsTheme.tvSpaced(SwiftlyPartsTheme.factsGlyph)), text: ratingText)) }
        else if let rating, !waiting {
            facts.append(SwiftlyFact(glyph: Image(icon: "star.fill", size: SwiftlyPartsTheme.tvSpaced(SwiftlyPartsTheme.factsGlyph)),
                                     text: SwiftlyCore.ratingText(value: rating, language: AppCore.language)))
        }
        if let age { facts.append(SwiftlyFact(text: age)) }
        if waiting { return facts }
        if let own {
            facts.append(SwiftlyFact(glyph: Image(icon: own.symbol, size: SwiftlyPartsTheme.tvSpaced(SwiftlyPartsTheme.factsGlyph)), text: own.word, tone: .quiet))
        } else if !directPlayFlag, hint != nil {
            // **The normal case says nothing.** Direct Play used to stand here as a turquoise chip on every title; the
            // chip only speaks when the server has to convert, quietly, with the settings' own word.
            facts.append(SwiftlyFact(text: String(localized: "Umgewandelt"), tone: .quiet))
        }
        return facts
    }

    /// The age rating as the badge words it: a plain number reads "ab 12".
    private static func ageWords(_ rating: String) -> String {
        // The core decides whether it reads "ab N"; only the wording stays here.
        guard let badge = SwiftlyCore.ruleAgeBadge(raw: rating) else { return rating }
        return badge.fromAge ? String(localized: "ab \(badge.text)") : badge.text
    }
}
