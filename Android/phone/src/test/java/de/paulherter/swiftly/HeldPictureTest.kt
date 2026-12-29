package de.paulherter.swiftly

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import coil3.ImageLoader
import coil3.disk.DiskCache
import coil3.memory.MemoryCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.ImageResult
import coil3.request.SuccessResult
import java.io.File
import kotlinx.coroutines.runBlocking
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Path.Companion.toOkioPath
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * What is on the device shows without a request, also when the server is off; only a fetch waits for the real address.
 * Red: leave `add(PictureName)` out of [loader], or let [HeldPicture.name] return `address`.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = android.app.Application::class)
class HeldPictureTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context get() = ApplicationProvider.getApplicationContext()
    private val seen = mutableListOf<String>()
    private var real: String? = null

    private fun address(server: String, token: String) =
        "$server/photo/:/transcode?url=%2Flibrary%2Fmetadata%2F1%2Fthumb%2F1700000000&width=300&X-Plex-Token=$token"

    /** A 1 x 1 PNG for every address. */
    private val png = java.util.Base64.getDecoder().decode(
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")

    private fun loader(disk: File) = ImageLoader.Builder(context)
        .memoryCache { MemoryCache.Builder().maxSizeBytes(1_000_000).build() }
        .diskCache { DiskCache.Builder().directory(disk.toOkioPath()).maxSizeBytes(1_000_000).build() }
        .components {
            add(PictureName)
            add(OkHttpNetworkFetcherFactory(callFactory = {
                OkHttpClient.Builder().addInterceptor(PictureWithoutCookie).addInterceptor(HeldPictureCatch { real }).addInterceptor { chain ->
                    seen += chain.request().url.toString()
                    Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1).code(200).message("OK").header("Set-Cookie", "gate=made-up-session")
                        .body(png.toResponseBody("image/png".toMediaType())).build()
                }.build()
            }))
        }.build()

    private fun ImageLoader.load(address: String): ImageResult =
        runBlocking { execute(ImageRequest.Builder(context).data(address).build()) }

    @Test fun aPictureOnTheDeviceNeedsNoServer() {
        val disk = folder.newFolder()
        val first = loader(disk)
        val shown = first.load(address("http://192.168.1.5:32400", "REAL"))
        assertTrue("shown: ${(shown as? ErrorResult)?.throwable}", shown is SuccessResult)
        assertEquals(1, seen.size)
        // In memory, then on disk after a restart, there also from another address of the server.
        val held = address("http://192.168.1.5:32400", "held-3")
        assertTrue(first.load(held) is SuccessResult)
        assertTrue("a head finds its tile's picture", first.memoryCache?.get(MemoryCache.Key(HeldPicture.memoryName(held))) != null)
        first.shutdown()
        assertTrue(loader(disk).load(address("https://a.plex.direct:32400", "held-4")) is SuccessResult)
        assertEquals("nothing was asked", 1, seen.size)
    }

    @Test fun aFetchWaitsForTheRealAddress() {
        val loader = loader(folder.newFolder())
        assertTrue(loader.load(address("http://192.168.1.5:32400", "held-3")) is ErrorResult)
        assertTrue(seen.isEmpty())
        real = address("https://a.plex.direct:32400", "REAL")
        assertTrue(loader.load(address("http://192.168.1.5:32400", "held-3")) is SuccessResult)
        assertEquals(1, seen.size)
        assertTrue(seen[0].startsWith("https://a.plex.direct") && seen[0].endsWith("=REAL"))
    }

    @Test fun onlyADatedPictureLosesTheServerFromItsName() {
        val undated = "http://a.test/photo/:/transcode?url=%2Flibrary%2Fmetadata%2F1%2Fthumb&X-Plex-Token="
        assertEquals(HeldPicture.name(undated + "x"), HeldPicture.name(undated + "held-1"))
        assertTrue(HeldPicture.name(undated + "x")!!.startsWith("http://a.test/"))
        assertEquals(null, HeldPicture.name("http://a.test/Items/1/Images/Primary?tag=t"))
    }

    /** Jellyfin and Emby: one name for every token, none of it in the name, and no session of a service in front next to the picture. */
    @Test fun aPictureOfJellyfinIsKeptWithoutTheToken() {
        val disk = folder.newFolder()
        for (key in listOf("ApiKey", "api_key", "X-Emby-Token")) {
            val name = HeldPicture.name("http://a.test/Items/1/Images/Primary?tag=t&$key=made-up-token&maxHeight=480")
            assertEquals("http://a.test/Items/1/Images/Primary?tag=t&maxHeight=480", name)
        }
        val first = loader(disk)
        assertTrue(first.load("http://a.test/Items/1/Images/Primary?tag=t&ApiKey=made-up-token") is SuccessResult)
        assertTrue(first.memoryCache!!.keys.none { "made-up" in it.toString() })
        first.shutdown()
        assertTrue(loader(disk).load("http://a.test/Items/1/Images/Primary?tag=t&ApiKey=another-token") is SuccessResult)
        assertEquals("the second one came from the disk", 1, seen.size)
        val kept = disk.walk().filter { it.isFile }.joinToString { String(it.readBytes(), Charsets.ISO_8859_1) }
        assertTrue("something was kept", kept.isNotEmpty())
        assertTrue("made-up" !in kept)
    }

    @Test fun theStoredHomeRowsHoldNoToken() {
        val json = """{"poster":"http://a.test/Items/1/Images/Primary?tag=t&ApiKey=made-up-token","x":"held=held-3"}"""
        val kept = PreviewToken.out(json, "made-up-token")
        assertTrue("made-up" !in kept)
        assertEquals(json, PreviewToken.back(kept, "made-up-token"))
        assertEquals(json, PreviewToken.out(json, ""))
    }

    @Test fun aPictureWithoutAVersionIsFetchedAgainAfterTheNextSignIn() {
        fun name(token: String) = HeldPicture.name("http://a.test/Users/1/Images/Primary?quality=90&ApiKey=$token")!!
        assertEquals(name("made-up-token"), name("made-up-token"))
        assertTrue(name("made-up-token") != name("another-token"))
        assertTrue("made-up" !in name("made-up-token"))
    }
}
