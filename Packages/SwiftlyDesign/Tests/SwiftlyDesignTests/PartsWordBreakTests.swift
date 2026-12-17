import SwiftUI
import XCTest
@testable import SwiftlyDesign

#if os(macOS)
/// A word wider than the line must not break in the middle: measured by the height of a laid-out text (a broken
/// word takes two lines, a shrunk one stays on one).
@MainActor
final class PartsWordBreakTests: XCTestCase {
    private func height<V: View>(_ v: V, width: CGFloat) -> CGFloat {
        let r = ImageRenderer(content: v.frame(width: width).fixedSize(horizontal: false, vertical: true))
        r.scale = 1
        return r.nsImage?.size.height ?? -1
    }
    private let font = Font.system(size: 17)

    func testBareTextBreaksInsideTheWord() {
        // The reason for `wholeWords`: without it the word takes two lines at this width.
        XCTAssertGreaterThan(height(Text("Automatische").font(font), width: 60), height(Text("Automatische").font(font), width: 400))
    }

    func testWholeWordsKeepsAWordOnOneLine() {
        let one = height(Text("Automatische").font(font).wholeWords(), width: 400)
        // Narrower than the word, but wide enough for it at the 80 % floor: below that no rule can keep it whole
        // without shrinking further, which the floor forbids (60 pt was a case from before the floor).
        let natural = ImageRenderer(content: Text("Automatische").font(font).fixedSize()).nsImage?.size.width ?? 0
        for w in [natural * 0.88, natural * 0.95] {
            XCTAssertLessThanOrEqual(height(Text("Automatische").font(font).wholeWords(), width: w), one, "word broke at width \(w)")
        }
    }

    func testAPickRowNameEndsInAnEllipsisInsteadOfBreaking() {
        let name = "Staffel 12: Die Rückkehr des Bundesausbildungsförderungsgesetzänderungsbeauftragten"
        let one = height(Text("Staffel").font(font), width: 400)
        XCTAssertLessThanOrEqual(height(Text(name).font(font).wholeWords(lines: 1, floor: 0.75), width: 200), one)
    }

    func testWholeWordsLeavesOrdinaryWrappingAlone() {
        let t = "Automatische Wiedergabe der nächsten Folge nach dem Abspann"
        XCTAssertEqual(height(Text(t).font(font).wholeWords(), width: 130), height(Text(t).font(font), width: 130))
    }
}
#endif
