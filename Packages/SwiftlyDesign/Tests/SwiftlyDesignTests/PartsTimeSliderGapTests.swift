import SwiftUI
import XCTest
@testable import SwiftlyDesign

#if os(macOS)
/// The section marks (intro, outro) are gaps in the time slider: whatever lies behind shows through them, over the light
/// track and over the buffered, the played and the marked part. Before, they were painted dark.
@MainActor
final class PartsTimeSliderGapTests: XCTestCase {
    private static let width: CGFloat = 600, height: CGFloat = 48
    /// Over the played part, over the marked part of the remote, over the buffered part, over the bare track.
    private static let marks: [CGFloat] = [0.2, 0.4, 0.6, 0.9]

    private func picture(_ mode: SwiftlyTimeSliderMode, notches: [CGFloat]) throws -> NSBitmapImageRep {
        let slider = SwiftlyTimeSlider(
            position: 30, duration: 100, mode: mode, notches: notches, height: Self.height,
            label: Text(verbatim: ""), spokenValue: "", mask: { _ in Rectangle() }, onCommit: { _ in })
            .remote(SwiftlyRemoteState(marker: mode == .remote ? 50 : nil, buffered: 70, focused: mode == .remote))
            .frame(width: Self.width, height: Self.height)
            .background(Color(.sRGB, red: 0, green: 1, blue: 0))
        let host = NSHostingView(rootView: slider)
        host.frame = CGRect(x: 0, y: 0, width: Self.width, height: Self.height)
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.5))
        host.layoutSubtreeIfNeeded()
        let rep = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: rep)
        return rep
    }

    /// How far the middle of the slider is from what lies behind it (the same column, above the bar), 0...1.
    private func cover(_ rep: NSBitmapImageRep, at x: CGFloat) throws -> CGFloat {
        let column = Int(x * CGFloat(rep.pixelsWide) / Self.width)
        let bar = try XCTUnwrap(rep.colorAt(x: column, y: rep.pixelsHigh / 2)?.usingColorSpace(.sRGB))
        let behind = try XCTUnwrap(rep.colorAt(x: column, y: 2)?.usingColorSpace(.sRGB))
        return max(abs(bar.redComponent - behind.redComponent), abs(bar.greenComponent - behind.greenComponent),
                   abs(bar.blueComponent - behind.blueComponent))
    }

    func testThePictureShowsThroughEveryMark() throws {
        for mode in [SwiftlyTimeSliderMode.touch, .pointer, .remote] {
            let plain = try picture(mode, notches: [])
            let cut = try picture(mode, notches: Self.marks)
            for mark in Self.marks {
                let x = Self.width * mark
                XCTAssertGreaterThan(try cover(plain, at: x), 0.1, "\(mode) \(mark): the bar covers the picture without a mark")
                XCTAssertLessThan(try cover(cut, at: x), 0.05, "\(mode) \(mark): the picture shows through the mark")
                for side in [-8, 8] as [CGFloat] {
                    XCTAssertEqual(try cover(cut, at: x + side), try cover(plain, at: x + side), accuracy: 0.02,
                                   "\(mode) \(mark): beside the mark nothing changed")
                }
            }
        }
    }
}
#endif
