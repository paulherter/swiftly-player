package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.support.Looks
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.util.Calendar
import javax.crypto.spec.SecretKeySpec

/**
 * "Winter jetzt" is a row for our own test builds. The package from GitHub showed it too, since it does not come from the store. A public build
 * has neither the row nor the test day, also when an older version kept it switched on.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class WinterNowTest {
    private lateinit var app: SwiftlyApplication

    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    @Before fun switchedOnBefore() {
        val context = RuntimeEnvironment.getApplication()
        context.getSharedPreferences("swiftly", Context.MODE_PRIVATE).edit().clear().commit()
        app = SwiftlyApplication()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", Context::class.java)
            .apply { isAccessible = true }.invoke(app, context)
        val store = Store(context)
        val secrets = AndroidSecretStore(SharedStringPrefs(context.getSharedPreferences("swiftly", Context.MODE_PRIVATE)),
                                         GcmSealer { SecretKeySpec(ByteArray(32), "AES") })
        store.put("secrets", secrets); store.put("stored", StoredAccounts(secrets) { true })
        app.put("store", store)
        app.store.remember(Looks.WINTER_NOW, "1")
    }

    private fun Looks.day() = Calendar.getInstance().apply { timeInMillis = now() }.let { it.get(Calendar.MONTH) to it.get(Calendar.DAY_OF_MONTH) }

    @Test fun aPublicBuildHasNoTestRowAndKeepsNoTestDay() {
        val looks = Looks(app, debug = false)
        assertFalse(looks.testBuild)
        assertFalse(looks.winterNow.value)
        assertEquals("the real clock", System.currentTimeMillis().toDouble(), looks.now().toDouble(), 60_000.0)
    }

    @Test fun ourTestBuildKeepsBoth() {
        val looks = Looks(app, debug = true)
        assertTrue(looks.testBuild)
        assertEquals(Calendar.DECEMBER to 24, looks.day())
    }

    @Test fun thePackageDecidesByItsOwnKind() = assertEquals(BuildConfig.DEBUG, Looks(app).testBuild)
}
