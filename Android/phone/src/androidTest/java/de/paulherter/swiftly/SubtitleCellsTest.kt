package de.paulherter.swiftly

import android.app.Instrumentation
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.net.URL
import java.util.concurrent.atomic.AtomicReference

/**
 * **The Android side of the iPhone comparison of the subtitle look (SP-005).** Input in `filesDir/sp005/in`
 * (`cells.json`, `frame-light.png`, `frame-dark.png`, the same files the iPhone run reads), output in `.../out`.
 * - `offscreenCells`: the real `TextCaptionView` drawn on the two fixed frames (a cell may carry its own `text`, `\n` for two lines), one PNG per cell, picture 2556 x 1179 at 3x (an iPhone landscape).
 * - `inPlayerCells`: the real `PlayerEngine` playing the fixture film "Untertitel-Film" (needs `-e fixture`), a screenshot with and without the cue,
 *   and the same layer drawn offscreen over the screenshot without the cue: the two must agree (the player draws what the grid shows).
 */
@RunWith(AndroidJUnit4::class)
class SubtitleCellsTest {
    private val inst: Instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app: Context = inst.targetContext
    private val dir: File = File(app.filesDir, "sp005")
    private val out: File = File(dir, "out").also { it.mkdirs() }
    private val fixture: String? = InstrumentationRegistry.getArguments().getString("fixture")
    private var engine: PlayerEngine? = null
    private var activity: ProbeActivity? = null

    @After fun down() {
        inst.runOnMainSync { engine?.media3Down() }
        activity?.finish()
    }

    private fun <T> main(block: () -> T): T { val o = AtomicReference<T>(); inst.runOnMainSync { o.set(block()) }; return o.get() }

    private fun cells(): JSONArray = JSONArray(File(dir, "in/cells.json").readText())

    private fun lookOf(set: JSONObject): String {
        var look = ""
        for (k in set.keys()) look = KernRules.subtitleLookChange(look, k, set.getString(k))
        return look
    }

    private fun save(b: Bitmap, name: String) { File(out, "$name.png").outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) } }

    @Test fun offscreenCells() {
        val threeX = Configuration(app.resources.configuration).apply { densityDpi = 480 }
        val ctx = app.createConfigurationContext(threeX)
        val numbers = StringBuilder()
        for (frameName in listOf("light", "dark")) {
            val frame = BitmapFactory.decodeFile(File(dir, "in/frame-$frameName.png").path)
            val cells = cells()
            for (i in 0 until cells.length()) {
                val cell = cells.getJSONObject(i)
                val facts = JSONObject(KernRules.subtitleLookFacts(lookOf(cell.getJSONObject("set")), 0.82))
                val view = main { TextCaptionView(ctx).also { it.apply(facts); it.setCues(listOf(cell.optString("text", "Hörst du das auch?"))) } }
                val bmp = main { view.renderOver(frame) }
                val name = "${cell.getString("name")}-$frameName"
                save(bmp, name)
                numbers.append("$name font-px=${frame.height * facts.getDouble("fraction")}\n")
            }
        }
        File(out, "numbers.txt").writeText(numbers.toString())
    }

    private fun get(path: String): String = URL(fixture + path).openStream().use { String(it.readBytes()) }

    @Test fun inPlayerCells() {
        assumeTrue("needs -e fixture", fixture != null)
        val id = InstrumentationRegistry.getArguments().getString("item") ?: "g5"
        val streams = JSONObject(get("/Items/$id/PlaybackInfo")).getJSONArray("MediaSources").getJSONObject(0).getJSONArray("MediaStreams")
        val subs = (0 until streams.length()).map { streams.getJSONObject(it) }.filter { it.optBoolean("IsExternal") }
            .map { it.getLong("Index") to fixture + it.getString("DeliveryUrl") }
        val a = inst.startActivitySync(Intent(app, ProbeActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra("landscape", true)) as ProbeActivity
        activity = a
        val e = main { PlayerEngine(app, false, "") }
        engine = e
        inst.runOnMainSync {
            e.media3Configure("auto", false)
            e.attach(a.host)
            e.attachCaptions(a.host)
            e.openMedia3("$fixture/Videos/$id/stream", 0.0, subs)
            e.pause()
        }
        fun waitFor(what: String, ms: Long = 20_000, cond: () -> Boolean) {
            val end = System.currentTimeMillis() + ms
            while (System.currentTimeMillis() < end) { if (cond()) return; Thread.sleep(50) }
            throw AssertionError("timed out waiting for $what")
        }
        waitFor("text tracks") { main { e.spuTracks?.size ?: 0 } > 0 }
        val trackId = main { e.spuTracks!! }[0].id
        waitFor("first frame") { main { e.length } > 0 }
        Thread.sleep(1500)
        // The headless emulator delivers no decoded frame, so the engine never learns the picture's size: give the caption frame the
        // fixture's 16:9 (the Compose player does the same from the engine's size event).
        inst.runOnMainSync {
            e.attachCaptions(a.host)
            val f = PlayerEngine::class.java.getDeclaredField("captionFrame").apply { isAccessible = true }
            (f.get(e) as androidx.media3.ui.AspectRatioFrameLayout).apply { setAspectRatio(16f / 9f); alpha = 1f }   // the player fades the frame in with the first picture
        }
        Thread.sleep(800)
        main { e.time = 5_000 }
        Thread.sleep(1500)
        val off = inst.uiAutomation.takeScreenshot()
        e.spuTrack = trackId
        waitFor("cue") { e.cueText.isNotEmpty() }
        val report = StringBuilder()
        val cells = cells()
        for (i in 0 until cells.length()) {
            val cell = cells.getJSONObject(i)
            val name = cell.getString("name")
            if (name.startsWith("size-") || name == "raised") continue
            main { e.lookSet(lookOf(cell.getJSONObject("set"))) }
            Thread.sleep(900)
            val on = inst.uiAutomation.takeScreenshot()
            val cue = e.cueText
            val layer = main { e.captionLayer!! }
            val loc = IntArray(2); inst.runOnMainSync { layer.getLocationOnScreen(loc) }
            val w = layer.width; val h = layer.height
            Log.i("SubtitleCells", "textview=${layer.text.width}x${layer.text.height} shown='${layer.text.shownText}' vis=${layer.text.visibility} alpha=${layer.alpha} parentAlpha=${(layer.parent as android.view.View).alpha}")
            Log.i("SubtitleCells", "host=${a.host.width}x${a.host.height} children=${a.host.childCount} parent=${layer.parent} pw=${(layer.parent as android.view.View).width}x${(layer.parent as android.view.View).height} vis=${layer.visibility} attached=${layer.isAttachedToWindow}")
            Log.i("SubtitleCells", "screen=${on.width}x${on.height} layer=${w}x$h at ${loc[0]},${loc[1]}")
            val onCrop = Bitmap.createBitmap(on, loc[0], loc[1], w, h)
            val offCrop = Bitmap.createBitmap(off, loc[0], loc[1], w, h)
            // The live view (cue from Media3, look from the engine) drawn by its own onDraw into a copy of the frame without the cue:
            // the swiftshader screenshot does not show the caption layer, so this is the player's own drawing.
            val live = offCrop.copy(Bitmap.Config.ARGB_8888, true)
            inst.runOnMainSync { layer.text.draw(android.graphics.Canvas(live)) }
            val synth = main { layer.text.setCues(listOf(cue)); layer.text.renderOver(offCrop) }
            var differ = 0; var textPixels = 0
            val p = IntArray(w * h); val q = IntArray(w * h); val r = IntArray(w * h)
            live.getPixels(p, 0, w, 0, 0, w, h); synth.getPixels(q, 0, w, 0, 0, w, h); offCrop.getPixels(r, 0, w, 0, 0, w, h)
            for (k in p.indices) {
                if (Math.abs(Color.red(r[k]) - Color.red(p[k])) + Math.abs(Color.green(r[k]) - Color.green(p[k])) + Math.abs(Color.blue(r[k]) - Color.blue(p[k])) > 30) {
                    textPixels++
                    if (Math.abs(Color.red(q[k]) - Color.red(p[k])) + Math.abs(Color.green(q[k]) - Color.green(p[k])) + Math.abs(Color.blue(q[k]) - Color.blue(p[k])) > 40) differ++
                }
            }
            save(live, "player-$name")
            save(onCrop, "player-$name-screenshot")
            save(offCrop, "player-$name-nocue")
            save(synth, "player-$name-offscreen")
            val line = "$name layer=${w}x$h at ${loc[0]},${loc[1]} cue='$cue' textPixels=$textPixels differ=$differ"
            Log.i("SubtitleCells", line); report.append(line).append('\n')
        }
        File(out, "inplayer.txt").writeText(report.toString())
    }
}
