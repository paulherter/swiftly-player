package de.paulherter.swiftly

import org.json.JSONArray

/**
 * The audio menu lists the server's tracks (the core's `audioServerList`), not only what the player can decode: a
 * transcoding server delivers a track the device cannot decode itself, and Android TV decoders often accept one only.
 */
internal data class ServerAudio(val index: Int, val text: String, val current: Boolean)

internal fun serverAudioRead(json: String): List<ServerAudio> {
    val a = runCatching { JSONArray(json) }.getOrNull() ?: return emptyList()
    return (0 until a.length()).map { a.getJSONObject(it) }
        .map { ServerAudio(it.getInt("index"), it.optString("text"), it.optBoolean("current")) }
}

/** What picking a server track does. */
internal sealed interface AudioPick {
    /** The player holds this track itself (Direct Play, decodable): select it, no reload. */
    data class Direct(val playerId: Int) : AudioPick
    /** The player has no such track: ask the server for it (`AudioStreamIndex`) and reload at the position. */
    data class Reload(val serverIndex: Int) : AudioPick
}

/**
 * `playerId` is the core's answer for the picked server track (`audioPlayerTrack`): -1 when the player has none.
 * `decodable`: the player can decode that track (device or FFmpeg extension). A listed track it cannot decode would stay
 * silent, so it takes the reload path too: the core asks the server for exactly this track (a transcode) at the same position.
 */
internal fun audioPick(serverIndex: Int, playerId: Long, decodable: Boolean = true): AudioPick =
    if (playerId >= 0 && decodable) AudioPick.Direct(playerId.toInt()) else AudioPick.Reload(serverIndex)

/** The row that shows as chosen: the one the core marks as playing, else the first the player reports. */
internal fun audioSelectedOf(list: List<ServerAudio>): Int = list.firstOrNull { it.current }?.index ?: -1

/**
 * The sound formats the device decodes, as the core names them. `decodes` answers for one MIME type (a device decoder or the
 * FFmpeg extension). The core asks the server for a wanted track outside this list right at the start, so the first stream
 * already carries it and the player never falls back to another track.
 */
internal fun audioCodecsDecodable(decodes: (String) -> Boolean): List<String> {
    val mimes = listOf(
        "aac" to "audio/mp4a-latm", "ac3" to "audio/ac3", "eac3" to "audio/eac3", "dts" to "audio/vnd.dts",
        "dtshd" to "audio/vnd.dts.hd", "truehd" to "audio/true-hd", "flac" to "audio/flac", "opus" to "audio/opus",
        "mp3" to "audio/mpeg", "vorbis" to "audio/vorbis", "alac" to "audio/alac")
    // Raw PCM needs no decoder.
    return mimes.filter { decodes(it.second) }.map { it.first } + "pcm"
}

/**
 * Items in the order of the file's own tracks. Media3 names a track group after its place in the file (`"3"`; behind a
 * merge with side files `"0:3"`), while the groups it hands out follow the renderers. A group name that is no number keeps
 * its place among the others (stable sort).
 */
internal fun <T> inContainerOrder(items: List<T>, id: (T) -> String?): List<T> {
    fun key(item: T): List<Int>? = id(item)?.split(':')?.map { it.toIntOrNull() ?: return null }
    if (items.any { key(it) == null }) return items
    return items.sortedWith { a, b ->
        val x = key(a)!!; val y = key(b)!!
        (0 until minOf(x.size, y.size)).firstNotNullOfOrNull { i -> x[i].compareTo(y[i]).takeIf { it != 0 } } ?: x.size.compareTo(y.size)
    }
}
