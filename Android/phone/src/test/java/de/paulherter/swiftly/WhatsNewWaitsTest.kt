package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.test.junit4.createComposeRule
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.support.Looks
import de.paulherter.swiftly.support.LooksWatcher
import de.paulherter.swiftly.support.Support
import de.paulherter.swiftly.tv.TvWhatsNewWatcher
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.spec.SecretKeySpec

/**
 * An update from 1.1.1 with two people signed in: "What's new" waits behind "Wer schaut?", on the phone and on the TV. While the
 * choice is open nothing comes and no version is noted, so an app closed there still has it at the next start.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class WhatsNewWaitsTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var app: SwiftlyApplication

    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    @Before fun updated() {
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
        app.put("support", Support(app))
        app.put("looks", Looks(app))
        store.remember(Looks.WHATS_NEW, "1.1.1")
    }

    private val seen get() = app.store.rememberValue(Looks.WHATS_NEW)

    private fun waits(watcher: @androidx.compose.runtime.Composable () -> Unit) {
        app.looks.pickerOpen.value = true
        rule.mainClock.autoAdvance = false
        rule.setContent { watcher() }
        rule.mainClock.advanceTimeBy(10_000)
        assertEquals("seen without being shown", "1.1.1", seen)
        assertEquals(null, app.sheet.value)
        assertEquals(null, app.looks.tvWhatsNew.value)
        app.looks.pickerOpen.value = false
        // The stopped test clock does not pass the change on by itself.
        Snapshot.sendApplyNotifications()
        rule.mainClock.advanceTimeBy(2_000)
        assertEquals("at once instead of a moment after the choice", "1.1.1", seen)
        rule.mainClock.advanceTimeBy(2_000)
        assertEquals("not after the choice", BuildConfig.VERSION_NAME, seen)
    }

    @Test fun onThePhone() = waits { LooksWatcher(app, startBare = true) }
    @Test fun onTheTelevision() = waits { TvWhatsNewWatcher(app, startBare = true) }
}
