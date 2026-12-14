import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// The downloads screen's rows for finished files no list entry claims (u2-1b):
/// "Fertige Downloads gefunden" re-offers files, "Unbekannte Dateien entfernen" cleans up the rest after a
/// native confirmation. Nothing is deleted without that confirmation.
struct DownloadOrphanBlock: View {
    let management: DownloadManager
    @State private var confirm = false

    var body: some View {
        let found = management.orphans
        if !found.offers.isEmpty || !found.unknown.isEmpty {
            VStack(alignment: .leading, spacing: Theme.rowPadV) {
                if !found.offers.isEmpty {
                    row(
                        title: "Fertige Downloads gefunden",
                        explain: "Die Dateien sind noch da, nur die Liste kennt sie nicht mehr.",
                        button: "Wieder aufnehmen", role: nil
                    ) { management.offerAgain() }
                }
                if !found.unknown.isEmpty {
                    row(
                        title: "Unbekannte Dateien entfernen",
                        explain: "Diese Dateien liegen im Download-Ordner, aber in deiner Liste fehlt der Eintrag dazu.",
                        button: "Entfernen", role: .destructive
                    ) { confirm = true }
                }
            }
            .padding(.vertical, CGFloat(SwiftlyDesignTokens.Touch.spaceTileGap))
            .swiftlyActionList(
                Text("\(found.unknown.count) Dateien löschen? Das geht nicht rückgängig."),
                isPresented: $confirm
            ) {
                Button("Löschen", role: .destructive) { management.removeUnknownFiles() }
                Button("Abbrechen", role: .cancel) {}
            }
        }
    }

    private func row(
        title: LocalizedStringKey, explain: LocalizedStringKey, button: LocalizedStringKey,
        role: ButtonRole?, action: @escaping () -> Void
    ) -> some View {
        HStack(alignment: .center, spacing: CGFloat(SwiftlyDesignTokens.Touch.spaceTileGap)) {
            VStack(alignment: .leading, spacing: 0) {
                Text(title).font(.appScaled(size: SwiftlyTokens.TypeScale.labelRowTitle.size, weight: .semibold))
                Text(explain).font(.appScaled(size: SwiftlyTokens.TypeScale.captionDefault.size, relativeTo: .footnote)).foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            Button(button, role: role, action: action).buttonStyle(.bordered)
        }
    }
}
