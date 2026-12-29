package de.paulherter.swiftly.tv

import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-564: a missing target lets the second try and the substitute run; a locked one does not hand the focus to somebody else. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class FindsTargetTest {
    @get:Rule val rule = createComposeRule()
    private val target = FocusRequester()
    private val substitute = FocusRequester()
    private val there = mutableStateOf(true)
    private val locked = mutableStateOf(false)
    private var holds = ""

    private fun page() = rule.setContent {
        Row {
            if (there.value) Box(Modifier.size(20.dp).focusRequester(target).onFocusChanged { if (it.isFocused) holds = "target" }
                .focusProperties { canFocus = !locked.value }.focusable())
            Box(Modifier.size(20.dp).focusRequester(substitute).onFocusChanged { if (it.isFocused) holds = "substitute" }.focusable())
        }
    }

    @After fun forget() { FocusRemember.lastOne = null }

    @Test fun aTargetOnThePageTakesTheFocus() {
        page()
        rule.runOnIdle { assertTrue(target.findsTarget()) }
        rule.runOnIdle { assertEquals("target", holds) }
    }

    @Test fun aMissingTargetIsNotFoundAndIsFoundOnceItStands() {
        there.value = false
        page()
        rule.runOnIdle { assertFalse(target.findsTarget()) }
        rule.runOnIdle { there.value = true }
        rule.runOnIdle { assertTrue(target.findsTarget()) }
        rule.runOnIdle { assertEquals("target", holds) }
    }

    @Test fun theSubstituteTakesOverOnlyForAMissingTrigger() {
        there.value = false
        page()
        rule.runOnIdle { FocusRemember.lastOne = target; FocusRemember.reclaim(substitute) }
        rule.runOnIdle { assertEquals("substitute", holds) }
    }

    @Test fun aLockedTriggerKeepsTheSubstituteAway() {
        locked.value = true
        page()
        rule.runOnIdle { FocusRemember.lastOne = target; assertTrue(FocusRemember.backGive(substitute)); FocusRemember.reclaim(substitute) }
        rule.runOnIdle { assertEquals("", holds) }
    }
}
