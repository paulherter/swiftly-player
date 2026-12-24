import SwiftUI
import SwiftlyCore

/// Scrolls a list to the top in two cases, in one component:
///
/// - **The ordering changes** (`order`: sort, filter, genre). Someone 300
///   titles deep would otherwise get the new order at the old position.
/// - **Second tap on the tab** you are already in (`nochmal`, see
///   `tabStillTimes`), while the area is visible (`active`).
///
/// The initial value triggers nothing. There is only one `scrollPosition` per
/// scroll view, hence both triggers in one component.
private struct PostTopModifier: ViewModifier {
    let order: String
    let anotherTime: Int
    let active: Bool
    let staysInside: Bool
    @State private var spot = ScrollPosition(edge: .top)

    func body(content: Content) -> some View {
        content
            .scrollPosition($spot)
            .modifier(ScrollInside(position: $spot, active: staysInside))
            .onChange(of: order) { _, _ in
                spot.scrollTo(edge: .top)
            }
            .onChange(of: anotherTime) { _, _ in
                guard active else { return }
                withAnimation(Theme.toggle) { spot.scrollTo(edge: .top) }
            }
            #if DEBUG
            // Proof hook: `-SwiftlyLiveScroll <points>` (Live TV) posts this; the one scroll position of the area moves there.
            .onReceive(NotificationCenter.default.publisher(for: Notification.Name("SwiftlyLiveScrollList"))) { note in
                if let y = note.object as? Double { spot.scrollTo(y: y) }
            }
            #endif
    }
}

/// Where a scroll view stands, noted at every step without rebuilding a view.
final class ScrollSpot {
    var x: CGFloat = 0
}

/// **A list never stands past its end after it got shorter** (a small group chosen, channels hidden): a scroll view with a bound position
/// keeps the old place, and the page looks empty until the next scroll (F-366). Attach under the `scrollPosition` it moves.
struct ScrollInside: ViewModifier {
    @Binding var position: ScrollPosition
    var active = true
    var spot: ScrollSpot?

    private struct Place: Equatable {
        var offset: CGPoint
        var top: CGFloat
        var container: CGFloat
        var content: CGFloat
    }

    func body(content: Content) -> some View {
        content.onScrollGeometryChange(for: Place?.self) { [active] scroll in
            active ? Place(offset: scroll.contentOffset, top: scroll.contentInsets.top, container: scroll.containerSize.height,
                           content: scroll.contentSize.height) : nil
        } action: { old, new in
            guard let new else { return }
            spot?.x = new.offset.x
            guard let old, let y = scrollInside(offset: new.offset.y, top: new.top, container: new.container,
                                                from: old.content, to: new.content) else { return }
            position.scrollTo(point: CGPoint(x: new.offset.x, y: y))
        }
    }
}

extension View {
    /// Attach to the `ScrollView` (or an ancestor).
    func toTop(order: String = "", anotherTime: Int = 0, active: Bool = true, staysInside: Bool = false) -> some View {
        modifier(PostTopModifier(order: order, anotherTime: anotherTime, active: active, staysInside: staysInside))
    }
}
