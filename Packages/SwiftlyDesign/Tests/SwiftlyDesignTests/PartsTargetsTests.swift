import SwiftUI
import XCTest
@testable import SwiftlyDesign
#if canImport(AppKit)
import AppKit
#endif

final class PartsTargetsTests: XCTestCase {
    private let minTarget = SwiftlyPartsTheme.minTarget

    func testTouchTargetsReach44() {
        XCTAssertEqual(minTarget, 44)
        XCTAssertGreaterThanOrEqual(SwiftlyPageTabs.hitHeight, minTarget)
        XCTAssertGreaterThanOrEqual(SwiftlyChipStyle.hitHeight, minTarget)
        XCTAssertGreaterThanOrEqual(SwiftlyPlayerTheme.pillXTarget, minTarget)
        // The menu passes `row - 14` (30 on a 44 row); the segment still ends up 44 with its padding.
        for requested: CGFloat in [20, 30, SwiftlyTokens.Size.segment - 2 * SwiftlyPartsTheme.segmentInset] {
            XCTAssertGreaterThanOrEqual(SwiftlySegmented<String>.tapHeight(requested) + 2 * SwiftlySegmented<String>.inset, minTarget)
        }
        XCTAssertEqual(SwiftlySegmented<String>.tapHeight(60), 60, "a taller request is kept")
    }

    func testSecondTapOnTabPopsThenScrolls() {
        XCTAssertEqual(SwiftlyTabRetap.action(stackDepth: 2), .popToRoot)
        XCTAssertEqual(SwiftlyTabRetap.action(stackDepth: 0), .scrollToTop)
    }

    func testTypefaceCanBeReplacedByTheApp() {
        let token = SwiftlyTokens.TypeScale.labelChip
        XCTAssertEqual(SwiftlyTypeface.onest.tracking(token), token.tracking)
        let inter = SwiftlyTypeface(font: { .system(size: $0.size) }, tracking: { _ in 0 })
        XCTAssertEqual(inter.tracking(token), 0)
    }

    #if canImport(AppKit)
    /// Representative German chip labels, the longest being a made-up worst case (genre pair plus a three-digit count).
    private let labels = ["Alle", "Abgelehnt 128", "Alle Sprachen", "Kinder & Familie", "Wissenschaft & Natur 128", "Science-Fiction & Fantasy 128"]

    @MainActor private func fit(_ label: String, _ size: DynamicTypeSize) -> CGSize {
        // The phone chip: on the macOS test host `.current` is `.mac`, whose chip is 30 pt by design.
        let view = SwiftlyChip(label, selected: false, device: .phone) {}
            .environment(\.dynamicTypeSize, size)
        return NSHostingView(rootView: view).fittingSize
    }

    /// F-592: the X takes its own column beside the words, so its target does not lie over them.
    @MainActor func testTheSkipPillsXHasItsOwnColumn() {
        func width(_ dismiss: (() -> Void)?) -> CGFloat {
            let pill = SwiftlyPlayerSkipPill(label: "Intro", startsIn: nil, icon: { name, _ in Image(systemName: name) },
                                             action: {}, dismiss: dismiss)
            return NSHostingView(rootView: pill).fittingSize.width
        }
        XCTAssertEqual(width({}) - width(nil), SwiftlyPlayerTheme.pillXTarget - SwiftlyTokens.Size.playerPillTrail, accuracy: 1)
    }

    @MainActor func testChipsStayOneLineAtEverySize() {
        XCTAssertTrue(SwiftlyDesign.registerFonts())
        let pageWidth: CGFloat = 393 - 2 * SwiftlyTokens.Spacing.page
        for size in [DynamicTypeSize.large, .xxxLarge, .accessibility3, .accessibility5] {
            for label in labels {
                let fitted = fit(label, size)
                XCTAssertEqual(fitted.height, SwiftlyTokens.Size.chipHeight, accuracy: 1, "\(label) wraps at \(size)")
                XCTAssertLessThan(fitted.width, pageWidth, "\(label) is wider than the page at \(size)")
            }
        }
        // Fixed type: the chip does not grow with Dynamic Type, so the row's layout is the same for everyone.
        XCTAssertEqual(fit(labels[3], .large).width, fit(labels[3], .accessibility5).width, accuracy: 0.5)
    }

    /// 13 to 14 pt must not grow a label by more than a tenth: a row of chips has to keep its count per screen.
    func testFourteenIsNotMuchWiderThanThirteen() {
        XCTAssertTrue(SwiftlyDesign.registerFonts())
        func width(_ text: String, _ size: CGFloat) -> CGFloat {
            let font = NSFont(name: SwiftlyTokens.fontFamily, size: size) ?? .systemFont(ofSize: size, weight: .medium)
            return (text as NSString).size(withAttributes: [.font: font]).width
        }
        for label in labels {
            XCTAssertLessThan(width(label, 14) / width(label, 13), 1.10, label)
        }
    }
    #endif
}
