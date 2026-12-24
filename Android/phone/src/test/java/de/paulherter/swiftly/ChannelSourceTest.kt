package de.paulherter.swiftly

import android.content.Context
import android.net.Uri
import android.os.Looper
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File

/** F-123: a channel's DVB subtitle is a track of the player, although the playlist names picture and sound only. And it is the only one: no empty caption track beside it. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ChannelSourceTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()

    /** The test server's channel 102: picture, two sounds, a DVB subtitle; the playlist as Jellyfin writes it. */
    private fun channel(): MediaItem {
        File("../../xtask/assets/fixture-live-seg-tracks.ts").copyTo(folder.newFile("0.ts"), overwrite = true)
        folder.newFile("live.m3u8").writeText("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:3\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:2.000000,\n0.ts\n#EXT-X-ENDLIST\n")
        val master = folder.newFile("master.m3u8")
        master.writeText("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8192000,CODECS=\"avc1.42401F,mp4a.40.2\",RESOLUTION=1280x720,FRAME-RATE=24\nlive.m3u8\n")
        return MediaItem.fromUri(Uri.fromFile(master))
    }

    private fun kinds(source: MediaSource): List<Int> {
        val player = ExoPlayer.Builder(context).build()
        var found: Tracks? = null
        player.addListener(object : Player.Listener { override fun onTracksChanged(tracks: Tracks) { if (!tracks.isEmpty) found = tracks } })
        player.setMediaSource(source)
        player.prepare()
        val end = System.currentTimeMillis() + 20_000
        while (found == null && player.playerError == null && System.currentTimeMillis() < end) { shadowOf(Looper.getMainLooper()).idle(); Thread.sleep(10) }
        val error = player.playerError
        player.release()
        assertNull(error)
        return found?.groups.orEmpty().map { it.type }
    }

    /**
     * The sounds are one track, on Media3's own way too: its HLS source keeps the first sound of a piece and drops the others
     * (`HlsSampleStreamWrapper.track`, one queue each for sound, picture and metadata). Another sound comes from the server.
     */
    @Test fun theSubtitleIsATrackBesideTheSound() {
        val kinds = kinds(channelSource(DefaultDataSource.Factory(context), channel())!!)
        assertEquals("subtitle", 1, kinds.count { it == C.TRACK_TYPE_TEXT })
        assertEquals("sounds", 1, kinds.count { it == C.TRACK_TYPE_AUDIO })
    }

    /** Why [channelSource] exists: Media3's own way knows the playlist's line only. Fails once Media3 finds the subtitle itself. */
    @Test fun mediaThreesOwnWayMissesTheSubtitle() {
        val kinds = kinds(HlsMediaSource.Factory(DefaultDataSource.Factory(context)).createMediaSource(channel()))
        assertTrue(kinds.isNotEmpty())
        assertEquals(0, kinds.count { it == C.TRACK_TYPE_TEXT })
    }

    @Test fun onlyAPlaylistIsOpenedThisWay() {
        assertNull(channelSource(DefaultDataSource.Factory(context), MediaItem.fromUri("http://10.0.2.2/live/stream.ts")))
    }
}
