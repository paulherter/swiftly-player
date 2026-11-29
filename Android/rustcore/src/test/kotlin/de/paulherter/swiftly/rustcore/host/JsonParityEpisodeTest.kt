package de.paulherter.swiftly.rustcore.host

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class JsonParityEpisodeTest {
    private fun grid(poster: String) =
        """{"titel":[{"typ":"Movie","plakat":"http://x/Items/m1/Images/Primary","id":"m1"},{"typ":"Episode","plakat":"$poster","id":"e1"}],"gesamt":2}"""

    @Test fun anEpisodeTileMustShowTheSeriesPosterAndNothingElseMayDiffer() {
        val old = grid("http://x/Items/e1/Images/Primary?tag=pe1")
        assertNull(JsonParity.diffEpisodeTilesShowTheSeriesPoster(old, grid("http://x/Items/s1/Images/Primary"), "s1"))
        assertNotNull(JsonParity.diffEpisodeTilesShowTheSeriesPoster(old, grid("http://x/Items/e1/Images/Primary?tag=pe1"), "s1"))
        val moved = grid("http://x/Items/s1/Images/Primary").replace("\"gesamt\":2", "\"gesamt\":3")
        assertEquals("\$.gesamt old 2 new 3", JsonParity.diffEpisodeTilesShowTheSeriesPoster(old, moved, "s1"))
    }
}
