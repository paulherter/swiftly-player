import SwiftUI
import SwiftlyMusicCore

/// **"Wird geholt"** (draft 9 `wird-geholt`): one list, sorted by the core (running, being sorted in, queued, awaiting
/// approval, failed, finished). The state stands in the second line, in its colour; the ring on the right starts, stops
/// or asks again. Empty: one sentence and "Suchen". DroppedNeedle not answering: one sentence and "Nochmal versuchen".
struct FetchingScreen: View {
    let bottomClearance: CGFloat
    let back: () -> Void

    @Environment(\.musicPush) private var push
    @Environment(\.sectionSelection) private var selection
    @Environment(\.horizontalSizeClass) private var sizeClass
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let part = dropped.part
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if part.connection == .unreachable {
                    message(String(localized: "DroppedNeedle ist gerade nicht erreichbar. Was schon geholt wird, läuft dort weiter."),
                            button: String(localized: "Nochmal versuchen")) { dropped.refresh() }
                } else if part.downloads.isEmpty {
                    message(String(localized: "Gerade wird nichts geholt. Such einen Künstler und tipp auf den Pfeil."),
                            button: String(localized: "Suchen")) {
                        selection?.wrappedValue = .search
                        back()
                    }
                } else {
                    ForEach(part.downloads, id: \.key) { row in
                        HolenRow(key: row.key, title: row.title, line: row.artist, imageUrl: row.imageUrl) { open(row) }
                    }
                    Text("Was fertig ist, steht danach ganz normal in deiner Bibliothek. Fertige Zeilen verschwinden hier nach einem Tag.")
                        .growing(Theme.captionDefaultStep)
                        .foregroundStyle(Theme.fontQuiet)
                        .padding(.horizontal, Theme.edgeSpacing)
                        .padding(.top, 20)   // token-lint: allow draft 9 list to footnote
                }
            }
            .padding(.top, 8)   // token-lint: allow under the subpage header
            // Regular width (iPad): centred at the read width, as the other subpages.
            .musicReadColumn(wide: Theme.isWide(sizeClass))
            .padding(.bottom, bottomClearance)
        }
        .scrollIndicators(.hidden)
        .fadingUnderSubpageHeader(title: String(localized: "Wird geholt")) { back() }
        .background(Theme.reason.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.2), value: part.downloads.map(\.key))   // token-lint: allow rows come and go
    }

    private func message(_ text: String, button: String, action: @escaping () -> Void) -> some View {
        VStack(spacing: 16) {   // token-lint: allow text to button, no token yet
            Image(icon: "arrow.down.circle", size: 34)
                .font(Theme.glyphEmpty)
                .foregroundStyle(Theme.fontQuiet)
            Text(verbatim: text)
                .growing(Theme.bodyStep)
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
            Button(action: action) { Text(verbatim: button) }
                .buttonStyle(PrimaryButtonStyle(stretches: false))
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, Theme.edgeSpacing + 12)   // token-lint: allow draft 9 empty text width
        .padding(.top, 96)   // token-lint: allow optical centre of an empty page, no token yet
    }

    private func open(_ row: DnDownloadRow) {
        guard row.kind != .song else { return }
        if case .inLibrary(let id?) = row.state { push(.album(id: id)) } else { push(.outsideAlbum(key: row.key)) }
    }
}

/// The pinned row of Bibliothek while something is being fetched ("4 Titel · 1 wartet auf Freigabe").
struct FetchingPinnedRow: View {
    let part: DnPart

    var body: some View {
        PinnedLine(title: String(localized: "Wird geholt"), line: line) {
            ZStack {
                Theme.area
                HolenRingFace(state: part.running > 0 ? .downloading(percent: 62, etaSeconds: nil) : part.waiting > 0 ? .awaitingApproval : .failed(reason: .other(text: "")))
            }
        }
    }

    private var line: String {
        let total = Int(part.running + part.waiting + part.failed)
        var parts = [String(localized: "\(total) Titel")]
        if part.waiting > 0 { parts.append(String(localized: "\(Int(part.waiting)) wartet auf Freigabe")) }
        if part.failed > 0 { parts.append(String(localized: "\(Int(part.failed)) fehlgeschlagen")) }
        return parts.joined(separator: " · ")
    }
}
