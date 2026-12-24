package de.paulherter.swiftly

import androidx.media3.common.C
import androidx.media3.common.DataReader
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.ParsableByteArray
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.DefaultExtractorInput
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.PositionHolder
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.TrackOutput
import androidx.media3.extractor.text.CueDecoder
import androidx.media3.extractor.text.SubtitleExtractor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** #77: an SRT file next to the film keeps its times through any number of jumps: every line comes at the time the file names. */
@UnstableApi
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ExternalSubtitleSeekTest {
    /** Line n runs from n × 4 s for 2 s and says its own number. */
    private val srt = (0 until 150).joinToString("\n") { n ->
        fun at(s: Int) = "%02d:%02d:%02d,000".format(s / 3600, s / 60 % 60, s % 60)
        "${n + 1}\n${at(n * 4)} --> ${at(n * 4 + 2)}\nLine $n\n"
    }.toByteArray()

    private val lines = ArrayList<Pair<Long, String>>()
    private val track = object : TrackOutput {
        private var bytes = ByteArray(0)
        override fun format(format: Format) {}
        override fun sampleData(input: DataReader, length: Int, allowEndOfInput: Boolean, sampleDataPart: Int): Int = error("cues come as byte arrays")
        override fun sampleData(data: ParsableByteArray, length: Int, sampleDataPart: Int) { bytes = ByteArray(length).also { data.readBytes(it, 0, length) } }
        override fun sampleMetadata(timeUs: Long, flags: Int, size: Int, offset: Int, cryptoData: TrackOutput.CryptoData?) {
            val cues = CueDecoder().decode(timeUs, bytes, 0, size)
            lines += timeUs to cues.cues.joinToString { it.text.toString() }
        }
    }

    private fun read(e: Extractor) {
        var at = 0
        val input = DefaultExtractorInput(DataReader { b, o, n -> if (at >= srt.size) C.RESULT_END_OF_INPUT else minOf(n, srt.size - at).also { srt.copyInto(b, o, at, at + it); at += it } },
            0, srt.size.toLong())
        while (e.read(input, PositionHolder()) != Extractor.RESULT_END_OF_INPUT) {}
    }

    @Test fun afterManyJumpsEveryLineStillHasItsOwnTime() {
        val format = Format.Builder().setId("datei:3").setSampleMimeType(MimeTypes.APPLICATION_SUBRIP).build()
        val table = SubtitleCueTable()
        val e = SubtitleExtractor(RecordingSubtitleParsers(table, chainEnds = { _, ends -> ends }).create(format), format)
        e.init(object : ExtractorOutput {
            override fun track(id: Int, type: Int) = track
            override fun endTracks() {}
            override fun seekMap(seekMap: SeekMap) {}
        })
        read(e)
        for (target in listOf(300, 40, 500, 41, 120, 121, 8, 590, 200)) {
            lines.clear()
            e.seek(0, target * 1_000_000L)
            read(e)
            assertTrue("lines after a jump to $target s", lines.isNotEmpty())
            for ((time, text) in lines) assertEquals("after a jump to $target s", "Line ${time / 4_000_000}", text)
            assertEquals("the app's own table at $target s", if (target % 4 < 2) listOf("Line ${target / 4}") else emptyList<String>(),
                table.activeAt("1:datei:3", target * 1_000_000L).map { it.text.toString() })
        }
    }
}
