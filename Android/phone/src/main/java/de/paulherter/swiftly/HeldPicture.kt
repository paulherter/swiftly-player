package de.paulherter.swiftly

import coil3.intercept.Interceptor
import coil3.request.ImageResult
import de.paulherter.swiftly.rustcore.settledPicture
import java.io.IOException
import kotlinx.coroutines.runBlocking

/**
 * **A picture address without the token.** Where a Plex server is asked over http, its picture addresses carry `held-<number>` in the
 * place of the token (`swiftly_images::held`). What is on the device shows as ever; only a fetch asks for the real address, at that
 * moment.
 */
internal object HeldPicture {
    fun isHeld(address: String): Boolean = "X-Plex-Token=held-" in address

    /** The address to fetch from. Throws when nobody proved to be the server: nothing may be asked then. */
    fun real(address: String, settle: suspend (String) -> String? = ::settledPicture): String {
        if (!isHeld(address)) return address
        return runBlocking { settle(address) }?.takeIf { !isHeld(it) } ?: throw IOException("the server did not prove itself")
    }

    private val token = Regex("(?<=[?&])(?:X-Plex-Token|X-Emby-Token|X-MediaBrowser-Token|api_?key)=[^&#]*&?", RegexOption.IGNORE_CASE)
    private val tagged = Regex("[?&]tag=[^&#]", RegexOption.IGNORE_CASE)
    private fun mark(address: String): String = java.security.MessageDigest.getInstance("SHA-256").digest(address.toByteArray())
        .take(8).joinToString("") { "%02x".format(it) }
    private val dated = Regex("[?&]url=[^&#]*(/|%2F)\\d{9,}(?=[&#]|$)", RegexOption.IGNORE_CASE)

    /**
     * The name in Coil's memory and on disk of a picture whose address carries a token, `null` for any other. Without the token; for Plex
     * also without the server's address when the path names the picture's date, so a picture is found at every address of the server and
     * a new one is noticed. Jellyfin and Emby name a picture's version in `tag`; one without it (a person's) keeps a mark that changes
     * with the sign-in, so an old picture does not stay for good.
     */
    fun name(address: String): String? {
        if (!token.containsMatchIn(address)) return null
        val bare = address.replace(token, "")
        if ("X-Plex-Token=" !in address && !tagged.containsMatchIn(address)) return bare + "#" + mark(address)
        return if ("X-Plex-Token=" in address && dated.containsMatchIn(bare)) "plex:/" + bare.substringAfter("://").substringAfter('/') else bare
    }

    /** Under which name the memory holds the picture of [address], for a stand-in: Coil looks that up before [PictureName] runs. */
    fun memoryName(address: String): String = name(address) ?: address
}

/** Names pictures by [HeldPicture.name]; Coil's own name is the whole address, with the token. */
internal object PictureName : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val request = chain.request
        val name = HeldPicture.name(request.data.toString()) ?: return chain.proceed()
        // A name a page gave itself is the address with a mark behind it (`TitleMark`, `ImageColor`).
        val own = request.memoryCacheKey?.let { HeldPicture.name(it) ?: it }
        return chain.withRequest(request.newBuilder().memoryCacheKey(own ?: name).diskCacheKey(name).build()).proceed()
    }
}

/** Coil keeps the headers of an answer next to its picture: a session a service in front of the server hands out is none of it. */
internal object PictureWithoutCookie : okhttp3.Interceptor {
    override fun intercept(chain: okhttp3.Interceptor.Chain): okhttp3.Response =
        chain.proceed(chain.request()).let { if (it.header("Set-Cookie") == null) it else it.newBuilder().removeHeader("Set-Cookie").build() }
}

/** Gives a fetch its real address. On OkHttp's own thread, so waiting holds up nothing on screen. */
internal class HeldPictureCatch(private val settle: suspend (String) -> String? = ::settledPicture) : okhttp3.Interceptor {
    override fun intercept(chain: okhttp3.Interceptor.Chain): okhttp3.Response {
        val address = chain.request().url.toString()
        val real = HeldPicture.real(address, settle)
        return chain.proceed(if (real == address) chain.request() else chain.request().newBuilder().url(real).build())
    }
}
