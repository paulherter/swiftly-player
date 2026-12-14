package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

class AudioTrackMenuTest {
    private val json = """[{"index":1,"text":"English · TrueHD · 7.1","current":false},
        {"index":2,"text":"Deutsch · E-AC-3 · 5.1","current":true},{"index":3,"text":"日本語 · AAC · Stereo","current":false}]"""

    @Test fun the_menu_lists_every_server_track() {
        val list = serverAudioRead(json)
        assertEquals(listOf(1, 2, 3), list.map { it.index })
        assertEquals("Deutsch · E-AC-3 · 5.1", list[1].text)
        assertEquals(2, audioSelectedOf(list))
    }

    @Test fun a_title_without_server_streams_gives_an_empty_list() {
        assertEquals(emptyList<ServerAudio>(), serverAudioRead("[]"))
        assertEquals(emptyList<ServerAudio>(), serverAudioRead("nonsense"))
        assertEquals(-1, audioSelectedOf(emptyList()))
    }

    @Test fun a_decodable_track_is_selected_in_the_player_and_another_reloads_the_stream() {
        assertEquals(AudioPick.Direct(101), audioPick(2, 101))
        assertEquals(AudioPick.Direct(0), audioPick(1, 0))
        assertEquals(AudioPick.Reload(1), audioPick(1, -1))
    }

    @Test fun the_decoder_list_names_what_the_device_or_ffmpeg_decodes_and_always_pcm() {
        val list = audioCodecsDecodable { it == "audio/eac3" || it == "audio/mp4a-latm" }
        assertEquals(listOf("aac", "eac3", "pcm"), list)
        assertEquals(listOf("pcm"), audioCodecsDecodable { false })
    }
}
