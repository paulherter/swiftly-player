package de.paulherter.swiftly

import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A refused removal from "Weiterschauen" says the core's sentence, as on iPhone, not the server's reason. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class RemovalRefusedTest {
    private val repo = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "crates/swiftly-vm").isDirectory }

    @Test fun theSentenceIsTheCoresAndTranslated() {
        assertTrue(File(repo, "crates/swiftly-vm/src/home.rs").readText().contains("title(\"$REMOVAL_REFUSED\")"))
        for (language in listOf("de", "en", "ru"))
            assertTrue(language, JSONObject(File(repo, "Android/shared/src/main/assets/texts/$language.json").readText()).has(REMOVAL_REFUSED))
    }

    @Test fun theMenuShowsIt() {
        val branch = File(repo, "Android/phone/src/main/java/de/paulherter/swiftly/TileMenu.kt").readText()
            .substringAfter("\"entfernen\" -> {").substringBefore("\"merken\" -> {")
        assertTrue(branch.contains("app.message.value = translated(REMOVAL_REFUSED)"))
    }
}
