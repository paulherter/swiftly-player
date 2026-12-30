package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertLeftPositionInRootIsEqualTo
import androidx.compose.ui.test.assertWidthIsEqualTo
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.shared.translated
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-102: on a wide tablet, lists and running text stop at the iPad's reading width (700) instead of filling the window. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w1200dp-h800dp-land-mdpi")
class ReadColumnTest {
    @get:Rule val rule = createComposeRule()

    private fun show(wide: Boolean, at: Alignment.Horizontal?) = rule.setContent {
        CompositionLocalProvider(LocalWide provides wide) {
            Column(Modifier.requiredWidth(1200.dp)) { ReadColumn(at) { Box(Modifier.fillMaxWidth().height(10.dp).testTag("content")) } }
        }
    }

    private fun stands(width: Int, left: Int) {
        rule.onNodeWithTag("content").assertWidthIsEqualTo(width.dp).assertLeftPositionInRootIsEqualTo(left.dp)
    }

    @Test fun wideStopsAtTheReadingWidthOnTheLeft() { show(true, Alignment.Start); stands(700, 0) }

    @Test fun wideCanStandInTheMiddle() { show(true, Alignment.CenterHorizontally); stands(700, 250) }

    @Test fun aPageWithoutTheLimitKeepsTheWholeWidth() { show(true, null); stands(1200, 0) }

    @Test fun thePhoneKeepsTheWholeWidth() { show(false, Alignment.Start); stands(1200, 0) }

    /** 700 less the two page margins of 16 (iPad: `SwiftlyTopRow.edge`, Style.swift), which the search grid keeps around the card. */
    @Test fun theSeerrOfflineCardStopsThereToo() {
        var title = ""
        rule.setContent {
            title = translated("Seerr antwortet gerade nicht. Deine Bibliothek läuft normal.")
            CompositionLocalProvider(LocalWide provides true) { Box(Modifier.requiredWidth(1144.dp)) { SeerrOfflineBox {} } }
        }
        rule.onNodeWithText(title, substring = true).assertWidthIsEqualTo(668.dp)
    }
}
