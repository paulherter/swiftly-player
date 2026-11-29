package de.paulherter.swiftly

import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.text.CuesWithTiming
import org.junit.Assert.assertEquals
import org.junit.Test

/** Contract line 2/14: an external file's back-to-back cues leave no blank frame. */
@UnstableApi
class SubtitleChainTest {
    private fun cue(text: String, startS: Double, endS: Double) =
        CuesWithTiming(listOf(Cue.Builder().setText(text).build()), (startS * 1_000_000).toLong(), ((endS - startS) * 1_000_000).toLong())

    /** The core's rule (`chain_ends`, gap under 500 ms), restated for the host test. */
    private val rule = { s: List<Double>, e: List<Double> ->
        e.mapIndexed { i, end -> if (i + 1 < s.size && s[i + 1] - end < 0.5 && s[i + 1] >= end) s[i + 1] else end }
    }

    @Test fun aSmallGapIsClosed() {
        val held = SubtitleChain.heldDurations(listOf(cue("a", 1.0, 2.0), cue("b", 2.04, 3.0), cue("c", 5.0, 6.0)), rule)
        assertEquals(mapOf((1_000_000L to 1_000_000L) to 1_040_000L), held)
    }

    @Test fun exactlyBackToBackNeedsNoChange() {
        assertEquals(emptyMap<Pair<Long, Long>, Long>(), SubtitleChain.heldDurations(listOf(cue("a", 1.0, 2.0), cue("b", 2.0, 3.0)), rule))
    }

    /** A parser that hands out two cues 40 ms apart, as Media3 does for a whole external file (the real SRT parser needs Android's TextUtils). */
    private class TwoCues : androidx.media3.extractor.text.SubtitleParser {
        override fun getCueReplacementBehavior() = androidx.media3.common.Format.CUE_REPLACEMENT_BEHAVIOR_REPLACE
        override fun parse(data: ByteArray, offset: Int, length: Int, outputOptions: androidx.media3.extractor.text.SubtitleParser.OutputOptions,
                           output: androidx.media3.common.util.Consumer<CuesWithTiming>) {
            output.accept(cue("A", 1.0, 2.0)); output.accept(cue("B", 2.04, 3.0))
        }
        override fun parse(data: ByteArray, outputOptions: androidx.media3.extractor.text.SubtitleParser.OutputOptions,
                           output: androidx.media3.common.util.Consumer<CuesWithTiming>) = parse(data, 0, data.size, outputOptions, output)
        private fun cue(text: String, startS: Double, endS: Double) =
            CuesWithTiming(listOf(Cue.Builder().setText(text).build()), (startS * 1_000_000).toLong(), ((endS - startS) * 1_000_000).toLong())
    }

    @Test fun theParserPathHoldsAnExternalFilesCuesToTheNextStart() {
        val factory = object : androidx.media3.extractor.text.SubtitleParser.Factory {
            override fun supportsFormat(format: androidx.media3.common.Format) = true
            override fun getCueReplacementBehavior(format: androidx.media3.common.Format) = androidx.media3.common.Format.CUE_REPLACEMENT_BEHAVIOR_REPLACE
            override fun create(format: androidx.media3.common.Format): androidx.media3.extractor.text.SubtitleParser = TwoCues()
        }
        val out = ArrayList<CuesWithTiming>()
        RecordingSubtitleParsers(SubtitleCueTable(), factory, rule).create(androidx.media3.common.Format.Builder().build())
            .parse(ByteArray(0), androidx.media3.extractor.text.SubtitleParser.OutputOptions.allCues(), androidx.media3.common.util.Consumer { out += it })
        val sorted = out.sortedBy { it.startTimeUs }
        assertEquals(2, sorted.size)
        assertEquals("the first cue stays until the second starts", sorted[1].startTimeUs, sorted[0].endTimeUs)
    }
}
