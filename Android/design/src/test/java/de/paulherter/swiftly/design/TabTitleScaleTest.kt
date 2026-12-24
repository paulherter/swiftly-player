package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlyTabTitleRules
import org.junit.Assert.assertEquals
import org.junit.Test

/** Prüfer runde8 cell 1: a tab name that fits keeps the token size (10 pt); only a wider one shrinks, never below the minimum. */
class TabTitleScaleTest {
    @Test fun aNameThatFitsKeepsItsSize() = assertEquals(1f, SwiftlyTabTitleRules.scale(wide = 80, room = 260), 0f)
    @Test fun aWiderNameShrinksToTheRoom() = assertEquals(0.9f, SwiftlyTabTitleRules.scale(wide = 100, room = 90), 0.001f)
    @Test fun neverBelowTheMinimum() =
        assertEquals(SwiftlyTokens.State.tabTitleMinScale, SwiftlyTabTitleRules.scale(wide = 400, room = 100), 0f)
}
