package de.paulherter.swiftly

import android.media.AudioFormat
import androidx.media3.common.audio.AudioMixingUtil
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.util.UnstableApi
import org.junit.Assert.assertEquals
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder

@UnstableApi
class StereoMatrixTest {
    private fun impulse(channels: Int, active: Int, left: Int, right: Int) {
        fun format(n: Int) = AudioProcessor.AudioFormat(48_000, n, AudioFormat.ENCODING_PCM_16BIT)
        val input = ByteBuffer.allocateDirect(channels * 2).order(ByteOrder.nativeOrder())
        input.putShort(active * 2, 10000)
        val output = ByteBuffer.allocateDirect(4).order(ByteOrder.nativeOrder())
        AudioMixingUtil.mix(input, format(channels), output, format(2), stereoMatrix(channels), 1, false, true)
        val label = "$channels channels, input $active"
        assertEquals("$label left", left.toDouble(), output.getShort(0).toDouble(), 1.0)
        assertEquals("$label right", right.toDouble(), output.getShort(2).toDouble(), 1.0)
    }

    @Test fun centreDialogueReachesBothHeadphones() {
        for (n in listOf(3, 5, 6, 7, 8)) impulse(n, 2, 7071, 7071)
    }

    @Test fun monoAndFrontSignalsKeepTheirOriginalLevelAndSide() {
        impulse(1, 0, 10000, 10000)
        for (n in 2..8) {
            impulse(n, 0, 10000, 0)
            impulse(n, 1, 0, 10000)
        }
    }

    @Test fun bassAndBackCentreAreSharedAndSurroundsStayOnTheirSide() {
        for (n in 6..8) impulse(n, 3, 5000, 5000)
        impulse(7, 6, 5000, 5000)
        for ((n, back) in listOf(4 to 2, 5 to 3, 6 to 4, 7 to 4, 8 to 4, 8 to 6)) {
            val gain = if (n == 8) 5000 else 7071
            impulse(n, back, gain, 0)
            impulse(n, back + 1, 0, gain)
        }
    }
}
