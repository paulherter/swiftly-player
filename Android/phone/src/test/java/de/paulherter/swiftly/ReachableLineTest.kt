package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** F-311: "Server und Abgleich" answered "Erreichbar — Jellyfin 1.41" for a Plex server. */
class ReachableLineTest {
    @Test fun theAnswerNamesTheKindOfTheConnectedServer() {
        fun line(kind: ServerKind, version: String) = reachableLine(ServerShown("Media", version, kind.displayName, kind.shownName))
        for ((kind, name) in listOf(ServerKind.Plex to "Plex", ServerKind.Emby to "Emby", ServerKind.Jellyfin to "Jellyfin"))
            assertTrue(line(kind, "1.41.3"), line(kind, "1.41.3").endsWith("$name 1.41.3"))
        assertTrue(line(ServerKind.Plex, "").endsWith("Plex ?"))
    }

    /** Phone, tablet and TV use the one line; no page writes a server's kind into its own sentence. */
    @Test fun noPageNamesJellyfinByItself() {
        val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly").map(::File).first { it.isDirectory }
        val fixed = listOf("Erreichbar — Jellyfin", "\"Jellyfin \$")
        assertEquals(emptyList<String>(), folder.walk().filter { it.extension == "kt" }
            .filter { f -> f.readText().let { t -> fixed.any { it in t } } }.map { it.name }.toList())
    }
}
