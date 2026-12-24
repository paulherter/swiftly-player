package de.paulherter.swiftly

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.DataReader
import androidx.media3.common.Format
import androidx.media3.common.util.ParsableByteArray
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.DefaultExtractorInput
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorInput
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.PositionHolder
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.TrackOutput
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.io.RandomAccessFile

/**
 * #92: a download the server converted has no seek table and no length. `converted-download.mkv` is such a file: 24 s, a key frame every
 * 2 s, written by ffmpeg into a pipe (`-f matroska pipe:1`), as the server does it.
 */
@UnstableApi
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class MatroskaIndexTest {
    @get:Rule val folder = TemporaryFolder()

    private fun file(bytes: (ByteArray) -> ByteArray = { it }): File =
        folder.newFile().apply { writeBytes(bytes(MatroskaIndexTest::class.java.getResourceAsStream("/converted-download.mkv")!!.readBytes())) }

    @Test fun everyKeyFrameHasAnEntry() {
        val index = MatroskaIndex.read(file())!!
        assertArrayEquals(LongArray(12) { it * 2_000_000L }, index.timesUs)
        assertTrue("the length is the last block's time", index.endUs in 23_900_000L..24_100_000L)
    }

    @Test fun everyEntryStandsAtACluster() {
        val f = file()
        RandomAccessFile(f, "r").use { raw -> for (at in MatroskaIndex.read(f)!!.positions) { raw.seek(at); assertEquals(0x1F43B675, raw.readInt()) } }
    }

    @Test fun aCutOffFileKeepsWhatIsWhole() {
        val index = MatroskaIndex.read(file { it.copyOf(it.size / 2) })!!
        assertEquals(0L, index.timesUs.first())
        assertTrue(index.timesUs.size in 4..8)
    }

    @Test fun anotherFileHasNoIndex() {
        assertNull(MatroskaIndex.read(file { ByteArray(200) { 7 } }))
        assertNull(MatroskaIndex.read(file { ByteArray(0) }))
    }

    @Test fun theTableAnswersWithTheEntryBeforeAndAfter() {
        val seeks = MatroskaIndex.Seeks(MatroskaIndex(longArrayOf(10, 20, 30), longArrayOf(0, 2, 4), 5), C.TIME_UNSET)
        assertEquals(5L, seeks.durationUs)
        val between = seeks.getSeekPoints(3)
        assertEquals(20L, between.first.position); assertEquals(30L, between.second.position)
        assertEquals(20L, seeks.getSeekPoints(2).first.position)
        assertEquals(30L, seeks.getSeekPoints(99).first.position)
    }

    @Test fun aStoredFileCanBeJumpedInAndANetworkOneIsLeftAlone() {
        val f = file()
        assertFalse("without the table Media3 cannot jump", Reading(f, Uri.parse("https://example.org/a.mkv")).untilTheTable().isSeekable)

        val stored = Reading(f, Uri.fromFile(f))
        val table = stored.untilTheTable()
        assertTrue(table.isSeekable)
        stored.jump(table.getSeekPoints(13_000_000).first.position, 13_000_000)
        val (time, flags) = stored.nextPicture()
        assertEquals("reading goes on at the key frame before the target", 12_000_000L, time)
        assertTrue(flags and C.BUFFER_FLAG_KEY_FRAME != 0)
    }

    /** Runs the app's own extractors over a file, as Media3's loader does. */
    private class Reading(private val f: File, uri: Uri) {
        private var raw = RandomAccessFile(f, "r")
        private var input = open(0)
        private val pictures = ArrayDeque<Pair<Long, Int>>()
        private var table: SeekMap? = null
        private val extractor = DolbyVisionBaseLayerExtractors({ false }).createExtractors(uri, emptyMap())
            .first { e -> runCatching { e.sniff(input) }.getOrDefault(false).also { input.resetPeekPosition() } }

        init {
            extractor.init(object : ExtractorOutput {
                override fun track(id: Int, type: Int): TrackOutput = Track { t, flags -> if (type == C.TRACK_TYPE_VIDEO) pictures += t to flags }
                override fun endTracks() {}
                override fun seekMap(seekMap: SeekMap) { table = seekMap }
            })
        }

        private fun open(at: Long): ExtractorInput {
            raw.seek(at)
            return DefaultExtractorInput(DataReader { b, o, n -> raw.read(b, o, n) }, at, f.length())
        }

        private fun step() {
            val to = PositionHolder()
            val result = extractor.read(input, to)
            assertTrue("the file ended too early", result != Extractor.RESULT_END_OF_INPUT)
            if (result == Extractor.RESULT_SEEK) input = open(to.position)
        }

        fun untilTheTable(): SeekMap { while (table == null) step(); return table!! }
        fun jump(position: Long, timeUs: Long) { pictures.clear(); extractor.seek(position, timeUs); input = open(position) }
        fun nextPicture(): Pair<Long, Int> { while (pictures.isEmpty()) step(); return pictures.first() }
    }

    private class Track(private val sample: (Long, Int) -> Unit) : TrackOutput {
        private val scratch = ByteArray(4096)
        override fun format(format: Format) {}
        override fun sampleData(input: DataReader, length: Int, allowEndOfInput: Boolean, sampleDataPart: Int) = input.read(scratch, 0, minOf(length, scratch.size))
        override fun sampleData(data: ParsableByteArray, length: Int, sampleDataPart: Int) = data.skipBytes(length)
        override fun sampleMetadata(timeUs: Long, flags: Int, size: Int, offset: Int, cryptoData: TrackOutput.CryptoData?) = sample(timeUs, flags)
    }
}
