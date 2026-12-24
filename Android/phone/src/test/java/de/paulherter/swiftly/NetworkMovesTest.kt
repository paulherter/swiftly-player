package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowNetwork

/**
 * What counts as a change of network ([NetworkMoves]); that the core then asks a Plex server at home anew is tested there.
 *
 * Green, in `Android/`: `./gradlew :phone:testDirectDebugUnitTest --tests '*NetworkMovesTest*'`
 * Red: `perl -pi -e 's/if \(!first\) moved\(\)//' phone/src/main/java/de/paulherter/swiftly/NetworkMoves.kt`
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class NetworkMovesTest {
    @Test fun everyNetworkAfterTheFirstAndTheLossOfOneCount() {
        var moves = 0
        val callback = NetworkMoves.Callback { moves++ }
        callback.onAvailable(ShadowNetwork.newInstance(1))
        assertEquals("the network the app started in", 0, moves)
        callback.onAvailable(ShadowNetwork.newInstance(2))
        assertEquals("straight from one to the next", 1, moves)
        callback.onLost(ShadowNetwork.newInstance(2))
        callback.onAvailable(ShadowNetwork.newInstance(3))
        assertEquals(3, moves)
    }

    @Test fun aStartWithoutANetworkHearsOfTheFirstOneAsWell() {
        var moves = 0
        val callback = NetworkMoves.Callback { moves++ }
        callback.onLost(ShadowNetwork.newInstance(1))
        callback.onAvailable(ShadowNetwork.newInstance(2))
        assertEquals(2, moves)
    }
}
