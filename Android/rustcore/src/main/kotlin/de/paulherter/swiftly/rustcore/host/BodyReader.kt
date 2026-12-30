package de.paulherter.swiftly.rustcore.host

import java.io.IOException
import java.io.InputStream

/**
 * Reads an answer into memory with a ceiling. `readBytes()` has none, and while it grows its buffer it holds the answer up to
 * three times: a server that ignores `Range` and sends the whole film closed the app with an `OutOfMemoryError` that way.
 */
object BodyReader {
    /** The answer is larger than anything the app asks for. The core sees it as a failed answer, like on the other systems. */
    class TooLarge(limit: Long) : IOException("answer larger than $limit bytes")

    /** The ceiling of the core's own transport (`MAX_RESPONSE_BYTES`). */
    const val MOST = 64L * 1024 * 1024

    private const val PIECE = 64 * 1024

    /** The ceiling on this device: a small heap gets less, the answer still has to be handed on. */
    fun ceiling(heap: Long = Runtime.getRuntime().maxMemory()): Long = minOf(MOST, heap / 4)

    /** What a request may bring back: the bytes it names in `Range`, whatever the server makes of them, else [ceiling]. */
    fun limit(range: String?, ceiling: Long = ceiling()): Long {
        val (from, to) = range?.let { Regex("""\s*bytes=(\d+)-(\d+)\s*""").matchEntire(it) }?.destructured ?: return ceiling
        val first = from.toLongOrNull() ?: return ceiling
        val last = to.toLongOrNull() ?: return ceiling
        return if (last < first) ceiling else minOf(ceiling, last - first + 1)
    }

    /**
     * @param declared the length the server names, or -1.
     * @throws TooLarge before a byte is read if [declared] is over [limit], else as soon as the answer passes it.
     */
    fun read(stream: InputStream, declared: Long, limit: Long): ByteArray {
        if (declared > limit) throw TooLarge(limit)
        if (declared >= 0) {
            val whole = ByteArray(declared.toInt())
            var have = 0
            while (have < whole.size) {
                val n = stream.read(whole, have, whole.size - have)
                // A 304 names a length without a body; an answer that breaks off is the connection's own exception.
                if (n < 0) return whole.copyOf(have)
                have += n
            }
            return whole
        }
        // No length (compressed or in chunks): pieces side by side, put together once.
        val pieces = ArrayList<ByteArray>()
        var size = 0L
        while (true) {
            val piece = ByteArray(PIECE)
            var have = 0
            while (have < piece.size) {
                val n = stream.read(piece, have, piece.size - have)
                if (n < 0) break
                have += n
            }
            size += have
            if (size > limit) throw TooLarge(limit)
            if (have > 0) pieces += if (have == piece.size) piece else piece.copyOf(have)
            if (have < piece.size) break
        }
        val whole = ByteArray(size.toInt())
        var at = 0
        for (i in pieces.indices) { pieces[i].copyInto(whole, at); at += pieces[i].size }
        return whole
    }
}
