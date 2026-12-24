import SwiftUI
import UIKit

/// **Home to a title page and back, as one movement.** The push itself stays instant (`MainView.stack`): SwiftUI's own
/// change fades both pages at once and the brightness dips, and the system zoom is only that cross-fade on tvOS. Here a
/// still of the page being left lies over the one that is already there, fully drawn, and fades out. The hero stands at the
/// same place on both pages, so it stays put and only the rows below it change (`entersAfterHeader` lifts the new ones).
///
/// The still takes no focus and no input. A second press on the way takes a new still of what is on screen, so nothing jumps.
@MainActor @Observable final class PageHandover {
    fileprivate struct Still { let id = UUID(); let view: UIView }
    fileprivate private(set) var still: Still?
    fileprivate private(set) var gone = false
    /// A page was opened over Home with the handover; only then does closing it use one (the profile opens without).
    @ObservationIgnored private var opened = false

    /// Called in the transaction that changes the path, before it does.
    func change(from old: Int, to new: Int) {
        let opens = old == 0 && new == 1
        let closes = old == 1 && new == 0 && opened
        if new == 0 { opened = false }
        guard opens || closes else { return }
        if opens { opened = true }
        guard let view = Self.window?.snapshotView(afterScreenUpdates: false) else { return }
        let next = Still(view: view)
        still = next
        gone = false
        // The next pass: this one runs with animations off.
        DispatchQueue.main.async { [self] in
            guard still?.id == next.id else { return }
            withAnimation(Theme.reveal) { gone = true } completion: { [self] in
                if still?.id == next.id { still = nil }
            }
        }
    }

    private static var window: UIWindow? {
        UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
    }
}

/// The still over the pages; empty at rest.
struct PageHandoverLayer: View {
    let handover: PageHandover

    var body: some View {
        if let still = handover.still {
            StillView(view: still.view)
                .id(still.id)
                .opacity(handover.gone ? 0 : 1)
                .ignoresSafeArea()
                .allowsHitTesting(false)
                .accessibilityHidden(true)
                .transition(.identity)
        }
    }
}

private struct StillView: UIViewRepresentable {
    let view: UIView
    func makeUIView(context: Context) -> UIView {
        view.isUserInteractionEnabled = false
        return view
    }
    func updateUIView(_ view: UIView, context: Context) {}
}
