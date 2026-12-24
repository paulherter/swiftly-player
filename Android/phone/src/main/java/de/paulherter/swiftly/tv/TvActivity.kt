package de.paulherter.swiftly.tv

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.layer.drawLayer
import de.paulherter.swiftly.Phase
import de.paulherter.swiftly.ProfilePickerRule
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.entrySwitch
import de.paulherter.swiftly.shared.Theme

/**
 * Mirrors `Sources/tvOS/RootView.swift`: the same flow as on the phone, with a UI for three meters
 * of distance. Starts via `LEANBACK_LAUNCHER`; shares kernel, accounts, settings and player with
 * the phone version in the same app.
 *
 * **Second entry: a tap on a Watch Next entry** (`TvContinueWatchingShelf`) delivers the address
 * "swiftly://titel/<id>" via the intent, the same pattern as `onOpenURL` on tvOS
 * (`MainView.swift`). `singleTask` in the manifest sends such a tap into this already running
 * activity (`onNewIntent`) instead of opening a second one beside it.
 */
class TvActivity : ComponentActivity() {
    /** Back in front: ask the store again (a purchase may have finished elsewhere, or been refunded). */
    override fun onResume() {
        super.onResume()
        (application as SwiftlyApplication).support.channel.refresh()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Theme.tvMode = true
        // Reverse of `MainActivity`: a phone arriving here (e.g. via a swiftly:// link) gets the phone
        // version.
        if (!(application as SwiftlyApplication).isTv) { entrySwitch(de.paulherter.swiftly.MainActivity::class.java); return }
        // Measure mode of the tech shield as a start extra, like `-technikschildMessen YES` on Apple.
        if (intent?.hasExtra("technikschildMessen") == true)
            (application as SwiftlyApplication).settings.techBadgeMeasure = intent.getBooleanExtra("technikschildMessen", false)
        // Debug builds only: "skip intro and outro automatically" and "tech badge" as start extras, for runs without taps.
        if (de.paulherter.swiftly.BuildConfig.DEBUG && intent?.hasExtra("introOutroAutomatic") == true)
            (application as SwiftlyApplication).settings.introOutroAutomatic = intent.getBooleanExtra("introOutroAutomatic", false)
        if (de.paulherter.swiftly.BuildConfig.DEBUG && intent?.hasExtra("techBadge") == true)
            (application as SwiftlyApplication).settings.techBadge = intent.getBooleanExtra("techBadge", false)
        // Debug builds only (u7-9), like `MainActivity`: hosts the core treats as public although they are local
        // (`am start -n de.paulherter.swiftly/.tv.TvActivity --es testPublicHosts 10.0.2.2`). Only a `test-hooks` core honours it.
        // Debug only (a live-profile core reads it; a release core ignores the variable): plex.tv's hosts answered by the fixture at this address.
        if (de.paulherter.swiftly.BuildConfig.DEBUG) intent?.getStringExtra("testPlexFixture")?.let { runCatching { android.system.Os.setenv("SWIFTLY_PLEX_FIXTURE", it, true) } }
        if (de.paulherter.swiftly.BuildConfig.DEBUG) intent?.getStringExtra("testPublicHosts")?.let { runCatching { android.system.Os.setenv("SWIFTLY_TEST_PUBLIC_HOSTS", it, true) } }
        val app = application as SwiftlyApplication
        de.paulherter.swiftly.share.Share.launched(app, intent)
        app.deepLink.value = intent?.data
        setContent {
            var phase by remember { mutableStateOf<Phase>(when (app.startPhase()) { de.paulherter.swiftly.StartPhase.Main -> Phase.Start; de.paulherter.swiftly.StartPhase.SignInAgain -> Phase.SignInAgain; de.paulherter.swiftly.StartPhase.FirstRun -> Phase.Server }) }
            // Signed out: the core's start state decides, as on the phone (a refused sign-in leads to the sign-in-again page).
            LaunchedEffect(app.signedOut.intValue) {
                if (app.signedOut.intValue > 0) {
                    val again = runCatching { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { app.rk.startNeedsSignIn() } }.getOrDefault(false)
                    app.signedOutAgain(again)
                    phase = if (again) Phase.SignInAgain else Phase.Server
                }
            }
            // After "sign in again": the new account makes the app start.
            (phase as? Phase.SignInKind)?.let {
                LaunchedEffect(it) {
                    // The stored accounts of a refused sign-in may still name the old account: wait for the bundle to change (a new token), not just to be non-empty.
                    val before = app.store.accounts
                    while (app.accountId().isEmpty() || app.store.accounts == before) delay(500)
                    phase = Phase.Start
                }
            }
            // Debug builds only: sign in to a test Emby by launch extras (`testServer`, `testUser`, `testPassword`), as in `MainActivity`.
            LaunchedEffect(Unit) {
                val address = intent?.getStringExtra("testServer")
                if (!de.paulherter.swiftly.BuildConfig.DEBUG || address == null) return@LaunchedEffect
                // `testAddAccount`: sign in as one more profile even when accounts exist (picker with 2+ profiles).
                if (!intent.getBooleanExtra("testAddAccount", false) && app.sessionAgainFromSet()) return@LaunchedEffect
                runCatching {
                    kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                        val session = if (intent.getStringExtra("testSession") != null || intent.getStringExtra("testSessionB64") != null) {
                            // A finished session JSON (Jellyfin or Plex fixture), as in `MainActivity`.
                            de.paulherter.swiftly.DebugSessionExtra.read(intent.getStringExtra("testSession"), intent.getStringExtra("testSessionB64")).getOrThrow()
                        } else if (intent.getBooleanExtra("testJellyfin", false)) {
                            app.rk.onboardingConnect(address, "[]").await()
                            app.rk.onboardingSignIn(intent.getStringExtra("testUser").orEmpty(), intent.getStringExtra("testPassword").orEmpty()).await()
                        } else {
                            app.rk.embyCheck(address, "[]").await()
                            app.rk.embySignIn(intent.getStringExtra("testUser").orEmpty(), intent.getStringExtra("testPassword").orEmpty()).await()
                        }
                        app.rk.onboardingCancel()
                        check(app.sessionRecord(session)) { "not saved" }
                    }
                    phase = Phase.Start
                }.onFailure { android.util.Log.w("Swiftly", "testServer sign-in failed: $it") }
            }
            // Debug builds only: queue downloads by launch extra (`testDownload` = comma separated item ids), as in `MainActivity`
            // (a TV device always starts the TV activity, so the phone's extra never reaches the downloads).
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val ids = intent?.getStringExtra("testDownload")?.split(',')?.filter { it.isNotBlank() }
                if (!de.paulherter.swiftly.BuildConfig.DEBUG || ids.isNullOrEmpty()) return@LaunchedEffect
                while (app.accountId().isEmpty()) kotlinx.coroutines.delay(500)
                app.downloads.accountSet(app.accountId())
                runCatching {
                    val a = org.json.JSONArray(kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { app.rk.downloadItem(ids.toTypedArray()).await() })
                    val items = (0 until a.length()).map { de.paulherter.swiftly.DownloadItem.read(a.getJSONObject(it).getJSONObject("posten")) }
                    val images = mutableMapOf<String, String>()
                    for (i in 0 until a.length()) a.getJSONObject(i).optString("bild").takeIf { it.isNotEmpty() }?.let { images[items[i].id] = it }
                    app.downloads.insert(items, images)
                }.onFailure { android.util.Log.w("Swiftly", "testDownload failed: $it") }
            }
            // Debug builds only: connect Seerr to a fixture by launch extra (`testSeerr` = address), no sign-in screen.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val address = intent?.getStringExtra("testSeerr")
                if (!de.paulherter.swiftly.BuildConfig.DEBUG || address == null) return@LaunchedEffect
                // `testTmdb` = base such as http://10.0.2.2:PORT/t/p: the core then names the fixture's own pictures instead of TMDB's (`SWIFTLY_TMDB_IMAGES`).
                intent?.getStringExtra("testTmdb")?.let { android.system.Os.setenv("SWIFTLY_TMDB_IMAGES", it, true) }
                while (app.accountId().isEmpty()) kotlinx.coroutines.delay(500)
                app.seerrRemember(org.json.JSONObject().put("adresse", address).put("keks", "connect.sid=fixture").toString())
            }
            // Debug builds only: open one page cold by launch extra (`testOpen` = Type:id), `testSheet` opens its request sheet, as in `MainActivity`.
            LaunchedEffect(Unit) {
                val spec = intent?.getStringExtra("testOpen")
                if (!de.paulherter.swiftly.BuildConfig.DEBUG || spec.isNullOrEmpty()) return@LaunchedEffect
                app.debugSheet = intent?.getStringExtra("testSheet") == "1"
                while (app.accountId().isEmpty() || (spec.startsWith("Seerrtitel") && !app.seerrConnected.value)) delay(500)
                delay(4000)
                app.debugOpen.value = de.paulherter.swiftly.Destination(spec.substringAfter(':'), "", spec.substringBefore(':'))
            }
            // Debug builds only: start playback of one item by launch extra (`testPlay` = item id), no taps, as in `MainActivity`.
            LaunchedEffect(Unit) {
                val id = intent?.getStringExtra("testPlay")
                if (!de.paulherter.swiftly.BuildConfig.DEBUG || id.isNullOrEmpty()) return@LaunchedEffect
                while (app.accountId().isEmpty()) delay(500)
                delay(3000)
                de.paulherter.swiftly.DebugPlay.read(intent)
                app.play.value = de.paulherter.swiftly.PlayRequest(id, de.paulherter.swiftly.DebugPlay.since)
            }
            // The screen as a recorded layer, source of the still frame for the account switch (`AccountSwitchTransition`).
            // DEBUG render shoots (`page` extra, see `TvMain`) go straight to the page, without the picker.
            val shootPage = de.paulherter.swiftly.BuildConfig.DEBUG && intent?.hasExtra("page") == true
            var pickerOpen by remember { mutableStateOf(!shootPage && ProfilePickerRule.opensAtLaunch(app, phase == Phase.Start)) }
            var pickerNotice by remember { mutableStateOf<String?>(null) }
            LaunchedEffect(pickerNotice) { if (pickerNotice != null) { delay(4000); pickerNotice = null } }
            // Server names for the picker, kept per address (`Session` has none).
            LaunchedEffect(app.serverName.value) { ProfilePickerRule.remember(app, app.serverName.value) }
            val screen = androidx.compose.ui.graphics.rememberGraphicsLayer()
            SideEffect { de.paulherter.swiftly.AccountSwitchTransition.screen = screen }
            // The system's Reduce Motion reaches the design parts too (one provider, as on the phone).
            de.paulherter.swiftly.shared.ProvideSwiftlyDesignEnvironment {
            Box(Modifier.fillMaxSize().background(Theme.reason)) {
                Box(Modifier.fillMaxSize().drawWithContent {
                    screen.record { this@drawWithContent.drawContent() }
                    drawLayer(screen)
                }) {
                when (val p = phase) {
                    // The phone's revoked-start phases (`SignInAgainStart`): the same state, the same rows, the form with address and user name.
                    Phase.SignInAgain -> TvSignInAgainStart(app) { kind, address, user -> phase = Phase.SignInKind(kind, address, user) }
                    is Phase.SignInKind -> TvAddServerFlow(app, p.kind, p.address, { phase = Phase.SignInAgain }, presetUser = p.user, finished = {}) // success: the effect above starts the app
                    Phase.Server -> TvFirstStartFlow(app, finished = { phase = Phase.Start })
                    // Fresh after an account switch: the stacks belong to the previous account.
                    Phase.Start -> {
                        // **Decided once per process** (`ProfilePickerRule`): a return, a switch or a sign-in never opens it.
                        // The page below is out of reach of focus (`LocalFocusLocked`) and blurred from the first
                        // frame. Blur needs API 31 (`RenderEffect`); below that an opaque surface covers it, so the
                        // choice reads without the home page showing through.
                        val blurs = android.os.Build.VERSION.SDK_INT >= 31
                        Box(Modifier.fillMaxSize()
                                .then(if (pickerOpen && blurs) Modifier.blur(30.dp) else Modifier)) {
                            CompositionLocalProvider(LocalFocusLocked provides (pickerOpen || crashNoticeShown.value)) {
                                key(app.accountSwitch.intValue) { TvMain(app) }
                            }
                            if (pickerOpen) Box(Modifier.fillMaxSize().background(Theme.reason.copy(alpha = if (blurs) 0.6f else 1f)))
                        }
                        if (pickerOpen) TvProfilePicker(app, close = { pickerOpen = false; ProfilePickerRule.answered() }) { pickerNotice = it }
                    }
                }
                }
                pickerNotice?.let { text ->
                    Box(Modifier.fillMaxWidth().padding(top = 40.dp), contentAlignment = Alignment.TopCenter) {
                        Text(text, style = TvTheme.small, color = Theme.fontText,
                             modifier = Modifier.background(Theme.area, smoothRoundedShape(TvTheme.corner)).padding(horizontal = 14.dp, vertical = 8.dp))
                    }
                }
                // The account switch: still frame, flying profile image, ring, above everything.
                de.paulherter.swiftly.AccountSwitchLayer()
                // "Continue watching here": the card grows out of the badge (`Handoff.kt`).
                de.paulherter.swiftly.HandoffLayer(inPlayer = false)
                TvCrashNotice()
                // The one-time Discord notice, only once the player is closed, as in `RootView` on tvOS.
                var discordHint by remember { mutableStateOf(false) }
                LaunchedEffect(app.discordHintDue.value, app.play.value == null) {
                    if (!app.discordHintDue.value || app.play.value != null) return@LaunchedEffect
                    app.discordHintDue.value = false
                    kotlinx.coroutines.delay(1500)
                    if (app.play.value != null) { app.discordHintDue.value = true; return@LaunchedEffect }
                    discordHint = true
                }
                if (discordHint) TvDiscordHint(app.communityAddress("discordKurz")) { discordHint = false }
            }
            }
        }
    }

    // Back past Compose to the callback chain (`TvBack.kt`).
    override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean =
        KeysLock.check(event) || (backKey(event) ?: super.dispatchKeyEvent(event))

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        (application as SwiftlyApplication).deepLink.value = intent.data
    }
}
