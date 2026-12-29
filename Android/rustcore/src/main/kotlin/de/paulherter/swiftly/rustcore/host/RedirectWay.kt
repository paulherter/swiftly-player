package de.paulherter.swiftly.rustcore.host

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLDecoder
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.internal.connection.RealCall

/**
 * The values one request signed in with, from its address and its headers, and another server's address without them. Never
 * printed. The same rule as `sign_in.rs` (Windows, Linux) and `AddressAccess.swift` (Apple).
 */
class SignIn private constructor(private val values: List<String>) {

    /** [address] without the parameters that carry one of the values. All others stay as they are: a signed address is only valid so. */
    fun leaveOut(address: String): String {
        val start = address.indexOf('?')
        if (start < 0) return address
        val end = address.indexOf('#', start).let { if (it < 0) address.length else it }
        val all = address.substring(start + 1, end).split('&')
        val kept = all.filterNot(::holds)
        if (kept.size == all.size) return address
        return address.substring(0, start) + (if (kept.isEmpty()) "" else "?" + kept.joinToString("&")) + address.substring(end)
    }

    /** The value is one of ours, or holds one (an address to come back to, encoded once or twice). */
    private fun holds(parameter: String): Boolean {
        val value = parameter.substringAfter('=', "")
        if (value.isEmpty()) return false
        val once = decoded(value)
        val twice = decoded(once)
        return values.any { it == once || (it.length >= SHORTEST && (it in once || it in twice)) }
    }

    companion object {
        /** The names under which Jellyfin, Emby and Plex take a sign-in in an address (any case); the last two: Quick Connect, plex.tv. */
        private val NAMES = setOf("api_key", "apikey", "x-plex-token", "x-emby-token", "x-mediabrowser-token", "token", "access_token", "secret", "pin")

        /** Headers that say something about the request or the device. Every other one is access, also a name the user chose. */
        private val DESCRIBING = setOf("accept", "accept-encoding", "accept-language", "cache-control", "connection", "content-length",
            "content-type", "host", "if-match", "if-modified-since", "if-none-match", "if-range", "origin", "pragma", "range", "referer",
            "upgrade", "user-agent")

        /** A shorter value of a cookie or an own header (`1`, `true`) is no secret; none is looked for inside other values. */
        private const val SHORTEST = 8

        fun of(address: String, headers: List<Pair<String, String>>): SignIn {
            val found = mutableListOf<String>()
            for (p in address.substringBefore('#').substringAfter('?', "").split('&')) {
                if (decoded(p.substringBefore('=')).lowercase() in NAMES) found += decoded(p.substringAfter('=', ""))
            }
            for ((written, value) in headers) {
                val name = written.lowercase()
                when {
                    name in NAMES -> found += plain(value)
                    name.endsWith("authorization") -> found += plain(credentials(value))
                    name == "cookie" -> value.split(';').filter { '=' in it }.map { decoded(it.substringAfter('=').trim()) }
                        .filterTo(found) { it.length >= SHORTEST }
                    name !in DESCRIBING && !name.startsWith("x-plex-") && !name.startsWith("sec-") && value.length >= SHORTEST -> found += plain(value)
                }
            }
            return SignIn(found.filter { it.isNotEmpty() })
        }

        /** `MediaBrowser Client="…", Token="…"` holds it by name, every other scheme (`Bearer …`) right after its own. */
        private fun credentials(value: String): String {
            val at = value.indexOf("token=\"", ignoreCase = true)
            return if (at >= 0) value.substring(at + 7).substringBefore('"') else value.substringAfter(' ')
        }

        /** `+` and a space are the same in a query; the values are compared with one of them. */
        private fun plain(value: String) = value.replace(' ', '+')

        private fun decoded(text: String) = plain(runCatching { URLDecoder.decode(text, "UTF-8") }.getOrDefault(text))
    }
}

/**
 * Where a request may go when its server sends it on, for every request of the app. The own server is the same name and port, or the
 * same name moving from http to https on any port (the certificate is checked before anything is sent). Any other server gets neither
 * the headers nor the sign-in in the address, and after one step over another server neither does the own one.
 */
class RedirectWay(address: String, headers: List<Pair<String, String>>) {
    private val signIn = SignIn.of(address, headers)
    private var at = URL(address)

    /** The way led to another server. */
    var elsewhere = false
        private set

    /** The address to ask next, or `null` when the redirect itself is the answer (no http address). */
    fun next(location: String): String? {
        val to = try { URL(at, location) } catch (_: IOException) { return null }
        if (!to.protocol.equals("http", true) && !to.protocol.equals("https", true)) return null
        if (!sameServer(at, to)) elsewhere = true
        at = to
        return to.toString().let { if (elsewhere) signIn.leaveOut(it) else it }
    }

    /** Whether this header may go along. */
    fun keeps(header: String): Boolean = !elsewhere || header.lowercase().let { it in KEPT || it in SOCKET || it.startsWith("sec-websocket-") }

    companion object {
        const val MOST = 10
        val CODES = setOf(301, 302, 303, 307, 308)
        private val KEPT = setOf("accept", "accept-encoding", "content-type", "if-range", "range", "user-agent")
        private val SOCKET = setOf("connection", "upgrade")

        fun sameServer(from: URL, to: URL): Boolean {
            fun port(u: URL) = if (u.port != -1) u.port else u.defaultPort
            if (!from.host.equals(to.host, true)) return false
            return if (from.protocol.equals(to.protocol, true)) port(from) == port(to)
            else from.protocol.equals("http", true) && to.protocol.equals("https", true)
        }

        /** An address for the log: without what may hold a sign-in. */
        fun shown(address: String): String = address.substringBefore('?')

        /**
         * One request without content, over the redirects of its server. The answer is not read yet; the caller disconnects it.
         * [own] are the headers the user set for this server: no other one gets them, also not under a name the app or the system uses
         * (`User-Agent`). [headers] come after them. [change] sets what is no header (the time limits).
         */
        fun open(
            address: String, headers: Map<String, String>, method: String = "GET", own: Map<String, String> = emptyMap(),
            connect: (URL) -> HttpURLConnection = { it.openConnection() as HttpURLConnection },
            change: (HttpURLConnection) -> Unit = {},
        ): HttpURLConnection {
            val way = RedirectWay(address, own.toList() + headers.toList())
            var target = address
            var verb = method
            var hops = 0
            while (true) {
                val c = connect(URL(target))
                try {
                    change(c)
                    c.requestMethod = verb
                    c.instanceFollowRedirects = false
                    if (!way.elsewhere) for ((name, value) in own) c.setRequestProperty(name, value)
                    for ((name, value) in headers) if (way.keeps(name)) c.setRequestProperty(name, value)
                    val code = c.responseCode
                    val location = if (code in CODES && hops++ < MOST) c.getHeaderField("Location") else null
                    val next = location?.let(way::next) ?: return c
                    // 301 and 302 make a GET of a POST, as everywhere; not when the own server only leads from http to https: there it
                    // would be lost, on every request of a server that moved.
                    val moved = !way.elsewhere && target.startsWith("http:", true) && next.startsWith("https:", true)
                    if (code == 303 || ((code == 301 || code == 302) && verb == "POST" && !moved)) verb = "GET"
                    target = next
                } catch (e: Throwable) {
                    c.disconnect()
                    throw e
                }
                c.disconnect()
            }
        }
    }
}

/** The names of the user's own headers in a request, and what the app itself says under each. */
private class OwnNames(val usual: Map<String, String?>)

/**
 * The request with the headers the user set for its server. No other server gets them after a redirect ([withOwnRedirects]): there the
 * app's own value stands again, or none.
 */
fun Request.withOwnHeaders(own: Map<String, String>): Request {
    if (own.isEmpty()) return this
    val before = tag(OwnNames::class.java)?.usual.orEmpty()
    val usual = before + own.keys.map { it.lowercase() }.filter { it !in before }.associateWith { header(it) }
    return newBuilder().tag(OwnNames::class.java, OwnNames(usual)).apply { for ((name, value) in own) header(name, value) }.build()
}

/** [RedirectWay] for OkHttp, which itself takes only `Authorization` off on the way to another host. After every interceptor that adds headers. */
fun OkHttpClient.Builder.withOwnRedirects(toOthers: Boolean = true): OkHttpClient.Builder =
    followRedirects(false).followSslRedirects(false).addInterceptor(OwnRedirects(toOthers))

/** Marks the request of an answer that came over another server. */
private object LedElsewhere

/** The way to this answer led over another server, also when it ended at the own one ([withOwnRedirects]). */
val Response.ledElsewhere: Boolean get() = request.tag(LedElsewhere::class.java) != null

private class OwnRedirects(private val toOthers: Boolean) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        var request = chain.request()
        val way = RedirectWay(request.url.toString(), request.headers.toList())
        var hops = 0
        while (true) {
            val answer = chain.proceed(request)
            if (answer.code !in RedirectWay.CODES || request.body != null || hops++ >= RedirectWay.MOST) return answer
            val next = answer.header("Location")?.let(way::next)?.toHttpUrlOrNull() ?: return answer
            if (way.elsewhere && !toOthers) return answer
            val otherScheme = next.isHttps != request.url.isHttps
            val call = chain.call() as? RealCall
            if (otherScheme && call == null) return answer
            answer.close()
            // A call keeps its open connection for the next step and compares only name and port: from http to https on ONE port the
            // request would go out unencrypted again, and again until the last step. Without this connection it opens a new one.
            if (otherScheme) call?.connection?.let { synchronized(it) { it.noNewExchanges = true } }
            request = request.newBuilder().url(next).apply {
                for (name in request.headers.names()) if (!way.keeps(name)) removeHeader(name)
                if (way.elsewhere) tag(LedElsewhere::class.java, LedElsewhere)
                if (way.elsewhere) for ((name, usual) in request.tag(OwnNames::class.java)?.usual.orEmpty()) {
                    if (usual != null && way.keeps(name)) header(name, usual) else removeHeader(name)
                }
            }.build()
        }
    }
}
