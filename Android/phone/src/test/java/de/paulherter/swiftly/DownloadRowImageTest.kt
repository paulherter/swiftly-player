package de.paulherter.swiftly

import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** A download's row is drawn as soon as the entry exists, its image is fetched afterwards: the row has to notice. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DownloadRowImageTest {
    @get:Rule val rule = createComposeRule()
    @get:Rule val folder = TemporaryFolder()

    @Test fun anImageThatComesAfterTheFirstDrawingIsShown() {
        val file = File(folder.root, "anna-f1.jpg")
        val arrived = mutableIntStateOf(0)
        var shown: File? = null
        rule.setContent { shown = rememberRowImage(file, arrived.intValue) }
        rule.runOnIdle { assertNull(shown); file.writeText("jpg"); arrived.intValue++ }
        rule.runOnIdle { assertEquals(file, shown) }
    }

    @Test fun anotherRowsImageIsNotTakenOver() {
        val here = folder.newFile("anna-f1.jpg")
        val missing = File(folder.root, "anna-f2.jpg")
        val file = mutableStateOf(here)
        var shown: File? = null
        rule.setContent { shown = rememberRowImage(file.value, 0) }
        rule.runOnIdle { assertEquals(here, shown); file.value = missing }
        rule.runOnIdle { assertNull(shown) }
    }
}
