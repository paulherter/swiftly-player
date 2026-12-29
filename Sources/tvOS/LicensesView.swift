import SwiftUI
import SwiftlyDesign

// Settings > Open-source licenses (Apple TV).
// Left the components, right what belongs to the focused one: details, source and full text.
// The TV has no pointer and no browser, so every paragraph on the right is focusable and
// scrolling happens by moving focus, as the remote does anyway. Addresses are shown as text
// to type. The data comes from `LicenseState`, the same source as on the other platforms;
// the license wording stays English.

struct TVLicensesView: View {
    let close: () -> Void

    private enum Choice: Hashable {
        case offering
        case component(String)
    }
    private enum Place: Hashable {
        case left(Choice)
        case right(Int)
    }

    private let inventory = LicenseState.shared
    @State private var choice: Choice = .offering
    @FocusState private var place: Place?

    var body: some View {
        ZStack(alignment: .topLeading) {
            Theme.reason.ignoresSafeArea()
            HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.md) {
                left
                    .frame(width: 560, alignment: .topLeading)
                    .frame(maxHeight: .infinity, alignment: .topLeading)
                    .focusSection()
                right
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .focusSection()
            }
            .padding(.horizontal, Theme.edgePage)
            .padding(.vertical, Theme.edgeTop)
        }
        .ignoresSafeArea(edges: .horizontal)
        .defaultFocus($place, .left(.offering))
        .onChange(of: place) { _, new in
            if case let .left(w) = new { choice = w }
        }
        // Back from the text goes to the list first; only a second Back leaves the page, as in the profile.
        .onExitCommand {
            if case .right = place { place = .left(choice) } else { close() }
        }
    }

    // MARK: Left

    private var left: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Open-Source-Lizenzen")
                .font(Theme.titleLarge)
                .foregroundStyle(Theme.font)
                .padding(.leading, SwiftlyTokens.TV.Spacing.md)
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let inventory {
                        GroupsTitle(text: "Wiedergabe")
                        ForEach(inventory.components(group: "player")) { b in row(.component(b.id), b.name) }
                        row(.offering, String(localized: "Quelltext und schriftliches Angebot"))
                        Text("Frühere Versionen enthielten VLCKit und libVLC (LGPL 2.1 oder später). Das schriftliche Angebot für ihren Quelltext gilt weiter, siehe „Quelltext und schriftliches Angebot“.")
                            .font(Theme.body)
                            .foregroundStyle(Theme.fontQuiet)
                            .padding(.leading, SwiftlyTokens.TV.Spacing.md)
                            .padding(.top, SwiftlyTokens.TV.Spacing.xs)
                        group("Weitere Bausteine", inventory.components(group: "app"))
                    } else {
                        row(.offering, String(localized: "Quelltext und schriftliches Angebot"))
                    }
                }
                .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
            }
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
            // The list starts below the title and fades out in that strip, so a scrolled row never runs over it.
            .fadesUnderHeader(24)
        }
    }

    @ViewBuilder
    private func group(_ title: LocalizedStringKey, _ list: [LicenseComponent]) -> some View {
        if !list.isEmpty {
            GroupsTitle(text: title).padding(.top, SwiftlyTokens.TV.Spacing.lg)
            ForEach(list) { b in row(.component(b.id), b.name) }
        }
    }

    private func row(_ target: Choice, _ name: String) -> some View {
        SwiftlyRow(.action, name: name) { place = .right(0) }
            .focused($place, equals: .left(target))
    }

    // MARK: Right

    private var right: some View {
        let blocks = self.blocks
        return ScrollView {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                ForEach(Array(blocks.enumerated()), id: \.offset) { spot, block in
                    Button {} label: {
                        Text(verbatim: block.text)
                            .font(block.title ? Theme.rail : Theme.body)
                            .lineSpacing(5)
                            .multilineTextAlignment(.leading)
                    }
                    .buttonStyle(LicenseBlockStyle(title: block.title))
                    .focused($place, equals: .right(spot))
                }
            }
            .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
        }
        .scrollIndicators(.hidden)
        .scrollClipDisabled()
        .id(choice)
    }

    private struct Block {
        let text: String
        var title = false
    }

    private var blocks: [Block] {
        guard let inventory else {
            return [Block(text: String(localized: "Die Lizenzliste fehlt in dieser Fassung. Du findest sie auf GitHub in THIRD-PARTY-NOTICES.md."))]
        }
        switch choice {
        case .offering:
            var result: [Block] = [Block(text: inventory.offering.title, title: true)]
            for segment in inventory.offering.sections {
                result.append(Block(text: segment.title, title: true))
                result += segment.paragraphs.map { Block(text: $0) }
            }
            return result
        case let .component(id):
            guard let b = inventory.component(id: id) else { return [] }
            var result: [Block] = [
                Block(text: b.name, title: true),
                Block(text: "\(String(localized: "Fassung")): \(b.version)\n\(String(localized: "Lizenz")): \(b.spdx)\n\(String(localized: "Urheber")): \(b.author)\n\(String(localized: "Quelle")): \(b.source)"),
            ]
            if let note = b.note { result.append(Block(text: note)) }
            for file in b.texts {
                guard let text = LicenseState.text(file) else {
                    result.append(Block(text: String(localized: "Der Text fehlt in dieser Fassung.")))
                    continue
                }
                result.append(Block(text: String(localized: "Lizenztext"), title: true))
                result += LicenseState.paragraphs(from: text).map { Block(text: $0) }
            }
            return result
        }
    }
}

/// A paragraph of the full text: flat at rest, the calm fill of every row in the app when focused.
private struct LicenseBlockStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    let title: Bool

    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration, title: title)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        let title: Bool
        @Environment(\.isFocused) private var focus

        var body: some View {
            configuration.label
                .foregroundStyle(title || focus ? Theme.font : Theme.fontQuiet)
                .padding(.horizontal, SwiftlyTokens.TV.Spacing.md) // token-lint: allow licence page spacing as before, tokenised in the design wave
                .padding(.vertical, SwiftlyTokens.TV.Spacing.sm) // token-lint: allow licence page spacing as before, tokenised in the design wave
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(focus ? Theme.focusArea : Color.clear,
                            in: RoundedRectangle(cornerRadius: SwiftlyTVLook.row, style: .continuous))
                .animation(Theme.focusAnimation, value: focus)
        }
    }
}
