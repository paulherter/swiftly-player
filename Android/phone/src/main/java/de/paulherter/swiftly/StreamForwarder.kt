package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.host.RedirectWay
import de.paulherter.swiftly.rustcore.host.SignIn
import de.paulherter.swiftly.rustcore.host.ledElsewhere
import de.paulherter.swiftly.rustcore.host.withOwnRedirects
import okhttp3.Call
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URI
import java.security.SecureRandom
import java.util.Collections
import java.util.IdentityHashMap
import java.util.concurrent.TimeUnit

/**
 * **The relay in front of libVLC, for servers behind an outpost (issue #4).** Mirrors
 * `StreamForwarder` in JellyfinKit; behavior and limits as there, tests in
 * `StreamNextLeaderTests`.
 *
 * libVLC cannot set arbitrary headers. Behind Cloudflare Access, Authelia or Pangolin the app
 * therefore fetches the stream itself: a small HTTP service on `127.0.0.1:<port>` accepts VLC's
 * request, fetches the same address from the server with the custom headers via [OwnHeadersCatch],
 * and streams status, seek headers and body through.
 *
 * **Why OkHttp rather than the relay in the kernel** (`Kern.stromAdresse`): that one ran on
 * swift-corelibs-foundation, where `suspend()` does not pause a transfer and a cancelled task does
 * not report its end. On pause it kept loading up to the 64 MiB cap, and after closing the player
 * the request kept running at the server. Here reads and writes block: if VLC does not read
 * (pause), the write blocks, nothing more is read, and TCP throttles the server with no buffer.
 * If VLC closes the connection, the next write fails and the call is aborted at once.
 *
 * - **Only when headers are configured**, otherwise the address stays unchanged.
 * - **Only on 127.0.0.1**, and each origin gets a random token (128 bit) as first path segment;
 *   a foreign app does not know it and gets 404. Of the connections that never name it only the newest few stay open.
 * - **Closes with the film:** when the last player that [hold]s it lets go, port, connections and requests end.
 * - **Range passes through 1:1**, `Content-Range`/`Content-Length` returned unchanged.
 * - **HLS:** absolute and root-relative addresses in playlists are rewritten, seen from where the list came from. What it
 *   names outside the own server, and everything in a list of another server, is left to the player, without the sign-in.
 */
class StreamForwarder(
    /** The custom headers for an address; empty means: do not redirect. */
    private val headers: (String) -> Map<String, String>,
    /** The caller that attaches the headers (in the app [OwnHeadersCatch]). */
    clientApi: OkHttpClient,
    /** Only method, path, status: never values, never queries. */
    private val report: (String) -> Unit = {},
) {
    companion object {
        /** The one for the app. Tests build their own. */
        val gemeinsam: StreamForwarder by lazy {
            StreamForwarder(
                headers = ::ownHeadersFields,
                clientApi = OkHttpClient.Builder().addInterceptor(OwnHeadersCatch).build(),
                report = { AppLog.writeOut(it) },
            )
        }

        /** Playlists are small; anything larger is not one. */
        const val ListsLimit = 4 shl 20
        /**
         * So many connections may be open without having named the token; the player does that at once. Beyond it the oldest closes, so
         * another app that says nothing never keeps the player out. With the token they are the player's and are not counted.
         */
        internal const val MostStrangers = 32
        /** How much of an answer is looked at to know a playlist by its beginning. */
        private const val ListStart = 64L

        /** Whether a body that begins with [head] is a playlist, whatever its type and its name say. */
        internal fun startsList(head: ByteArray): Boolean =
            String(head, Charsets.UTF_8).removePrefix("\uFEFF").trimStart(' ', '\t', '\r', '\n').startsWith("#EXTM3U")

        /**
         * Whether the type leaves open what a body is, so that its beginning has to tell. Picture and sound are named clearly: their head
         * goes on at once, as a slow tuner may send the first bytes long after it and the player waits only eight seconds. The types of
         * playlists (`audio/mpegurl`) are known before this is asked.
         */
        internal fun typeIsOpen(type: String): Boolean =
            type.trim().lowercase().let { t -> listOf("video/", "audio/", "image/").none(t::startsWith) }

        /** Whether an answer with this `Content-Range` is only a part of its file. */
        internal fun isPart(range: String?): Boolean {
            val (from, until, total) = Regex("bytes (\\d+)-(\\d+)/(\\d+)").matchEntire(range ?: return false)?.destructured ?: return false
            return from.toLong() > 0 || until.toLong() + 1 < total.toLong()
        }

        /** Chunk size when passing through. */
        private const val Piece = 64 shl 10
    }

    private val session: OkHttpClient = clientApi.newBuilder()
        .withOwnRedirects()
        .cache(null)
        // Idle time between two reads, not total duration: a movie runs for hours.
        .readTimeout(60, TimeUnit.SECONDS)
        .callTimeout(0, TimeUnit.MILLISECONDS)
        .build()

    private val barrier = Any()
    private var listener: ServerSocket? = null
    private var port = 0
    private val originMark = HashMap<String, String>()
    private val markOrigin = HashMap<String, String>()

    /** A connection and its request at the server; [call] is only set under the lock, while the connection still counts. */
    private class Connection(val socket: Socket) {
        var call: Call? = null
        /** The server has answered, or never will. */
        @Volatile var answered = false
        fun end() { call?.cancel(); runCatching { socket.close() } }
    }
    private val connections = LinkedHashSet<Connection>()
    /** Those among them that have not named the token yet, the oldest first. */
    private val strangers = LinkedHashSet<Connection>()
    private val holders: MutableSet<Any> = Collections.newSetFromMap(IdentityHashMap())

    // MARK: How long

    /** [player] is about to open addresses of this forwarder. */
    fun hold(player: Any) { synchronized(barrier) { holders.add(player) } }

    /** [player] has closed its title. With the last one everything closes. */
    fun letGo(player: Any) { synchronized(barrier) { if (holders.remove(player) && holders.isEmpty()) end() } }

    /** Port, connections and requests end, and the tokens no longer count; the next address starts anew. */
    internal fun end() {
        val (s, open) = synchronized(barrier) {
            (listener to connections.toList()).also { listener = null; connections.clear(); strangers.clear(); originMark.clear(); markOrigin.clear() }
        }
        if (s == null && open.isEmpty()) return
        // Not on the main thread, where this is asked for: closing is network work.
        Thread({ runCatching { s?.close() }; open.forEach { it.end() } }, "Stromweiterleiter.Ende").apply { isDaemon = true }.start()
    }

    // MARK: Address

    /**
     * The address VLC should get. Unchanged without configured headers, for anything but `http(s)`,
     * and when listening is not possible.
     */
    fun address(url: String): String {
        if (headers(url).isEmpty()) return url
        val u = runCatching { URI(url) }.getOrNull() ?: return url
        val schema = u.scheme?.lowercase() ?: return url
        if (schema != "http" && schema != "https") return url
        val computer = u.rawAuthority?.substringAfterLast('@') ?: return url
        if (computer.isEmpty()) return url
        val provenance = "$schema://$computer"
        synchronized(barrier) {
            val p = listenLocked() ?: return url
            val mark = markOrigin.getOrPut(provenance) {
                newMark().also { originMark[it] = provenance }
            }
            val path = u.rawPath.takeUnless { it.isNullOrEmpty() } ?: "/"
            val query = u.rawQuery?.let { "?$it" } ?: ""
            return "http://127.0.0.1:$p/$mark$path$query"
        }
    }

    /** The port currently listened on; 0 while not. */
    val currentPort: Int get() = synchronized(barrier) { if (listener == null) 0 else port }

    /** The address at the server from VLC's request path; `null` for a wrong token. */
    internal fun target(requestPath: String): Pair<String, String>? {
        if (!requestPath.startsWith("/")) return null
        val without = requestPath.substring(1)
        val end = without.indexOfFirst { it == '/' || it == '?' }.let { if (it < 0) without.length else it }
        val mark = without.substring(0, end)
        var rest = without.substring(end)
        if (!rest.startsWith("/")) rest = "/$rest"
        val provenance = synchronized(barrier) { originMark[mark] } ?: return null
        return (provenance + rest) to mark
    }

    private fun newMark(): String {
        val b = ByteArray(16).also { SecureRandom().nextBytes(it) }
        return b.joinToString("") { "%02x".format(it) }
    }

    // MARK: Listening

    /** After a restart the same port first, since VLC may still hold the old address. **Lock held.** */
    private fun listenLocked(): Int? {
        listener?.let { return port }
        val s = runCatching { bind(port) }.getOrNull() ?: runCatching { bind(0) }.getOrNull()
        if (s == null) { report("[Weiterleiter] Lauschen gescheitert"); return null }
        listener = s
        port = s.localPort
        report("[Weiterleiter] lauscht auf 127.0.0.1:$port")
        Thread({ accept(s) }, "Stromweiterleiter").apply { isDaemon = true }.start()
        return port
    }

    private fun bind(p: Int): ServerSocket = ServerSocket().apply {
        reuseAddress = true
        bind(InetSocketAddress(InetAddress.getByName("127.0.0.1"), p), 16)
    }

    private fun accept(s: ServerSocket) {
        while (true) {
            val v = try { s.accept() } catch (_: IOException) {
                synchronized(barrier) { if (listener === s) listener = null }
                runCatching { s.close() }
                report("[Weiterleiter] Lauscher beendet")
                return
            }
            val one = Connection(v)
            val tooMany = synchronized(barrier) {
                if (listener !== s) { runCatching { v.close() }; return }
                connections.add(one)
                strangers.add(one)
                strangers.first().takeIf { strangers.size > MostStrangers }?.also { strangers.remove(it) }
            }
            tooMany?.end()
            Thread({
                try { operate(one) } catch (_: Exception) {} finally {
                    synchronized(barrier) { connections.remove(one); strangers.remove(one) }
                    runCatching { v.close() }
                }
            }, "Stromweiterleiter.Verbindung").apply { isDaemon = true }.start()
        }
    }

    // MARK: One connection

    private fun operate(one: Connection) {
        val v = one.socket
        v.soTimeout = 30_000
        val input = java.io.BufferedInputStream(v.getInputStream())
        val from = v.getOutputStream()
        val petition = RequestHeader.read(input) ?: return
        if (petition.procedure != "GET" && petition.procedure != "HEAD") {
            from.write(header(405, mapOf("Allow" to "GET, HEAD"), 0)); return
        }
        val (url, mark) = target(petition.target) ?: run {
            report("[Weiterleiter] fremde Marke abgewiesen")
            from.write(header(404, emptyMap(), 0)); return
        }
        synchronized(barrier) { strangers.remove(one) }
        val r = Request.Builder().url(url).method(petition.procedure, null)
        // Pass through what matters for seeking. Cookies and Icy-MetaData stay out.
        for (name in listOf("Range", "If-Range", "User-Agent", "Accept")) {
            petition.headers[name.lowercase()]?.let { r.header(name, it) }
        }
        // Otherwise OkHttp unpacks and Content-Length no longer matches.
        r.header("Accept-Encoding", "identity")

        val call: Call = session.newCall(r.build())
        synchronized(barrier) { if (one !in connections) return; one.call = call }
        val path = runCatching { URI(url).path }.getOrDefault("")
        endWithPlayer(one, call, input)
        val answer: Response = try { call.execute() } catch (_: IOException) {
            report("[Weiterleiter] ${petition.procedure} $path → keine Antwort vom Server")
            from.write(header(502, emptyMap(), 0)); return
        } finally { one.answered = true }
        answer.use { a ->
            val section = petition.headers["range"]?.let { " $it" } ?: ""
            report("[Weiterleiter] ${petition.procedure} $path$section → ${a.code}")
            val fields = LinkedHashMap<String, String>()
            for (name in listOf("Content-Type", "Content-Length", "Content-Range", "Accept-Ranges", "Last-Modified", "ETag")) {
                a.header(name)?.let { fields[name] = it }
            }
            if (a.header("Content-Encoding") != null) fields.remove("Content-Length")

            if (petition.procedure == "HEAD") { from.write(header(a.code, fields, null)); return }

            val type = (fields["Content-Type"] ?: "").lowercase()
            // Where the answer came from, after every redirect.
            val answered = a.request.url
            // The player knows a playlist by its beginning, so that counts here, too.
            val list = a.isSuccessful && (type.contains("mpegurl") || path.lowercase().endsWith(".m3u8") ||
                answered.encodedPath.lowercase().endsWith(".m3u8") ||
                typeIsOpen(type) && runCatching { startsList(a.peekBody(ListStart).bytes()) }.getOrDefault(false))
            if (list) {
                // Of a playlist only the whole can be rewritten.
                val raw = a.body?.takeUnless { a.code == 206 && isPart(fields["Content-Range"]) }
                    ?.let { everything(it.byteStream(), ListsLimit) } ?: run {
                    from.write(header(502, emptyMap(), 0)); return
                }
                val new = listWrite(String(raw, Charsets.UTF_8), mark, call.request().url, answered, a.ledElsewhere).toByteArray(Charsets.UTF_8)
                // Another length than the server's, and always the whole of it.
                for (name in listOf("Content-Length", "Content-Range", "Accept-Ranges", "ETag")) fields.remove(name)
                from.write(header(200, fields, new.size)); from.write(new); from.flush()
                return
            }

            try { from.write(header(a.code, fields, null)); from.flush() } catch (_: IOException) { call.cancel(); return }
            a.body?.let { passThrough(it.byteStream(), from, call, path) }
        }
    }

    /**
     * Ends [call] when the player closes its connection before the server has answered. Only until then: afterwards writing to the player
     * tells it, and a paused one, which reads nothing for hours, keeps its connection.
     */
    private fun endWithPlayer(one: Connection, call: Call, input: InputStream) {
        one.socket.soTimeout = 1_000
        Thread({
            while (!one.answered) {
                val gone = try { input.read() < 0 } catch (_: SocketTimeoutException) { false } catch (_: IOException) { true }
                if (gone) { if (!one.answered) call.cancel(); break }
            }
        }, "Stromweiterleiter.Warten").apply { isDaemon = true }.start()
    }

    /**
     * **Pass through blocking.** If VLC does not read, `write` blocks and nothing more is read from
     * the server: no buffer. If writing fails, VLC is gone: abort at once.
     */
    private fun passThrough(on: InputStream, from: OutputStream, call: Call, path: String) {
        val buffer = ByteArray(Piece)
        var sent = 0L
        while (true) {
            val n = try { on.read(buffer) } catch (_: IOException) { -1 }
            if (n < 0) break
            try {
                from.write(buffer, 0, n)
            } catch (_: IOException) {
                call.cancel()
                report("[Weiterleiter] $path abgebrochen nach $sent Bytes")
                return
            }
            sent += n
        }
        runCatching { from.flush() }
    }

    private fun everything(on: InputStream, limit: Int): ByteArray? {
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(Piece)
        while (true) {
            val n = try { on.read(buffer) } catch (_: IOException) { return null }
            if (n < 0) return out.toByteArray()
            out.write(buffer, 0, n)
            if (out.size() > limit) return null
        }
    }

    // MARK: Playlists

    /**
     * Point absolute addresses and root-relative paths in an HLS playlist at the relay. Relative ones
     * stay: VLC resolves them against the playlist's address, which already points here.
     *
     * [asked] was asked for the list, [from] answered, over another server when [elsewhere]. That one could name anything in it, so
     * nothing of such a list comes through here. Neither does an address outside the own server; over http that also is the own
     * name behind https.
     */
    internal fun listWrite(text: String, mark: String, asked: HttpUrl, from: HttpUrl, elsewhere: Boolean): String {
        val samePlace = asked.newBuilder().query(null).build() == from.newBuilder().query(null).build()
        fun bend(a: String): String {
            val whole = a.startsWith("http://", true) || a.startsWith("https://", true)
            if (!elsewhere && samePlace && !whole && !a.startsWith("//")) return if (a.startsWith("/")) "/$mark$a" else a
            // Not http (`data:`): as it is.
            val piece = from.resolve(a) ?: return a
            val written = if (whole) a else piece.toString()
            val own = !elsewhere && listOf(asked, from).any { RedirectWay.sameServer(it.toUrl(), piece.toUrl()) }
            if (!own) return SignIn.of(asked.toString(), headers(asked.toString()).toList()).leaveOut(written)
            return address(known(piece, asked, from) ?: written)
        }
        // A byte order mark would make the first row an address.
        return text.removePrefix("\uFEFF").split("\n").joinToString("\n") { raw ->
            var row = raw
            val cr = row.endsWith("\r")
            if (cr) row = row.dropLast(1)
            val trimmed = row.trim()
            if (trimmed.isEmpty()) {
                // stays
            } else if (trimmed.startsWith("#")) {
                // URI="..." in EXT-X-MAP, EXT-X-MEDIA, EXT-X-KEY ...
                val a = row.indexOf("URI=\"")
                if (a >= 0) {
                    val start = a + 5
                    val e = row.indexOf('"', start)
                    if (e >= 0) row = row.substring(0, start) + bend(row.substring(start, e)) + row.substring(e)
                }
            } else {
                row = bend(trimmed)
            }
            if (cr) "$row\r" else row
        }
    }

    /**
     * The own server went from http to https in between: what the list names there is asked for at the http address the headers belong
     * to. The server sends it on again, and there it is decided again whether they may go along.
     */
    private fun known(piece: HttpUrl, asked: HttpUrl, from: HttpUrl): String? {
        if (asked.isHttps || !from.isHttps || asked.host != from.host || piece.host != from.host || piece.port != from.port || !piece.isHttps) return null
        if (headers(piece.toString()).isNotEmpty()) return null
        return piece.newBuilder().scheme(asked.scheme).port(asked.port).build().toString().takeIf { headers(it).isNotEmpty() }
    }

    // MARK: Response head

    internal fun header(status: Int, fields: Map<String, String>, length: Int?): ByteArray {
        val reason = when (status) {
            200 -> "OK"; 206 -> "Partial Content"; 404 -> "Not Found"
            405 -> "Method Not Allowed"; 502 -> "Bad Gateway"; else -> "Status"
        }
        val s = StringBuilder("HTTP/1.1 $status $reason\r\n")
        for ((n, w) in fields.toSortedMap()) s.append("$n: $w\r\n")
        if (length != null) s.append("Content-Length: $length\r\n")
        s.append("Connection: close\r\n\r\n")
        return s.toString().toByteArray(Charsets.ISO_8859_1)
    }
}

/** VLC's request: method, target, headers with lower-case names. */
internal class RequestHeader(val procedure: String, val target: String, val headers: Map<String, String>) {
    companion object {
        /** Read up to the blank line. More than 64 KiB of head is not a VLC request. */
        fun read(on: InputStream): RequestHeader? {
            val buffer = java.io.ByteArrayOutputStream()
            var last = 0
            while (buffer.size() < 65536) {
                val b = try { on.read() } catch (_: IOException) { return null }
                if (b < 0) return null
                buffer.write(b)
                last = (last shl 8) or b
                if (last == 0x0d0a0d0a) return dismantle(buffer.toString("ISO-8859-1"))
            }
            return null
        }

        fun dismantle(text: String): RequestHeader? {
            val rows = text.split("\r\n")
            val first = rows.firstOrNull()?.split(" ")?.filter { it.isNotEmpty() } ?: return null
            if (first.size < 2) return null
            val headers = HashMap<String, String>()
            for (z in rows.drop(1)) {
                val d = z.indexOf(':')
                if (d < 0) continue
                headers[z.substring(0, d).trim().lowercase()] = z.substring(d + 1).trim()
            }
            return RequestHeader(first[0], first[1], headers)
        }
    }
}
