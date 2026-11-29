package de.paulherter.swiftly.rustcore.host

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Class F guard: parity tests share ONE fixture server per run, so a class that reads it must reset its state around
 * every test (`FreshFixture`). A test class that uses `SWIFTLY_FIXTURE_URL` without the rule fails here.
 */
class FixtureIsolationGuardTest {
    @Test fun everyFixtureTestClassResetsTheSharedFixture() {
        val dir = File("src/test/kotlin/de/paulherter/swiftly/rustcore/host")
        val files = dir.listFiles { f -> f.name.endsWith(".kt") }.orEmpty()
        assertTrue("test sources not found from ${File(".").absolutePath}", files.isNotEmpty())
        val missing = files.filter {
            val text = it.readText()
            "SWIFTLY_FIXTURE_URL" in text && it.name != "FreshFixture.kt" && it.name != "FixtureIsolationGuardTest.kt" &&
                "FreshFixture()" !in text
        }.map { it.name }
        assertTrue("these classes share the fixture without `@get:Rule val fresh = FreshFixture()`: $missing", missing.isEmpty())
    }
}
