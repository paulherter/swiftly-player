package de.paulherter.swiftly.tv

import android.app.Application
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A letter far away in a large library: the grid must not build every row in between, a weak television stands still over it. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvGridJumpTest {
    @get:Rule val rule = createComposeRule()
    private val state = LazyGridState()
    private val built = mutableSetOf<Int>()
    private lateinit var scope: CoroutineScope

    private fun grid() {
        rule.setContent {
            scope = rememberCoroutineScope()
            LazyVerticalGrid(GridCells.Fixed(TvTheme.gridColumns), Modifier.fillMaxSize(), state) {
                item(span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.height(100.dp)) }
                items(4000) { i -> SideEffect { built += i }; Box(Modifier.height(200.dp)) }
            }
        }
        rule.runOnIdle { built.clear() }
    }

    private fun jump(to: Int): Int {
        rule.runOnIdle { built.clear(); scope.launch { tvGridTo(state, to, tween(TV_SELECT_MS)) } }
        rule.waitForIdle()
        rule.runOnIdle { assertEquals(to / TvTheme.gridColumns * TvTheme.gridColumns + 1, state.firstVisibleItemIndex); assertEquals(0, state.firstVisibleItemScrollOffset) }
        return built.size
    }

    @Test fun aFarLetterBuildsOnlyTheRowsItShows() {
        grid()
        val down = jump(3500)
        val up = jump(0)
        assertTrue("down built $down tiles", down < 100)
        assertTrue("up built $up tiles", up < 100)
    }

    @Test fun aNearLetterIsRiddenWhole() {
        grid()
        jump(14)
        jump(7)
    }

    /** Why: ridden as a whole, the same way builds everything it passes. */
    @Test fun theWholeWayBuildsEveryRow() {
        grid()
        val pitch = rule.runOnIdle { state.layoutInfo.visibleItemsInfo.first { it.index > 0 }.size.height }
        rule.runOnIdle { scope.launch { state.animateScrollBy(500f * pitch, tween(TV_SELECT_MS)) } }
        rule.waitForIdle()
        assertTrue("built ${built.size} tiles", built.size > 3000)
    }
}
