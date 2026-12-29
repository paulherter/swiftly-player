package de.paulherter.swiftly

import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import de.paulherter.swiftly.rustcore.host.RedirectWay
import de.paulherter.swiftly.rustcore.host.withOwnHeaders
import de.paulherter.swiftly.rustcore.host.withOwnRedirects
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import java.net.URL
import java.util.concurrent.TimeUnit

/**
 * **What the player fetches itself**: films, converted streams, subtitles, channels. Media3's own source follows a redirect of the server
 * with everything it was asked with, the sign-in in the address included; here the rule of every other request holds ([RedirectWay]):
 * another server gets the request without it.
 */
@OptIn(UnstableApi::class)
internal object PlayerSources {
    /** Eight seconds each, as Media3's own source. */
    private const val WAIT = 8L

    private val plain: OkHttpClient by lazy {
        OkHttpClient.Builder().connectTimeout(WAIT, TimeUnit.SECONDS).readTimeout(WAIT, TimeUnit.SECONDS)
            // HTTP/1.1 as in Media3's own source: every stream has its connection.
            .protocols(listOf(Protocol.HTTP_1_1)).build()
    }
    private val bare: OkHttpClient by lazy { plain.newBuilder().withOwnRedirects().build() }

    /**
     * The sources of a player. [headers] go only to the server of [address]: a playlist that came from another one names its pieces
     * there, and those are asked for without a redirect. Without headers the address says nothing.
     */
    fun of(address: String = "", headers: Map<String, String> = emptyMap()): DataSource.Factory {
        val client = if (headers.isEmpty()) bare else plain.newBuilder().addInterceptor(OnlyAt(URL(address), headers)).withOwnRedirects().build()
        return OkHttpDataSource.Factory(client).setUserAgent("Swiftly")
    }

    private class OnlyAt(private val own: URL, private val headers: Map<String, String>) : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response {
            val request = chain.request()
            if (!RedirectWay.sameServer(own, request.url.toUrl())) return chain.proceed(request)
            return chain.proceed(request.withOwnHeaders(headers))
        }
    }
}
