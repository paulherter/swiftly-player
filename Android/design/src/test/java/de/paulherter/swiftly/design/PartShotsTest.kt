package de.paulherter.swiftly.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.captureRoboImage
import de.paulherter.swiftly.design.parts.LocalSwiftlyHaze
import de.paulherter.swiftly.design.parts.SwiftlyHeaderCompact
import de.paulherter.swiftly.design.parts.SwiftlyHeaderMode
import de.paulherter.swiftly.design.parts.SwiftlyHeaderTitle
import de.paulherter.swiftly.design.parts.SwiftlyPageHeader
import de.paulherter.swiftly.design.parts.SwiftlyTabBar
import de.paulherter.swiftly.design.parts.SwiftlyTabBarMode
import de.paulherter.swiftly.design.parts.SwiftlyTabItem
import de.paulherter.swiftly.design.parts.SwiftlyTile
import de.paulherter.swiftly.design.parts.SwiftlyTileMode
import de.paulherter.swiftly.design.parts.SwiftlyTileSize
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeSource
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * PNGs of three shared parts on the JVM: 1080x2400 px at density 2.625 (420 dpi), dark. A loud striped ground sits under the
 * bars so blur (Haze) and tone show up; the same scene is also shot without Haze to see whether the blur changes anything.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-port-night-420dpi")
class PartShotsTest {
    @get:Rule val rule = createComposeRule()

    private val wDp = 1080f / 2.625f
    private val hDp = 2400f / 2.625f

    @Composable
    private fun Stripes(modifier: Modifier) {
        val colors = listOf(Color(0xFFE53935), Color(0xFFFDD835), Color(0xFF43A047), Color(0xFF1E88E5), Color(0xFF8E24AA))
        Column(modifier) {
            repeat(60) { i -> Box(Modifier.fillMaxWidth().height(14.dp).background(colors[i % colors.size])) }
        }
    }

    @Composable
    private fun Scene(withHaze: Boolean, content: @Composable (Modifier) -> Unit) {
        val haze = remember { HazeState() }
        CompositionLocalProvider(LocalSwiftlyHaze provides (if (withHaze) haze else null)) {
            Box(Modifier.size(wDp.dp, hDp.dp).background(SwiftlyTokens.Colors.surfaceBase.color).testTag("scene")) {
                Stripes(Modifier.fillMaxSize().hazeSource(haze))
                content(Modifier)
            }
        }
    }

    private fun glyph(): @Composable () -> Unit = { Box(Modifier.size(24.dp).background(Color.White, androidx.compose.foundation.shape.CircleShape)) }

    @Composable
    private fun Bar(modifier: Modifier) {
        val items = listOf("Start", "Suche", "Downloads", "Mehr").mapIndexed { i, t -> SwiftlyTabItem(i, t, glyph()) }
        SwiftlyTabBar(SwiftlyTabBarMode.Bottom, items, selected = 0, modifier = modifier, select = {})
    }

    @Composable
    private fun Header(modifier: Modifier) {
        SwiftlyPageHeader(
            SwiftlyHeaderMode.Tab, leadingInset = 20.dp, trailingInset = 20.dp, modifier = modifier,
            scrolled = 80f, compact = SwiftlyHeaderCompact("Start"),
        ) { SwiftlyHeaderTitle("Start") }
    }

    @Composable
    private fun Tile(modifier: Modifier) {
        SwiftlyTile(
            SwiftlyTileMode.Poster, SwiftlyTileSize.Phone, title = "Der Titel", subtitle = "2024", modifier = modifier,
            progress = 0.4f,
        ) { Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0xFF3949AB), Color(0xFF00897B))))) }
    }

    private fun shot(name: String) {
        rule.waitForIdle()
        rule.onNodeWithTag("scene").captureRoboImage("build/outputs/roborazzi/$name.png")
    }

    @Test fun tabBar() {
        rule.setContent { Scene(true) { Box(Modifier.fillMaxSize(), Alignment.BottomCenter) { Bar(Modifier) } } }
        shot("tabbar")
    }

    @Test fun pageHeaderTab() {
        rule.setContent { Scene(true) { Header(Modifier) } }
        shot("pageheader-tab")
    }

    @Test fun tile() {
        rule.setContent { Scene(true) { Box(Modifier.fillMaxSize().padding(60.dp), Alignment.Center) { Tile(Modifier.size(140.dp, 280.dp)) } } }
        shot("tile")
    }

    private fun glass(haze: Boolean) {
        rule.setContent {
            Scene(haze) {
                Header(Modifier)
                Box(Modifier.fillMaxSize(), Alignment.BottomCenter) { Bar(Modifier) }
            }
        }
        shot("scene-haze-$haze")
    }

    @Test fun glassWithHaze() = glass(true)

    @Test fun glassWithoutHaze() = glass(false)
}
