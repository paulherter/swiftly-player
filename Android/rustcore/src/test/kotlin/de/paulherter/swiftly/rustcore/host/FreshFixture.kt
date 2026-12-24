package de.paulherter.swiftly.rustcore.host

import org.junit.rules.ExternalResource
import java.net.HttpURLConnection
import java.net.URL

/**
 * Puts the shared fixture server back to its start state before every test and after it: a test class that
 * changes server state (remember, watched, ...) must not change what a later class sees, whatever order the classes run in.
 * Every test class that reads `SWIFTLY_FIXTURE_URL` declares `@get:Rule val fresh = FreshFixture()`
 * (`FixtureIsolationGuardTest` fails for one that does not). The server forgets the titles taken out of Continue Watching
 * on `POST /fixture/resume/reset` and the watched marks on `POST /fixture/watched/reset`.
 */
class FreshFixture : ExternalResource() {
    override fun before() = reset()
    override fun after() = reset()

    private fun reset() {
        val base = System.getenv("SWIFTLY_FIXTURE_URL") ?: return
        // The plex.tv watchlist is state too (a Merken adds to it); without this a test that ran remember() changed the Merkliste of the next one.
        for (path in listOf("/fixture/resume/reset", "/fixture/watched/reset", "/__plextv/reset")) post(base, path)
    }

    private fun post(base: String, path: String) {
        try {
            val c = URL("$base$path").openConnection() as HttpURLConnection
            c.requestMethod = "POST"
            c.doOutput = true
            c.connectTimeout = 3000; c.readTimeout = 3000
            c.outputStream.close()
            c.responseCode
            c.disconnect()
        } catch (_: Exception) {
            // no fixture reachable: the tests skip (or fail under SWIFTLY_REQUIRE) on their own
        }
    }
}
