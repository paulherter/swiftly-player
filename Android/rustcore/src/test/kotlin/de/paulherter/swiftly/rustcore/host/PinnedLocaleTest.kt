package de.paulherter.swiftly.rustcore.host

import org.junit.Assert.assertEquals
import org.junit.Test
import java.util.Locale
import java.util.TimeZone

/**
 * Class F guard: no expectation may depend on the machine's locale or time zone. The Gradle test tasks pin the JVM to
 * `en-US` and UTC; a test that wants another language asks the core for it explicitly.
 */
class PinnedLocaleTest {
    @Test fun theTestJvmRunsInEnglishUtcWhateverTheMachineIs() {
        assertEquals("en-US", Locale.getDefault().toLanguageTag())
        assertEquals("UTC", TimeZone.getDefault().id)
        assertEquals("1.5", String.format("%.1f", 1.5))
    }
}
