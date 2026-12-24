package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.PictureZoom
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerIntent
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.rustcore.PlayerPictureMode

// "Bild: Zoomen": the bars and the zoom are the core's (`BarReader`, `pictureZoom`); here is what the host adds. No Android types.

/** The picture as fitted: not grown, not moved. */
internal val wholePicture = PictureZoom(1.0, 0.0)

/** A small picture as the core's [BarReader][de.paulherter.swiftly.rustcore.BarReader] takes it: one grey byte per pixel. */
internal fun greyPicture(argb: IntArray): ByteArray = ByteArray(argb.size) { i ->
    val p = argb[i]
    ((77 * (p shr 16 and 0xff) + 150 * (p shr 8 and 0xff) + 29 * (p and 0xff)) shr 8).toByte()
}

// MARK: The remembered format (Apple `PictureModeStore`)

/** The remembered picture format: `bildformat` decides, the older `bildfuellend` only while it is unset. */
internal fun pictureMode(format: String?, legacy: String?): PlayerPictureMode = when {
    format.isNullOrEmpty() -> if (legacy == "1") PlayerPictureMode.FILL else PlayerPictureMode.ORIGINAL
    format == "zoom" -> PlayerPictureMode.ZOOM
    format == "fill" -> PlayerPictureMode.FILL
    else -> PlayerPictureMode.ORIGINAL
}

internal fun pictureWord(mode: PlayerPictureMode): String = when (mode) {
    PlayerPictureMode.ZOOM -> "zoom"
    PlayerPictureMode.FILL -> "fill"
    PlayerPictureMode.ORIGINAL -> "original"
}

/** The menus with [mode] marked under "Bild": the film player's menu state only knows filled or not, so "Zoomen" is marked here. */
internal fun PlayerMenus.withPicture(mode: PlayerPictureMode): PlayerMenus {
    fun modeOf(action: PlayerMenuAction) = ((action as? PlayerMenuAction.Player)?.intent as? PlayerIntent.Picture)?.mode
    val choices = picture.choices.map { it.copy(selected = modeOf(it.action) == mode) }
    val word = choices.firstOrNull { it.selected }?.label ?: return this
    val rows = options.rows.map { r ->
        if ((r.action as? PlayerMenuAction.Open)?.level == de.paulherter.swiftly.rustcore.PlayerMenuLevel.Picture) r.copy(value = word) else r
    }
    return copy(picture = picture.copy(choices = choices), options = options.copy(rows = rows))
}
