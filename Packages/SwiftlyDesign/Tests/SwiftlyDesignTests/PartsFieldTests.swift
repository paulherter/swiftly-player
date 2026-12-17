import SwiftUI
import XCTest
@testable import SwiftlyDesign

final class PartsFieldTests: XCTestCase {
    func testHeightsAndCornerComeFromTokens() {
        XCTAssertEqual(SwiftlyTokens.Size.field, 52)
        XCTAssertEqual(SwiftlyTokens.Size.searchField, 48)
        XCTAssertEqual(SwiftlyTokens.Radius.field, 16)
    }

    func testFocusLineOnlyWhileFocusedAndOperable() {
        XCTAssertEqual(SwiftlyFieldChrome.focusOpacity(focused: true, enabled: true), 1)
        XCTAssertEqual(SwiftlyFieldChrome.focusOpacity(focused: true, enabled: false), 0, "a disabled field has no focus")
        XCTAssertEqual(SwiftlyFieldChrome.focusOpacity(focused: false, enabled: true), 0)
        XCTAssertEqual(SwiftlyPartsTheme.fieldFocusLine, 2)
    }

    func testEyeOnlyForSecretWithText() {
        XCTAssertTrue(SwiftlyField.showsEye(secret: true, reveal: true, hasText: true))
        XCTAssertFalse(SwiftlyField.showsEye(secret: true, reveal: true, hasText: false))
        XCTAssertFalse(SwiftlyField.showsEye(secret: true, reveal: false, hasText: true))
        XCTAssertFalse(SwiftlyField.showsEye(secret: false, reveal: true, hasText: true))
    }

    func testIconButtonTargetReaches44AndPressScales() {
        XCTAssertGreaterThanOrEqual(SwiftlyPartsTheme.minTarget, 44)
        XCTAssertEqual(SwiftlyFieldIconStyle.scale(pressed: true), SwiftlyTokens.State.pressedScale)
        XCTAssertEqual(SwiftlyFieldIconStyle.scale(pressed: false), 1)
    }
}

final class PartsFieldOptionsTests: XCTestCase {
    func testMenuSizingIsReadableByCallers() {
        XCTAssertEqual(SwiftlyMenuSizing.boxWidth(safeWidth: 1000, preferred: 300), 300)
        XCTAssertEqual(SwiftlyMenuSizing.rowHeight(maxHeight: SwiftlyMenuMetric.compactBelow - 1), SwiftlyMenuMetric.compactRow)
        XCTAssertGreaterThan(SwiftlyMenuMetric.boxPad + SwiftlyMenuMetric.gap, 0)
    }

    @MainActor func testFieldDefaultsAndOptionsBuild() {
        var focus = false
        let b = Binding(get: { focus }, set: { focus = $0 })
        _ = SwiftlyField(text: .constant(""), placeholder: Text(verbatim: "p")).body
        _ = SwiftlyField(text: .constant(""), placeholder: Text(verbatim: "p"), focused: b,
                         capitalization: .words, submitLabel: .done).body
    }
}
