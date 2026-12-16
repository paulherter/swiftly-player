package de.paulherter.swiftly

import android.os.Bundle
import com.google.android.play.core.ktx.launchReview
import com.google.android.play.core.ktx.requestReview
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.graphicsLayer
import kotlinx.coroutines.launch
import de.paulherter.swiftly.shared.Theme
import kotlinx.coroutines.future.await

/** Mirrors `RootView` in Shared: server, sign-in, then the app. */
sealed interface Phase {
    data object Server : Phase
    data class Login(val serverName: String, val version: String) : Phase
    data object Start : Phase
    /** The core's start state "an account needs sign-in": the accounts page with the notice and the rows (u7-5). */
    data object SignInAgain : Phase
    /** The row of `kind` was tapped: that server's sign-in. */
    data class SignInKind(val kind: ServerKind, val address: String? = null, val user: String? = null) : Phase
}

/**
 * Forwards the launch to the right entry activity (phone or TV) and finishes the current one
 * before it draws anything. Action, categories, URI and extras travel along.
 */
internal fun ComponentActivity.entrySwitch(target: Class<*>) {
    android.util.Log.i("Swiftly", "Einstieg: ${javaClass.simpleName} -> ${target.simpleName}")
    startActivity(android.content.Intent(intent).setClass(this, target)
        .addFlags(android.content.Intent.FLAG_ACTIVITY_NO_ANIMATION))
    finish()
    @Suppress("DEPRECATION") overridePendingTransition(0, 0)
}

class MainActivity : ComponentActivity() {
    /** Back in front: ask the store again (a purchase may have finished elsewhere, or been refunded). */
    override fun onResume() {
        super.onResume()
        if (BuildConfig.BETA_REDIRECT) return
        (application as SwiftlyApplication).support.channel.refresh()
    }

    /** The own call for the notification prompt; on teardown remove it only if it is still the current one. */
    private var messageRightCall: (() -> Unit)? = null

    override fun onDestroy() {
        if (BuildConfig.BETA_REDIRECT) { super.onDestroy(); return }
        val app = application as SwiftlyApplication
        if (app.messageRightAsk === messageRightCall) app.messageRightAsk = null
        super.onDestroy()
    }

    private fun openGooglePlay() {
        val id = packageName
        try { startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse("market://details?id=$id"))) }
        catch (e: android.content.ActivityNotFoundException) {
            runCatching { startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW,
                android.net.Uri.parse("https://play.google.com/store/apps/details?id=$id"))) }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Debug builds only (u7-9): hosts the core treats as public although they are local, e.g. the fixture as `10.0.2.2`
        // (`am start -n de.paulherter.swiftly/.MainActivity --es testPublicHosts 10.0.2.2`, component as in AndroidManifest.xml). The core honours it only when built with `test-hooks`; a release build ignores it.
        // Debug only (a live-profile core reads it; a release core ignores the variable): plex.tv's hosts answered by the fixture at this address.
        if (BuildConfig.DEBUG) intent?.getStringExtra("testPlexFixture")?.let { runCatching { android.system.Os.setenv("SWIFTLY_PLEX_FIXTURE", it, true) } }
        if (BuildConfig.DEBUG) intent?.getStringExtra("testPublicHosts")?.let { runCatching { android.system.Os.setenv("SWIFTLY_TEST_PUBLIC_HOSTS", it, true) } }
        // Beta redirect build: only the notice, before anything else (back closes the app).
        if (BuildConfig.BETA_REDIRECT) {
            enableEdgeToEdge(
                statusBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
                navigationBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
            )
            setInterContent { BetaRedirectPage { openGooglePlay() } }
            return
        }
        // On TV continue straight into the TV UI. The normal launcher entry (e.g. "Open" after installing
        // from the store) otherwise lands here, in the phone version; only the Leanback launcher opened
        // `TvActivity`. Before the first frame, without a transition.
        if ((application as SwiftlyApplication).isTv) { entrySwitch(de.paulherter.swiftly.tv.TvActivity::class.java); return }
        // Measurement mode as a launch extra, like the launch argument on Apple.
        if (intent?.hasExtra("technikschildMessen") == true)
            (application as SwiftlyApplication).settings.techBadgeMeasure = intent.getBooleanExtra("technikschildMessen", false)
        // Debug builds only: "skip intro and outro automatically" and "tech badge" as start extras, for runs without taps.
        if (BuildConfig.DEBUG && intent?.hasExtra("introOutroAutomatic") == true)
            (application as SwiftlyApplication).settings.introOutroAutomatic = intent.getBooleanExtra("introOutroAutomatic", false)
        if (BuildConfig.DEBUG && intent?.hasExtra("techBadge") == true)
            (application as SwiftlyApplication).settings.techBadge = intent.getBooleanExtra("techBadge", false)
        // Always light status bar icons: the app is dark whatever the system setting is. Without a
        // default, `enableEdgeToEdge` follows the system theme, and on a light theme clock and
        // battery were black on black.
        enableEdgeToEdge(
            statusBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        )
        // The app is dark everywhere: the gesture line stays light, and the system draws no scrim behind it.
        if (android.os.Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        androidx.core.view.WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightNavigationBars = false
        val app = application as SwiftlyApplication
        DebugOpen.read(intent)
        // The first download asks for the notification permission (`SwiftlyApplication.messageRightAsk`);
        // nobody needs the answer: if denied, downloads just run without a notification.
        val messageRight = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) {}
        val ask = { if (android.os.Build.VERSION.SDK_INT >= 33) messageRight.launch(android.Manifest.permission.POST_NOTIFICATIONS) }
        app.messageRightAsk = ask
        messageRightCall = ask
        // On the phone the app stays portrait, only the player is landscape (mirrors iPhone `Orientierung`:
        // `.portrait`, the player allows landscape itself). Otherwise the app stayed landscape after
        // closing when the phone was held that way. Tablets rotate freely, like the iPad.
        if (resources.configuration.smallestScreenWidthDp < 600 && !app.isTv) {
            requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            // Proof hook (debug builds): `--ez liveLandscape true` turns the phone to landscape so the guide grid can be shown (iPhone: -SwiftlyLiveLandscape).
            if (BuildConfig.DEBUG && intent?.getBooleanExtra("liveLandscape", false) == true) requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        }
        setInterContent {
            var phase by remember { mutableStateOf<Phase>(when (app.startPhase()) { StartPhase.Main -> Phase.Start; StartPhase.SignInAgain -> Phase.SignInAgain; StartPhase.FirstRun -> Phase.Server }) }
            // The first sign-in's hand-over: the flow stays drawn over Start while Start builds (see below).
            var handOverHold by remember { mutableStateOf(false) }
            var firstStartAlive by remember { mutableStateOf(false) }
            val handOverScope = androidx.compose.runtime.rememberCoroutineScope()
            // Only after the player, with a short delay, as in `RootView`: the prompt comes when someone
            // has just finished watching, not in the middle of playback.
            androidx.compose.runtime.LaunchedEffect(app.ratingDue.value, app.play.value == null) {
                if (!app.ratingDue.value || app.play.value != null) return@LaunchedEffect
                app.ratingDue.value = false
                kotlinx.coroutines.delay(1500)
                runCatching {
                    val handler = com.google.android.play.core.review.ReviewManagerFactory.create(this@MainActivity)
                    val job = handler.requestReview()
                    handler.launchReview(this@MainActivity, job)
                }
            }
            // The one-time hint, same delay, same "only after the player".
            androidx.compose.runtime.LaunchedEffect(app.discordHintDue.value, app.play.value == null) {
                if (!app.discordHintDue.value || app.play.value != null) return@LaunchedEffect
                app.discordHintDue.value = false
                kotlinx.coroutines.delay(1500)
                if (app.play.value != null) { app.discordHintDue.value = true; return@LaunchedEffect }
                discordHintShow(app, this@MainActivity)
            }
            // Debug builds only: sign in to a test Emby by launch extras (`testServer`, `testUser`, `testPassword`).
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val address = intent?.getStringExtra("testServer")
                // The benchmark build (frame measurements, never uploaded) signs in by the same extras: an install over a debug build loses the sealed account.
                if (!(BuildConfig.DEBUG || BuildConfig.BUILD_TYPE == "benchmark") || address == null || app.sessionAgainFromSet()) return@LaunchedEffect
                runCatching {
                    kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                        val session = if (intent.getStringExtra("testSession") != null || intent.getStringExtra("testSessionB64") != null) {
                            // A finished session JSON (a Plex fixture account has no sign-in call to make); `testSessionB64` survives the adb shell.
                            DebugSessionExtra.read(intent.getStringExtra("testSession"), intent.getStringExtra("testSessionB64")).getOrThrow()
                        } else if (intent.getBooleanExtra("testJellyfin", false)) {
                            app.rk.onboardingConnect(address, "[]").await()
                            app.rk.onboardingSignIn(intent.getStringExtra("testUser").orEmpty(), intent.getStringExtra("testPassword").orEmpty()).await()
                        } else {
                            app.rk.embyCheck(address, "[]").await()
                            app.rk.embySignIn(intent.getStringExtra("testUser").orEmpty(), intent.getStringExtra("testPassword").orEmpty()).await()
                        }
                        app.rk.onboardingCancel()
                        app.sessionRecord(session)
                    }
                    phase = Phase.Start
                }.onFailure { android.util.Log.w("Swiftly", "testServer sign-in failed: $it") }
            }
            // Debug builds only: queue downloads by launch extra (`testDownload` = comma separated item ids), no sheet, no taps.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val ids = intent?.getStringExtra("testDownload")?.split(',')?.filter { it.isNotBlank() }
                if (!BuildConfig.DEBUG || ids.isNullOrEmpty()) return@LaunchedEffect
                while (app.accountId().isEmpty()) kotlinx.coroutines.delay(500)
                app.downloads.accountSet(app.accountId())
                runCatching {
                    val a = org.json.JSONArray(kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { app.rk.downloadItem(ids.toTypedArray()).await() })
                    val items = (0 until a.length()).map { DownloadItem.read(a.getJSONObject(it).getJSONObject("posten")) }
                    val images = mutableMapOf<String, String>()
                    for (i in 0 until a.length()) a.getJSONObject(i).fieldText("bild")?.let { images[items[i].id] = it }
                    app.downloads.insert(items, images)
                }.onFailure { android.util.Log.w("Swiftly", "testDownload failed: $it") }
            }
            // Debug builds only: connect Seerr to a fixture by launch extra (`testSeerr` = address), no sign-in screen.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val address = intent?.getStringExtra("testSeerr")
                if (!BuildConfig.DEBUG || address == null) return@LaunchedEffect
                while (app.accountId().isEmpty()) kotlinx.coroutines.delay(500)
                app.seerrRemember(org.json.JSONObject().put("adresse", address).put("keks", "connect.sid=fixture").toString())
            }
            // Debug builds only: open one page cold by launch extra (`testOpen` = Type:id, e.g. `Series:s1` or `Seerrtitel:tv:3001`), `testSheet` opens its request sheet.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val spec = intent?.getStringExtra("testOpen")
                if (!BuildConfig.DEBUG || spec.isNullOrEmpty()) return@LaunchedEffect
                app.debugSheet = intent?.getStringExtra("testSheet") == "1"
                while (app.accountId().isEmpty() || (spec.startsWith("Seerrtitel") && !app.seerrConnected.value)) kotlinx.coroutines.delay(500)
                kotlinx.coroutines.delay(4000)
                app.debugOpen.value = Destination(spec.substringAfter(':'), "", spec.substringBefore(':'))
            }
            // Debug builds only: start playback of one item by launch extra (`testPlay` = item id), no taps.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val id = intent?.getStringExtra("testPlay")
                if (!BuildConfig.DEBUG || id.isNullOrEmpty()) return@LaunchedEffect
                while (app.accountId().isEmpty()) kotlinx.coroutines.delay(500)
                kotlinx.coroutines.delay(3000)
                DebugPlay.read(intent)
                app.play.value = PlayRequest(id, DebugPlay.since, DebugPlay.source.orEmpty())
            }
            // Signed out: back to server selection.
            androidx.compose.runtime.LaunchedEffect(app.signedOut.intValue) {
                if (app.signedOut.intValue > 0) {
                    val again = runCatching { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { app.rk.startNeedsSignIn() } }.getOrDefault(false)
                    app.signedOutAgain(again)
                    phase = if (again) Phase.SignInAgain else Phase.Server
                }
            }
            // After "sign in again": the new account makes the app start.
            (phase as? Phase.SignInKind)?.let {
                androidx.compose.runtime.LaunchedEffect(it) {
                    while (app.accountId().isEmpty()) kotlinx.coroutines.delay(500)
                    phase = Phase.Start
                }
            }
            // The screen as a recorded layer: the account switch takes its freeze frame from it
            // (`AccountSwitchTransition`) without a second draw pass.
            val screen = androidx.compose.ui.graphics.rememberGraphicsLayer()
            androidx.compose.runtime.SideEffect { AccountSwitchTransition.screen = screen }
            Box(Modifier.fillMaxSize().background(Theme.reason)) {
                Box(Modifier.fillMaxSize().drawWithContent {
                    screen.record { this@drawWithContent.drawContent() }
                    drawLayer(screen)
                }) {
                // The sign-in pages know the window's width too (iOS sets `wide` at the root): on a tablet their buttons stand under the group.
                val wide = rememberWide(app)
                androidx.compose.runtime.CompositionLocalProvider(LocalWide provides wide) {
                when (val p = phase) {
                    Phase.Server -> Unit  // drawn below, so its hello page stays over Start during the hand-over
                    is Phase.Login -> LoginPage(app, p.serverName, p.version,
                        otherServer = { phase = Phase.Server }) { phase = Phase.Start }
                    Phase.SignInAgain -> SignInAgainStart(app) { kind, address, user -> phase = Phase.SignInKind(kind, address, user) }
                    is Phase.SignInKind -> AddServerFlow(app, p.kind, p.address, presetUser = p.user, back = { phase = Phase.SignInAgain })
                    // Fresh after an account switch: stack, sections and pages belong to the previous account.
                    Phase.Start -> androidx.compose.runtime.key(app.accountSwitch.intValue) { MainScreen(app) }
                }
                // **Start is built under the hello page, which leaves only once Start stands** (iOS `RootView` + `AppModel.handOverHold`):
                // the first sign-in's last page stays over Start for 900 ms, then fades with `standard`, so the first frame seen is a
                // filled Start, never its skeleton.
                if (phase == Phase.Server || firstStartAlive) {
                    val shown by androidx.compose.animation.core.animateFloatAsState(
                        if (phase == Phase.Server || handOverHold) 1f else 0f,
                        de.paulherter.swiftly.design.motion(de.paulherter.swiftly.design.SwiftlyMotion.Role.Standard, exit = true), label = "handOver",
                        finishedListener = { if (it == 0f) firstStartAlive = false })
                    Box(Modifier.fillMaxSize().graphicsLayer { alpha = shown }) {
                        FirstStartFlow(app, connected = { name, version -> phase = Phase.Login(name, version) },
                            finished = {
                                handOverHold = true; firstStartAlive = true; phase = Phase.Start
                                handOverScope.launch { kotlinx.coroutines.delay(900); handOverHold = false }
                            })
                    }
                }
                }
                }
                // The account switch: freeze frame, flying profile picture, ring, above everything.
                AccountSwitchLayer()
                CrashNotice()
                // "Continue here": the card grows out of the badge (`Handoff.kt`).
                HandoffLayer(inPlayer = false)
                if (app.smallWindow.value) ImageImageHint {
                    startActivity(android.content.Intent(this@MainActivity, PlayerActivity::class.java))
                }
            }
        }
    }
}
