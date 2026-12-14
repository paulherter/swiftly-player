import SwiftUI
import SwiftlyMusicCore

/// A quiet line above the mini player when a device did not react, is gone, or its queue could not be loaded.
/// The core only names the case and the device; the words are the host's. It goes away by itself after 5 s or on a tap.
struct ConnectNoticeBar: View {
    let connect: ConnectModel

    var body: some View {
        Group {
            if let notice = connect.notice {
                Button { connect.dismissNotice() } label: {
                    Text(verbatim: Self.words(notice))
                        .growing(Theme.bodyStep)
                        .foregroundStyle(Theme.font)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 16)   // token-lint: allow notice capsule inset, no token yet
                        .padding(.vertical, 10)     // token-lint: allow notice capsule inset, no token yet
                        .background(Theme.raised, in: Capsule())
                        .overlay { Capsule().strokeBorder(Theme.margin, lineWidth: 1) }
                }
                .buttonStyle(Theme.PressButton())
                .padding(.horizontal, Theme.edgeSpacing)
                .transition(Motion.notice)
                .task(id: notice) {
                    try? await Task.sleep(for: .seconds(5))
                    if !Task.isCancelled { connect.dismissNotice() }
                }
            }
        }
        .animation(Motion.noticeEase, value: connect.notice)
    }

    private static func words(_ notice: ConnectNotice) -> String {
        switch notice {
        case .notResponding(let device): String(localized: "\(device) antwortet nicht.")
        case .goneQueueReady(let device): String(localized: "\(device) ist weg. Die Musik wartet hier.")
        case .queueNotLoaded(let device): String(localized: "Die Warteschlange von \(device) ging nicht auf.")
        case .takenOver(let device): String(localized: "Auf \(device) läuft jetzt etwas anderes. Deine Musik wartet hier.")
        case .serverNotReachable(let device): String(localized: "\(device) kommt nicht an deinen Server.")
        case .nothingToPlay(let device): String(localized: "Spiel zuerst etwas, dann geht es auf \(device) weiter.")
        case .sonosNotPossible(let device): String(localized: "Mit dieser Anmeldung geht \(device) nicht.")
        }
    }
}
