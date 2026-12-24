package de.paulherter.swiftly

import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.view.accessibility.CaptioningManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

/**
 * **"Wie im System"**: the look Android's caption settings give (Settings > Accessibility > Captions), for the player and the preview.
 * Twin of `SubtitleOverlay.systemLook` / `SystemCaption`: size, letter colour, edge, box and typeface come from the system, the position
 * and the file switch stay the saved ones. [version] grows with every change there, so what is on screen follows at once.
 */
object SystemCaptions {
    private var manager: CaptioningManager? = null
    var version by mutableIntStateOf(0); private set

    fun start(context: Context) {
        if (manager != null) return
        manager = (context.applicationContext.getSystemService(Context.CAPTIONING_SERVICE) as? CaptioningManager)?.also {
            it.addCaptioningChangeListener(object : CaptioningManager.CaptioningChangeListener() {
                override fun onFontScaleChanged(fontScale: Float) { version++ }
                override fun onUserStyleChanged(userStyle: CaptioningManager.CaptionStyle) { version++ }
            })
        }
    }

    /** The system's caption typeface, `null` where the user named none. */
    val typeface: Typeface? get() = manager?.userStyle?.typeface

    /** The facts of a look as the core hands them out, with the system's own values in place of ours when the look says so. */
    fun facts(look: String, isTv: Boolean): JSONObject {
        val saved = JSONObject(KernRules.subtitleLookFacts(look, SubtitleBase.of(isTv)))
        val m = manager
        if (saved.optString("style") != "system" || m == null) return saved
        val base = JSONObject(KernRules.subtitleLookFacts("", SubtitleBase.of(isTv)))
        return resolve(saved, base.optDouble("fraction"), base.optInt("percent"), m.fontScale,
                       m.userStyle.let { s -> Style(s.edgeType.takeIf { s.hasEdgeType() }, s.foregroundColor.takeIf { s.hasForegroundColor() },
                                                    s.backgroundColor.takeIf { s.hasBackgroundColor() }, s.windowColor.takeIf { s.hasWindowColor() }) })
    }

    /** What the user set in the system's caption settings; `null` where he left it open. */
    internal class Style(val edge: Int?, val letters: Int?, val box: Int?, val window: Int?)

    internal fun resolve(saved: JSONObject, fraction: Double, percent: Int, fontScale: Float, style: Style): JSONObject {
        val edge = when (style.edge) {
            CaptioningManager.CaptionStyle.EDGE_TYPE_NONE -> "none"
            CaptioningManager.CaptionStyle.EDGE_TYPE_DROP_SHADOW -> "shadow"
            else -> "outline"
        }
        val letters = style.letters ?: Color.WHITE
        // The box behind the letters, or the caption window where only that one is set.
        val behind = listOf(style.box ?: 0, style.window ?: 0).maxBy { Color.alpha(it) }
        return saved.put("systemFace", true)
            .put("fraction", fraction * fontScale).put("percent", (percent * fontScale).toInt())
            .put("rgb", letters and 0xFFFFFF)
            .put("edge", edge).put("outline", if (edge == "outline") "normal" else "off").put("shadow", edge == "shadow").put("thickness", 3)
            .put("background", Color.alpha(behind) > 12).put("boxAlpha", Color.alpha(behind)).put("boxRgb", behind and 0xFFFFFF)
    }
}
