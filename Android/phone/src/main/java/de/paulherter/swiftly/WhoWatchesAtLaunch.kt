package de.paulherter.swiftly

import android.content.Context
import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.platform.LocalContext
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.size.Size
import coil3.toBitmap
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.LaunchEntrance
import de.paulherter.swiftly.design.parts.LaunchGroundImage
import de.paulherter.swiftly.design.parts.SwiftlyLaunchLayer
import de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson
import de.paulherter.swiftly.design.parts.SwiftlyWhoWatchesCover
import de.paulherter.swiftly.design.parts.SwiftlyWhoWatchesServer
import de.paulherter.swiftly.design.parts.SwiftlyWhoWatchesStage
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.LookCloseButton
import de.paulherter.swiftly.support.LookGlowLayer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/** What the launch picker needs before its first frame, and the pictures it draws. */
internal object WhoWatches {
    /**
     * Decided before any view exists, so the picker stands in the first frame: whether it opens (`ProfilePickerRule`), Start held back
     * behind it (`LaunchEntrance`) and the faces on their way.
     */
    fun opensAtLaunch(app: SwiftlyApplication, ready: Boolean, always: Boolean): Boolean {
        val opens = ProfilePickerRule.opensAtTouchLaunch(app, ready, always)
        if (opens) {
            LaunchEntrance.begin()
            val loader = SingletonImageLoader.get(app)
            ProfilePickerRule.accounts(app).forEach { a -> a.image?.let { loader.enqueue(faceRequest(app, it)) } }
        }
        return opens
    }

    private fun faceRequest(context: Context, address: String): ImageRequest {
        val edge = (SwiftlyTokens.Size.avatarStage * context.resources.displayMetrics.density).toInt()
        return ImageRequest.Builder(context).data(address).size(Size(edge, edge)).build()
    }

    /** A person's picture in hand, so the tile and the flying circle draw the same one from their first frame. */
    suspend fun face(context: Context, address: String): Painter? =
        bitmap(context, faceRequest(context, address))?.let { BitmapPainter(it.asImageBitmap()) }

    private suspend fun bitmap(context: Context, request: ImageRequest): Bitmap? =
        (SingletonImageLoader.get(context).execute(request) as? SuccessResult)?.image?.toBitmap()

    private fun wallFile(app: SwiftlyApplication) = File(app.cacheDir, "launch-ground-wall.png")

    /** The wall shows titles of the account that was signed out. */
    fun wallForget(app: SwiftlyApplication) { wallFile(app).delete() }

    /** Only ever the stored picture, in the first frame, else the colour fields. */
    fun wall(app: SwiftlyApplication): Bitmap = LaunchGroundImage.stored(wallFile(app)) ?: LaunchGroundImage.fields(
        listOf(Theme.accent, SwiftlyPending.launchField1.color, SwiftlyPending.launchField2.color, SwiftlyPending.launchField3.color))

    /** The wall for the next cold start from the pictures of the Start page this device keeps; never blended in late. */
    suspend fun nextWall(app: SwiftlyApplication) = withContext(Dispatchers.IO) {
        val addresses = wallAddresses(StartPreview.read(app).orEmpty())
        val images = addresses.mapNotNull {
            bitmap(app, ImageRequest.Builder(app).data(it).size(Size(LaunchGroundImage.height, LaunchGroundImage.height)).allowHardware(false).build())
        }
        LaunchGroundImage.make(images)?.let { LaunchGroundImage.store(it, wallFile(app)) }
    }

    /** The first tiles of Continue Watching, then Next Episode and the new rows (iOS `HomeView.driftPictures`). */
    internal fun wallAddresses(rails: List<Rail>): List<String> =
        listOf("weiterschauen" to 4, "naechsteFolge" to 3, "neueFilme" to 3, "neueSerien" to 3).flatMap { (id, count) ->
            val rail = rails.firstOrNull { it.id == id } ?: return@flatMap emptyList()
            rail.tiles.take(count).mapNotNull { if (rail.landscape) it.landscape ?: it.poster else it.poster }
        }.distinct().take(LaunchGroundImage.cells)
}

/**
 * **"Wer schaut?" once at launch, phone and tablet** (iOS `WhoWatchesAtLaunch`). The phone: a calm full screen over Start, a page per
 * server; after the choice the picked circle flies to the header. The tablet: a full screen from below. [done]: it has left.
 */
@Composable
internal fun WhoWatchesAtLaunch(app: SwiftlyApplication, done: () -> Unit) {
    val context = LocalContext.current
    val wide = rememberWide(app)
    val jerk = rememberJerk()
    val accounts = remember { ProfilePickerRule.accounts(app) }
    val active = remember { accounts.firstOrNull { it.active } }
    var open by remember { mutableStateOf(true) }

    // Leaving without a flight: the rows start with it.
    fun leave() {
        open = false
        ProfilePickerRule.answered()
        LaunchEntrance.ensureReleased()
    }
    BackHandler(enabled = open) { leave() }

    SwiftlyLaunchLayer(open, rises = wide, gone = done) {
        if (wide) {
            val shared = remember { ProfilePickerRule.sharedNames(accounts.map { it.name }) }
            SwiftlyWhoWatchesCover(
                translated("Wer schaut?"),
                accounts.map { SwiftlySwitcherPerson(it.id, it.name, under = it.server.takeIf { _ -> it.name in shared }, image = it.image, active = it.active) },
                Theme.reason, glow = { SoftGlow(app) }, close = { LookCloseButton(dark = true) { leave() } },
                pick = { id ->
                    if (open) {
                        if (id != active?.id) {
                            jerk(Jerk.Medium)
                            app.switchAccount(id)
                        }
                        leave()
                    }
                })
        } else {
            val faces = remember { mutableStateMapOf<String, Painter>() }
            LaunchedEffect(Unit) {
                accounts.forEach { a -> a.image?.let { launch { WhoWatches.face(context, it)?.let { p -> faces[a.id] = p } } } }
                launch { WhoWatches.nextWall(app) }
            }
            val wall = remember { WhoWatches.wall(app).asImageBitmap() }
            // The accounts by server, in the order they were added; each server by its last known name, else its host.
            val servers = accounts.groupBy { it.address }.map { (address, people) ->
                SwiftlyWhoWatchesServer(address, people.first().server,
                    people.map { SwiftlySwitcherPerson(it.id, it.name, picture = faces[it.id], active = it.active) })
            }
            SwiftlyWhoWatchesStage(
                servers, active?.address, translated("Wer schaut?"), translated("Nicht mehr fragen"), wall, Theme.reason,
                glow = { SoftGlow(app) },
                pick = { id ->
                    jerk(Jerk.Medium)
                    ProfilePickerRule.answered()
                    // No waiting for the motion: the switch starts now and Start loads behind it.
                    if (id != active?.id) app.switchAccount(id)
                },
                leave = { ProfilePickerRule.set(app, false); leave() }, gone = done)
        }
    }
}

/** The look's soft glow (iOS `LookGlowLayer(glow: .soft)`). */
@Composable
private fun BoxScope.SoftGlow(app: SwiftlyApplication) {
    val p = app.looks.palette.value
    LookGlowLayer(p.glowColor, p.glowTint, app.looks.glowOpacity["soft"] ?: p.glowOpacity, Modifier.align(Alignment.TopCenter))
}
