import SwiftUI
import SwiftlyDesign

/// The rows of the settings pages.
///
/// Layout taken verbatim from the iPhone version: flat rows with hairlines,
/// groups separated only by whitespace and a small tracked title. No cards,
/// which would look foreign next to our flat surfaces.
///
/// Only what concerns the pointer differs: rows are 44 instead of 52 tall,
/// they light up on hover, and the value list expands in place instead of
/// appearing as a sheet from below.

/// **A group as its own surface.**
///
/// It used to carry its rows edge to edge between two hairlines, the older
/// style from before the card look. Decided together with iPhone and iPad: the
/// card delimits the group without whitespace and is the form people know
/// from the device.
///
/// **It is the one exception to "at most one filled surface per page".** A
/// settings page has no main subject and no white main button; the rule
/// protects that button's message, and where there is none it protects
/// nothing.
struct CardView<ContentBody: View>: View {
    @ViewBuilder let content: ContentBody

    var body: some View {
        // Design: group surface, radius.card, padding 4 (rows inside have their own row padding).
        VStack(spacing: 0) { content }
            .padding(SwiftlyTokens.Spacing.xs)
            .background(Theme.groupsArea,
                        in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
    }
}

/// **Normal case, not uppercase.**
///
/// It used to be 11 pt, uppercase, tracked at 1.2 and in its own "white 40%",
/// the iOS 6 pattern Apple has not used for years. In the TV app a group is
/// simply headed "Automatic Playback": the same size as a row heading, in a
/// muted tone, in normal case.
///
/// And 11 pt was the smallest size in the app, above a group whose rows use
/// 15, so the heading was quieter than what it heads.
struct GroupsTitle: View {
    let text: LocalizedStringKey
    var body: some View {
        Text(text)
            .font(Theme.section)
            .tracking(-0.2)
            .foregroundStyle(Theme.font)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The hairline between rows of a group: inset by row padding + icon column + gap 12.
struct GroupLine: View {
    var body: some View {
        Rectangle().fill(Color.white.opacity(0.07)).frame(height: 1)
            .padding(.leading, Theme.rowPadH + Theme.rowIconWidth + 12)
    }
}

// Custom controls are just "button" to VoiceOver at first. The following
// modifiers say what each one is, with the same care the iPhone version
// gives its components.

/// The value list. On iPhone a sheet from below; here it expands **under the
/// row**. "A choice stays in place", the same rule as for the season pill and
/// the More list.
struct ValuesList<E: Identifiable>: View {
    let entries: [E]
    let label: (E) -> String
    let isSelected: (E) -> Bool
    let select: (E) -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(entries) { entryRecord in
                ValueSelectionRow(text: label(entryRecord),
                              selected: isSelected(entryRecord)) { select(entryRecord) }
            }
        }
        .padding(.vertical, SwiftlyTokens.Spacing.xs)
        .padding(.leading, SwiftlyTokens.Spacing.xl * 2)
        // One step above the card: in dark mode depth goes upward.
        .background(Theme.area)
        .overlay(alignment: .bottom) { SwiftlySheetLine() }
    }
}

// lint-components: allow own hover/press visual, no package part mode yet (see report)
private struct ValueSelectionRow: View {
    let text: String
    let selected: Bool
    let pick: () -> Void

    @State private var hovers = false

    var body: some View {
        Button(action: pick) {
            // **Selected means white, not accent.** A choice among siblings is a
            // ranking, and rank is carried by tone and fill. The accent used to be on
            // text and checkmark.
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Text(verbatim: text)
                    .font(Theme.body)
                    .foregroundStyle(selected ? Theme.font : Theme.fontQuiet)
                Spacer(minLength: 0)
                if selected {
                    Image(icon: "checkmark")
                        .font(Theme.listTitle)
                        .foregroundStyle(Theme.font)
                        .frame(width: 14)
                }
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.md)
            .frame(height: Theme.rowHeight)
            .background(hovers ? Theme.hoverArea : .clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .onHover { hovers = $0 }
        .animation(Theme.timeFloat, value: hovers)
        // Which value applies used to depend on tone and checkmark, neither of which
        // VoiceOver sees. The neighboring components already set the same trait.
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }
}

/// Header of a subpage: back arrow and title side by side.
///
/// On iPhone these are two things, an arrow at the top left and the title in
/// the content. A window has no swipe back, so the arrow must be visible and
/// hittable; side by side it reads as one line.
struct SubpageHeader: View {
    var title: LocalizedStringKey = ""
    /// **When the title comes from the server.** A genre is called what it is
    /// called and must not go through the translation table: "Action" as a key
    /// might hit something entirely different there.
    var name: String? = nil
    let back: () -> Void

    var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            // **No arrow of its own:** ‹ › stand fixed above every page (`NavArrows` in
            // `MainView`). `back` stays for Escape and the pages that close themselves.
            Group {
                if let name { Text(verbatim: name) } else { Text(title) }
            }
                .font(Theme.titleLarge)
                .tracking(Theme.lockTitle)
                .foregroundStyle(Theme.font)
                // **A server-provided name has no length limit.** Without `lineLimit`, a
                // long library or server name in 28 bold wrapped over three lines and pushed
                // the page below away. It now shrinks instead of pushing, the same solution
                // as on the detail pages.
                .lineLimit(1)
                .minimumScaleFactor(0.62)
            Spacer(minLength: 0)
        }
    }
}

/// The page title of the Mac pages: 30 bold, tracking -0.5, with the gap to the content below.
struct MacPageTitle: View {
    let text: LocalizedStringKey
    var bottom: CGFloat = 18

    var body: some View {
        Text(text)
            .font(.swiftly(SwiftlyTokens.TypeScale.titleLarge))
            .tracking(-0.5)
            .foregroundStyle(Theme.font)
            .padding(.bottom, bottom)
            .accessibilityAddTraits(.isHeader)
    }
}
