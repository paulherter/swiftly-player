#if DEBUG
import SwiftUI

/// **A bare screen for driving the shared bottom sheet and the queue pane with real touches (UI test), DEBUG only.**
/// Launch argument `-BlattHarness sheet|queue`; `-BlattLog <file>` makes `BlattMeter` write its lines.
/// No account, no network: the sheet is a `SelectionSheet`, the queue the stand-in source of `DebugNowPlaying`.
struct BlattHarness: View {
    enum Kind: String { case sheet, queue }
    static var requested: Kind? { UserDefaults.standard.string(forKey: "BlattHarness").flatMap(Kind.init(rawValue:)) }

    struct Choice: Identifiable { let id: Int; let name: String }

    let kind: Kind
    @State private var open = false
    @State private var picked = 1
    @State private var source: NowPlayingSource? = BlattHarness.requested == .queue ? DebugNowPlaying.make() : nil
    private let choices = (1...9).map { Choice(id: $0, name: "Sortierung \($0)") }

    init(kind: Kind) {
        self.kind = kind
        // The hooks must stand before the first frame of the shared views, or their first values are missed.
        MainActor.assumeIsolated { BlattMeter.shared.install() }
    }

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            switch kind {
            case .sheet:
                Button("Blatt öffnen") { open = true }
                    .accessibilityIdentifier("blatt-open")
                    .padding(40)
                SelectionSheet(opened: $open, title: "Sortieren nach", entries: choices, label: \.name,
                               isSelected: { $0.id == picked }, select: { picked = $0.id })
            case .queue:
                if let source {
                    QueuePane(now: source, active: true)
                        .frame(height: 420)
                        .frame(maxHeight: .infinity, alignment: .top)
                        .padding(.top, 80)
                }
            }
        }
    }
}
#endif
