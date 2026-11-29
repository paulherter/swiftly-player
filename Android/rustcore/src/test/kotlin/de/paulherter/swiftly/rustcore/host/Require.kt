package de.paulherter.swiftly.rustcore.host

import org.junit.Assume

/**
 * Drop-in for `Assume.assumeTrue` in this package: a missing environment (fixture server, golden dir) skips the test,
 * except under SWIFTLY_REQUIRE=1 where it fails, so a green gate means nothing was skipped.
 */
fun assumeTrue(message: String, condition: Boolean) {
    if (!condition && System.getenv("SWIFTLY_REQUIRE") == "1") {
        throw AssertionError("SKIPPED (not checked) but SWIFTLY_REQUIRE=1 forbids skipping: $message")
    }
    Assume.assumeTrue(message, condition)
}
