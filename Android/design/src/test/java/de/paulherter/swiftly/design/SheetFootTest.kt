package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlySheetFoot
import org.junit.Assert.assertEquals
import org.junit.Test

/** The room under a sheet card's last row (Sheet.swift `SwiftlySheetFoot.room`). */
class SheetFootTest {
    @Test fun aFloatingCardStandsOnTheBarOrOnItsOwnMargin() {
        assertEquals(48f, SwiftlySheetFoot.room(home = 48f, floating = true), 0f)
        assertEquals(SwiftlyTokens.Spacing.md, SwiftlySheetFoot.room(home = 0f, floating = true), 0f)
    }

    @Test fun aCardAtTheEdgeKeepsTheBarsHeight() = assertEquals(24f, SwiftlySheetFoot.room(home = 24f, floating = false), 0f)
}
