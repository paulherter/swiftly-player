import SwiftUI
import XCTest
@testable import SwiftlyDesign

#if os(macOS)
/// The times and the bar of the player stand still: pausing, playing and a new digit move nothing.
@MainActor
final class PartsPlayerTimeRowTests: XCTestCase {
    private final class Seen { var bar = CGRect.zero; var end = CGRect.zero }
    private static let width: CGFloat = 1760

    private func layout(elapsed: String, remaining: String, paused: Bool) -> Seen {
        let seen = Seen()
        let row = SwiftlyPlayerTimeRow(
            device: .tv, elapsed: elapsed, held: false, share: 0.5, previewImage: nil, chapterName: "", previewTime: "",
            sign: AnyView(Color.white.frame(width: 28, height: 28)), signShown: paused,
            elapsedReserve: "8:88:88", remainingReserve: "\u{2212}8:88:88",
            remaining: { Text(verbatim: remaining).background(probe { seen.end = $0 }) },
            scrubber: { Color.clear.frame(height: 20).background(probe { seen.bar = $0 }) })
            .frame(width: Self.width).coordinateSpace(name: "row")
        let host = NSHostingView(rootView: row)
        host.frame = CGRect(x: 0, y: 0, width: Self.width, height: 80)
        host.layoutSubtreeIfNeeded()
        return seen
    }

    private func probe(_ note: @escaping (CGRect) -> Void) -> some View {
        GeometryReader { box -> Color in
            note(box.frame(in: .named("row")))
            return Color.clear
        }
    }

    func testPauseMovesNothing() {
        let plays = layout(elapsed: "12:34", remaining: "\u{2212}1:02:03", paused: false)
        let stands = layout(elapsed: "12:34", remaining: "\u{2212}1:02:03", paused: true)
        XCTAssertGreaterThan(plays.bar.width, 1000)
        XCTAssertEqual(plays.bar, stands.bar)
        XCTAssertEqual(plays.end, stands.end)
    }

    func testADigitMoreMovesNoBar() {
        let short = layout(elapsed: "9:59", remaining: "\u{2212}1:02:03", paused: false)
        let long = layout(elapsed: "1:10:00", remaining: "\u{2212}2:03", paused: true)
        XCTAssertEqual(short.bar, long.bar)
        XCTAssertEqual(short.end.maxX, long.end.maxX, accuracy: 0.5)
        XCTAssertEqual(long.end.maxX, Self.width, accuracy: 0.5)
    }
}
#endif
