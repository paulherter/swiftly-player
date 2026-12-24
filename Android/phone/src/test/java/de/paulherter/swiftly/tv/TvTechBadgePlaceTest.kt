package de.paulherter.swiftly.tv

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The tech badge never lies on the episode line. Heights of title and line together, measured on the TV emulator per system font size. */
class TvTechBadgePlaceTest {
    @Test fun theTechBadgeStaysClearOfTheEpisodeLineAtEveryFontSize() {
        for ((scale, height) in listOf(1.0f to 55.5.dp, 1.3f to 62.dp, 2.0f to 83.5.dp))
            assertTrue("font $scale", tvTechTop(height) >= TvTheme.edgeTop + height + 8.dp)
    }

    @Test fun atTheNormalSizeItStandsWhereAppleTvHasIt() {
        assertEquals(100.dp, tvTechTop(55.5.dp))
        assertEquals(100.dp, tvTechTop(0.dp))
    }
}
