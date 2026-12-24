package de.paulherter.swiftly.design

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyTileBadgePlate
import de.paulherter.swiftly.design.parts.SwiftlyTileBadgeWord
import de.paulherter.swiftly.design.parts.SwiftlyTileMetrics
import de.paulherter.swiftly.design.parts.SwiftlyTileMode
import de.paulherter.swiftly.design.parts.SwiftlyTileSize
import de.paulherter.swiftly.design.parts.SwiftlyTileTheme
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** The state word of a Seerr mark stands whole on the narrowest tile, in every language (23.12., TV: "fehlgeschlage"). Twin of PartsBadgeWordTests.swift. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1280dp-h1600dp-xhdpi")
class BadgeWordTest {
    @get:Rule val rule = createComposeRule()

    /** The catalogue keys of `SeerrStatus::word` that can be long. */
    private val keys = listOf("wartet", "wird gesucht", "wird geholt", "teilweise", "verfügbar", "abgelehnt", "fehlgeschlagen", "gesperrt")
    private val words = listOf("de", "en", "ru").flatMap { language ->
        val texts = JSONObject(File("../../translations/$language/app.json").readText())
        keys.map { texts.getString(it) }
    }

    /** Every word on its plate with the dot before it, as wide as a tile leaves it. */
    private fun layouts(tile: Float, inset: Float, factor: Float): Map<String, TextLayoutResult> {
        val seen = mutableMapOf<String, TextLayoutResult>()
        rule.setContent {
            Column {
                words.forEach { word ->
                    Box(Modifier.width((tile - 2 * inset).dp)) {
                        SwiftlyTileBadgePlate(factor) {
                            Box(Modifier.size(((SwiftlyTokens.Spacing.xs + 2) * factor).dp))
                            SwiftlyTileBadgeWord(word, factor) { seen[word] = it }
                        }
                    }
                }
            }
        }
        rule.waitForIdle()
        return seen
    }

    private fun standsWhole(seen: Map<String, TextLayoutResult>) {
        assertEquals(words.toSet(), seen.keys)
        seen.forEach { (word, it) -> assertFalse(word, it.isLineEllipsized(0) || it.hasVisualOverflow) }
    }

    @Test fun everyWordStandsWholeOnThePhone() =
        standsWhole(layouts(SwiftlyTileMetrics.width(SwiftlyTileMode.Poster, SwiftlyTileSize.Phone), SwiftlyTileTheme.badgeInset, 1f))

    /** The TV lays out in dp at half of tvOS's points: a poster is 104 wide, the plate 0.85 of the phone's. */
    @Test fun everyWordStandsWholeOnTheTv() =
        standsWhole(layouts(SwiftlyTileMetrics.width(SwiftlyTileMode.Poster, SwiftlyTileSize.Tv) / 2, SwiftlyTileTheme.badgeInset / 2, 0.85f))
}
