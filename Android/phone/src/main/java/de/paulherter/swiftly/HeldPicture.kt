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

    private val token = Regex("(?<=[?&])X-Plex-Token=[^&#]*&?")
    private val dated = Regex("[?&]url=[^&#]*(/|%2F)\\d{9,}(?=[&#]|$)", RegexOption.IGNORE_CASE)

    /**
     * The name of a Plex picture in Coil's memory and on disk, `null` for any other. Without the token; and without the server's address
     * when the path names the picture's date, so a picture is found at every address of the server and a new one is noticed.
     */
    fun name(address: String): String? {
        if ("X-Plex-Token=" !in address) return null
        val bare = address.replace(token, "")
        return if (dated.containsMatchIn(bare)) "plex:/" + bare.substringAfter("://").substringAfter('/') else bare
    }

    /** Under which name the memory holds the picture of [address], for a stand-in: Coil looks that up before [PictureName] runs. */
    fun memoryName(address: String): String = name(address) ?: address
}

/** Names Plex pictures by [HeldPicture.name]; Coil's own name is the whole address, with the token. */
internal object PictureName : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val request = chain.request
        val name = HeldPicture.name(request.data.toString()) ?: return chain.proceed()
        // A name a page gave itself is the address with a mark behind it (`TitleMark`, `ImageColor`).
        val own = request.memoryCacheKey?.let { HeldPicture.name(it) ?: it }
        return chain.withRequest(request.newBuilder().memoryCacheKey(own ?: name).diskCacheKey(name).build()).proceed()
    }
}

/** Gives a fetch its real address. On OkHttp's own thread, so waiting holds up nothing on screen. */
internal class HeldPictureCatch(private val settle: suspend (String) -> String? = ::settledPicture) : okhttp3.Interceptor {
    override fun intercept(chain: okhttp3.Interceptor.Chain): okhttp3.Response {
        val address = chain.request().url.toString()
        val real = HeldPicture.real(address, settle)
        return chain.proceed(if (real == address) chain.request() else chain.request().newBuilder().url(real).build())
    }
}
