package de.paulherter.swiftly

import coil3.intercept.Interceptor
import coil3.network.HttpException
import coil3.request.ErrorResult
import coil3.request.ImageResult
import java.io.IOException
import kotlinx.coroutines.delay

/**
 * **A picture that did not come is asked for again**, for every page of the phone and the TV. One lost answer used to leave the place empty
 * for as long as the page stood open (22.12.: the film page twice without its head picture, there at the third opening).
 *
 * Only what can pass by itself is asked again: a broken or slow connection and a server that is busy. A picture the server does not
 * have (404) is not. A tile that leaves the screen cancels its request and the waiting with it.
 */
internal object PictureRetry : Interceptor {
    private val waitsMs = listOf(1_000L, 3_000L)

    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        for (wait in waitsMs) {
            val result = chain.proceed()
            if (result !is ErrorResult || !mayPass(result.throwable)) return result
            // Without the address: it carries the token.
            AppLog.writeOut("[Bild] kam nicht (${reason(result.throwable)}), neuer Versuch in ${wait / 1000} s")
            delay(wait)
        }
        return chain.proceed()
    }

    fun mayPass(error: Throwable): Boolean = when (error) {
        is HttpException -> passingCode(error.response.code)
        else -> error is IOException
    }

    fun passingCode(code: Int): Boolean = code >= 500 || code == 408 || code == 429

    private fun reason(error: Throwable) = if (error is HttpException) "HTTP ${error.response.code}" else error.javaClass.simpleName
}
