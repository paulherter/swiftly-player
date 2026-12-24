package de.paulherter.swiftly

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.datasource.DataSource
import androidx.media3.exoplayer.hls.DefaultHlsExtractorFactory
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.extractor.text.SubtitleParser

/**
 * **A channel's playlist, opened with every track its stream carries** (F-123). Media3 by default trusts the playlist's `CODECS`
 * line and prepares without reading a piece of the stream. That line names picture and sound only, so a broadcast's DVB subtitle
 * never became a track: the menu showed the tick, the picture stayed empty. Here the first piece is read
 * before the tracks are announced; it is loaded anyway. `null`: not a playlist, the usual sources know it.
 */
@OptIn(UnstableApi::class)
internal fun channelSource(sources: DataSource.Factory, item: MediaItem, parsers: SubtitleParser.Factory? = null): MediaSource? {
    val at = item.localConfiguration ?: return null
    if (Util.inferContentTypeForUriAndMimeType(at.uri, at.mimeType) != C.CONTENT_TYPE_HLS) return null
    // No caption track on suspicion: Media3 adds an empty CEA-608 one to every stream whose playlist does not speak of captions, and the
    // menu would offer it beside the real subtitle.
    val pieces = DefaultHlsExtractorFactory(0, false)
    return HlsMediaSource.Factory(sources).setExtractorFactory(pieces).setAllowChunklessPreparation(false).also { f -> parsers?.let(f::setSubtitleParserFactory) }.createMediaSource(item)
}
