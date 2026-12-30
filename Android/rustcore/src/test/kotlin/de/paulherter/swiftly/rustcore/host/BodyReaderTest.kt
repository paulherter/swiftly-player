package de.paulherter.swiftly.rustcore.host

import java.io.ByteArrayInputStream
import java.io.InputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The crash of 1.1.1.1 in `AndroidHttpClient.respond`: an answer without end was read whole into memory. */
class BodyReaderTest {
    /** Never ends and counts what was taken. */
    private class Endless : InputStream() {
        var taken = 0L
        override fun read(): Int { taken++; return 0 }
        override fun read(b: ByteArray, off: Int, len: Int): Int { taken += len; return len }
    }

    @Test fun anAnswerWithoutEndStopsAtTheLimit() {
        val film = Endless()
        assertThrows(BodyReader.TooLarge::class.java) { BodyReader.read(film, -1, 1_000_000) }
        assertTrue("${film.taken}", film.taken < 1_100_000)
    }

    @Test fun aLengthOverTheLimitIsRefusedBeforeTheFirstByte() {
        val film = Endless()
        assertThrows(BodyReader.TooLarge::class.java) { BodyReader.read(film, 8_000_000_000, 1_000_000) }
        assertEquals(0L, film.taken)
    }

    @Test fun whatFitsArrivesWhole() {
        for (size in listOf(0, 1, 65_535, 65_536, 65_537, 200_000)) {
            val body = ByteArray(size) { (it * 31).toByte() }
            assertArrayEquals("$size", body, BodyReader.read(ByteArrayInputStream(body), -1, 200_000))
            assertArrayEquals("$size", body, BodyReader.read(ByteArrayInputStream(body), size.toLong(), 200_000))
        }
        assertEquals("a 304 names a length and has no body", 0, BodyReader.read(ByteArrayInputStream(ByteArray(0)), 11, 100).size)
    }

    @Test fun theRangeAndTheHeapSetTheLimit() {
        assertEquals(4L * 1024 * 1024, BodyReader.limit("bytes=0-4194303", BodyReader.MOST))
        for (open in listOf(null, "bytes=5-", "bytes=-500", "bytes=9-3", "bytes=0-1,5-9", "bytes=0-99999999999999999999")) assertEquals("$open", 777L, BodyReader.limit(open, 777))
        assertEquals(48L * 1024 * 1024, BodyReader.ceiling(192L * 1024 * 1024))
        assertEquals(BodyReader.MOST, BodyReader.ceiling(512L * 1024 * 1024))
    }
}
