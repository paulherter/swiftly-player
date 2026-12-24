package de.paulherter.swiftly

import android.graphics.SurfaceTexture
import android.os.Handler
import android.os.Looper
import android.view.Surface
import androidx.media3.common.MimeTypes
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.mediacodec.MediaCodecInfo
import androidx.media3.exoplayer.video.MediaCodecVideoRenderer
import androidx.media3.exoplayer.video.VideoRendererEventListener
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** F-421: a film prepared before its window stands must not open its decoder on a placeholder and move it afterwards. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ScreenFirstVideoTest {
    private val h264 = MediaCodecInfo.newInstance("c2.test.avc.decoder", MimeTypes.VIDEO_H264, MimeTypes.VIDEO_H264, null, false, true, false, false, false)

    private fun MediaCodecVideoRenderer.opens(): Boolean = MediaCodecVideoRenderer::class.java
        .getDeclaredMethod("shouldInitCodec", MediaCodecInfo::class.java).apply { isAccessible = true }.invoke(this, h264) as Boolean

    @Test fun theDecoderWaitsForTheFirstSurfaceOnly() {
        val app = RuntimeEnvironment.getApplication()
        val video = SwiftlyRenderersFactory(app, DelayAudioProcessor(), "auto").createRenderers(Handler(Looper.getMainLooper()),
            object : VideoRendererEventListener {}, object : androidx.media3.exoplayer.audio.AudioRendererEventListener {}, { }, { })
            .filterIsInstance<MediaCodecVideoRenderer>()
        assertEquals("one video renderer", 1, video.size)
        val r = video.single()
        assertEquals("no surface yet", false, r.opens())
        r.handleMessage(Renderer.MSG_SET_VIDEO_OUTPUT, null)
        assertEquals("still none", false, r.opens())
        r.handleMessage(Renderer.MSG_SET_VIDEO_OUTPUT, Surface(SurfaceTexture(0)))
        assertEquals("the screen's surface", true, r.opens())
        r.handleMessage(Renderer.MSG_SET_VIDEO_OUTPUT, null)
        assertEquals("in the background the decoder stays, as Media3 does it", true, r.opens())
    }
}
