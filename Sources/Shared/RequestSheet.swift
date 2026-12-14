import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// **The request sheet, like Seerr's own dialog** and in the app's own sheet shell: heading, the season
/// rows to tick (a series) or just the title (a film), the quota line, one text action, "Abbrechen".
///
/// **It opens complete.** Every row stands from the first frame and rides up with the card: the core
/// reads an administrator's quality and folder choices with the title page and, if they are not there
/// yet, gives the rows at their final size with an empty value. Only values and the quota line (whose
/// space is reserved) fill in later; no row is ever inserted while the card slides. A refusal from
/// Seerr is shown in the sheet in its own words, never as "session invalid".
// lint-components: allow flow host: draws the package sheet from the core's request flow
struct RequestSheet: View {
    let flow: SeerrTitleFlow

    @State private var qualityOpen = false
    @State private var folderOpen = false

    private var sheet: SwiftlyCore.SeerrSheetInfo { flow.sheet }

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: Binding(get: { flow.sheetOpen }, set: { if !$0 { flow.close() } })) {
                content
            }
            .overlay { choice }
    }

    @ViewBuilder
    private var content: some View {
        SwiftlySheetTitle(text: Text(verbatim: sheet.title))

        if !sheet.rows.isEmpty {
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(sheet.rows) { row in seasonRow(row) }
                }
            }
            .frame(height: min(CGFloat(sheet.rows.count) * SwiftlyTokens.Size.rowPick, SwiftlyPartsTheme.sheetListMax))
            .scrollIndicators(.hidden)
            .swiftlySheetListFade()
        }

        if let four = sheet.fourK {
            adminRow(label: four.label) {
                SwiftlySwitch(Binding(get: { sheet.fourK?.on ?? false }, set: { flow.setFourK($0) }))
                    // **The switch must not stretch the card.** `ToggleSwitch` takes all the height it is offered
                    // for its hit area; in the card's column that was the whole screen, so the card jumped to nearly full
                    // height when the 4K row arrived and everything below it (quality, folder) arrived with a jump.
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        if let quality = sheet.quality {
            choiceRow(quality) { qualityOpen = true }
        }
        if let folder = sheet.folder {
            choiceRow(folder) { folderOpen = true }
        }

        // The line's space is there while it can still fill in (reading or showing a line, or the
        // refusal): it fills in without moving the buttons. Without a limit nothing will ever come
        // into it, and an empty reserve was a dead gap above the action.
        if sheet.quotaLoading || sheet.quotaLine != nil || sheet.error != nil {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                QuotaLine(text: sheet.quotaLine, warning: sheet.quotaWarning)
                if let error = sheet.error {
                    Text(verbatim: error)
                        .font(Theme.small)
                        .foregroundStyle(Theme.warning)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityIdentifier("request-error")
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .padding(.top, sheet.rows.isEmpty ? 0 : SwiftlyTokens.Spacing.md)
            .padding(.bottom, SwiftlyTokens.Spacing.md)
        }

        SwiftlySheetLine()
        Button {
            Task { await flow.confirm() }
        } label: {
            Text(verbatim: sheet.primary.text)
                .font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size, weight: .semibold))
                .foregroundStyle(sheet.primary.enabled ? Theme.accent : Theme.fontVeryQuiet)
                .frame(maxWidth: .infinity, minHeight: SwiftlyTokens.Size.rowPick)
        }
        .buttonStyle(Theme.PressRow())
        .disabled(!sheet.primary.enabled)
        .accessibilityIdentifier("request-confirm")
        // The family's end: the cancel row on a touch screen, nothing on the Mac, whose menu closes with a click beside it
        // or Esc like every other one there (the row made it a touch card in a window).
        SwiftlySheetEnd { flow.close() }
    }

    private func seasonRow(_ row: SwiftlyCore.SeerrSeasonRowInfo) -> some View {
        Button {
            guard row.selectable else { return }
            flow.toggle(row.number)
        } label: {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Text(verbatim: row.title)
                    .font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size))
                    .foregroundStyle(row.selectable ? Theme.font : Theme.fontVeryQuiet)
                if let episodes = row.episodes {
                    Text(verbatim: "· \(episodes)").font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                }
                Spacer(minLength: 8)
                if row.selectable {
                    // Round like the Downloads edit mode's pick circle.
                    Image(icon: row.selected ? "checkmark.circle.fill" : "circle", size: 20)
                        .partFont(SwiftlyTokens.TypeScale.headingRail)
                        .foregroundStyle(row.selected ? Theme.accent : Theme.fontVeryQuiet)
                } else {
                    // What is already there or on its way says so in the row's end.
                    Text(verbatim: row.badge.word.isEmpty ? row.badge.line : row.badge.word)
                        .font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
                }
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .frame(minHeight: SwiftlyTokens.Size.rowPick)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .accessibilityLabel(Text(verbatim: row.title))
        .accessibilityAddTraits(row.selected ? .isSelected : [])
    }

    private func adminRow(label: String, @ViewBuilder trailing: () -> some View) -> some View {
        HStack {
            Text(verbatim: label).font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size)).foregroundStyle(Theme.font)
            Spacer(minLength: 8)
            trailing()
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .frame(minHeight: SwiftlyTokens.Size.rowPick)
    }

    private func choiceRow(_ row: SwiftlyCore.SeerrChoiceRow, open: @escaping () -> Void) -> some View {
        // A reserved row (choices still being read) stands but does not open an empty list.
        Button { if !row.options.isEmpty { open() } } label: {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                Text(verbatim: row.label).font(.app(size: SwiftlyTokens.TypeScale.bodyDefault.size)).foregroundStyle(Theme.font)
                Spacer(minLength: 8)
                Text(verbatim: row.value).font(Theme.small).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                Image(icon: "chevron.right", size: 11).font(.app(size: SwiftlyTokens.TypeScale.labelIndex.size)).foregroundStyle(Theme.fontVeryQuiet)
            }
            .padding(.horizontal, Theme.edgeSpacing)
            .frame(minHeight: SwiftlyTokens.Size.rowPick)
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
    }

    /// The pick lists for quality and folder (the app's own selection sheet).
    private var choice: some View {
        ZStack {
            SwiftlySheet(opened: $qualityOpen, title: "Qualität",
                           entries: sheet.quality?.options ?? [],
                           label: { $0.name }, isSelected: { $0.id == sheet.quality?.selected },
                           select: { flow.chooseQuality($0.id) })
            SwiftlySheet(opened: $folderOpen, title: "Ordner",
                           entries: sheet.folder?.options ?? [],
                           label: { $0.name }, isSelected: { $0.id == sheet.folder?.selected },
                           select: { flow.chooseFolder($0.id) })
        }
    }
}
