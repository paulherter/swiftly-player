package de.paulherter.swiftly

import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.SeekPoint
import java.io.File
import java.io.RandomAccessFile

/**
 * **A seek table for a stored Matroska file that has none** (#92). A download with a chosen sound track or size is written by the server
 * while it converts, so its file ends without cues and its header names no length. Media3 calls such a file not seekable and sends every
 * jump, also the resume point, back to the start. The file is complete on the device, so the table is read from it: one entry per cluster
 * whose first picture is a key frame (every cluster when there is no picture track).
 *
 * Only element heads are read; the blocks themselves are skipped by their size.
 */
internal class MatroskaIndex(val positions: LongArray, val timesUs: LongArray, val endUs: Long) {
    companion object {
        /** `null` when the file is no Matroska file or has no usable cluster. A cut-off end is no error: what is whole counts. */
        fun read(file: File): MatroskaIndex? = runCatching { RandomAccessFile(file, "r").use { Scan(Heads(it)).run() } }.getOrNull()
    }

    /** Buffered reads at any place of the file. */
    private class Heads(private val raw: RandomAccessFile) {
        val length = raw.length()
        private val buffer = ByteArray(4096)
        private var from = 0L
        private var filled = 0

        fun byte(at: Long): Int {
            if (at < from || at >= from + filled) {
                if (at >= length) throw java.io.EOFException()
                raw.seek(at)
                filled = raw.read(buffer)
                from = at
                if (filled <= 0) throw java.io.EOFException()
            }
            return buffer[(at - from).toInt()].toInt() and 0xFF
        }

        fun number(at: Long, bytes: Int): Long { var v = 0L; for (i in 0 until bytes) v = (v shl 8) or byte(at + i).toLong(); return v }
        /** Bytes of the variable-length number at [at]. */
        fun width(at: Long): Int = Integer.numberOfLeadingZeros(byte(at)) - 23
    }

    /** One element: its id, where its content starts and ends (`UNKNOWN` for a size the writer left open). */
    private class Element(val id: Long, val start: Long, val content: Long, val end: Long)

    private class Scan(private val h: Heads) {
        private var scaleNs = 1_000_000L
        private var picture = -1L
        private var clusterTicks = 0L
        private val positions = ArrayList<Long>()
        private val times = ArrayList<Long>()
        private var endUs = 0L

        fun element(at: Long): Element {
            val idWidth = h.width(at)
            if (idWidth !in 1..4) throw java.io.IOException("no element at $at")
            val sizeAt = at + idWidth
            val sizeWidth = h.width(sizeAt)
            if (sizeWidth !in 1..8) throw java.io.IOException("no size at $sizeAt")
            val open = (1L shl (7 * sizeWidth)) - 1
            val size = h.number(sizeAt, sizeWidth) and open
            val content = sizeAt + sizeWidth
            return Element(h.number(at, idWidth), at, content, if (size == open) UNKNOWN else content + size)
        }

        fun run(): MatroskaIndex? {
            val head = element(0)
            if (head.id != EBML) return null
            val segment = element(head.end)
            if (segment.id != SEGMENT) return null
            var at = segment.content
            try {
                while (at < h.length) {
                    val e = element(at)
                    at = when (e.id) {
                        INFO -> { each(e) { if (it.id == TIMESTAMP_SCALE) scaleNs = value(it) }; e.end }
                        TRACKS -> { each(e) { if (it.id == TRACK_ENTRY) track(it) }; e.end }
                        CLUSTER -> cluster(e)
                        else -> e.end
                    }
                    if (at == UNKNOWN) break
                }
            } catch (_: java.io.IOException) {}
            return if (positions.isEmpty()) null else MatroskaIndex(positions.toLongArray(), times.toLongArray(), endUs)
        }

        private fun value(e: Element) = h.number(e.content, (e.end - e.content).toInt())

        private inline fun each(parent: Element, child: (Element) -> Unit) {
            var at = parent.content
            while (at < parent.end) { val e = element(at); child(e); at = e.end }
        }

        private fun track(entry: Element) {
            var number = -1L; var type = 0L
            each(entry) { if (it.id == TRACK_NUMBER) number = value(it) else if (it.id == TRACK_TYPE) type = value(it) }
            if (type == PICTURE_TRACK && picture < 0) picture = number
        }

        /** Reads one cluster and returns where the next element starts; with an open size that is the first head that belongs one level up. */
        private fun cluster(c: Element): Long {
            clusterTicks = 0
            var decided = false
            var at = c.content
            while (at < minOf(c.end, h.length)) {
                val e = element(at)
                if (c.end == UNKNOWN && e.id in ABOVE_CLUSTER) return at
                when (e.id) {
                    TIMESTAMP -> clusterTicks = value(e)
                    SIMPLE_BLOCK, BLOCK_GROUP -> {
                        val block = block(e)
                        endUs = maxOf(endUs, block.timeUs)
                        if (!decided && (picture < 0 || block.track == picture)) {
                            decided = true
                            if (block.key || picture < 0) { positions += c.start; times += block.timeUs }
                        }
                    }
                }
                at = e.end
            }
            return if (c.end == UNKNOWN) at else c.end
        }

        private class Block(val track: Long, val timeUs: Long, val key: Boolean)

        private fun block(e: Element): Block {
            var body = e.content
            var key = true
            // In a group a block that names no other block it refers to is a key frame.
            if (e.id == BLOCK_GROUP) each(e) { if (it.id == BLOCK) body = it.content else if (it.id == REFERENCE) key = false }
            val width = h.width(body)
            val track = h.number(body, width) and ((1L shl (7 * width)) - 1)
            val offset = h.number(body + width, 2).toShort()
            if (e.id == SIMPLE_BLOCK) key = h.byte(body + width + 2) and 0x80 != 0
            return Block(track, (clusterTicks + offset) * scaleNs / 1000, key)
        }
    }

    /** The table as Media3 asks for it: the entry at or before the time, and the one after it. */
    @UnstableApi
    class Seeks(private val index: MatroskaIndex, private val named: Long) : SeekMap {
        override fun isSeekable() = true
        override fun getDurationUs(): Long = if (named != C.TIME_UNSET) named else index.endUs
        override fun getSeekPoints(timeUs: Long): SeekMap.SeekPoints {
            val found = index.timesUs.binarySearch(timeUs)
            val i = (if (found >= 0) found else -found - 2).coerceAtLeast(0)
            val at = SeekPoint(index.timesUs[i], index.positions[i])
            return if (at.timeUs >= timeUs || i == index.timesUs.lastIndex) SeekMap.SeekPoints(at)
                else SeekMap.SeekPoints(at, SeekPoint(index.timesUs[i + 1], index.positions[i + 1]))
        }
    }
}

private const val UNKNOWN = Long.MAX_VALUE
private const val EBML = 0x1A45DFA3L
private const val SEGMENT = 0x18538067L
private const val INFO = 0x1549A966L
private const val TIMESTAMP_SCALE = 0x2AD7B1L
private const val TRACKS = 0x1654AE6BL
private const val TRACK_ENTRY = 0xAEL
private const val TRACK_NUMBER = 0xD7L
private const val TRACK_TYPE = 0x83L
private const val PICTURE_TRACK = 1L
private const val CLUSTER = 0x1F43B675L
private const val TIMESTAMP = 0xE7L
private const val SIMPLE_BLOCK = 0xA3L
private const val BLOCK_GROUP = 0xA0L
private const val BLOCK = 0xA1L
private const val REFERENCE = 0xFBL
/** Cluster, Cues, Tags, SeekHead, Info, Tracks, Attachments, Chapters. */
private val ABOVE_CLUSTER = setOf(CLUSTER, 0x1C53BB6BL, 0x1254C367L, 0x114D9B74L, INFO, TRACKS, 0x1941A469L, 0x1043A770L)
