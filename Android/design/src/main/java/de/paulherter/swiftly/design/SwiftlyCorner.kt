// Twin of SwiftlyCorner.swift.
package de.paulherter.swiftly.design

/**
 * **The corners of phone and tablet: three steps.** 8 for a small picture, 16 for a picture, a card or a row, 24 for a surface
 * (menu, group, side column, floating bar). Inside a surface everything is 8 less, with 8 between.
 *
 * The television keeps the values it was drawn with (`SwiftlyTokens.Radius`). Buttons (16), search fields (22), sheets (38) and
 * pills stay tokens; nothing gets rounder there.
 */
object SwiftlyCorner {
    /** Set once by the television's activity, before anything is drawn. */
    @JvmStatic var tv: Boolean = false

    /** A small picture, and what stands inside a corner of 16. */
    val small: Float get() = SwiftlyTokens.Radius.small
    val coverMini: Float get() = on(8f, SwiftlyTokens.Radius.coverMini)
    /** A row or a control with a surface of its own. */
    val control: Float get() = on(16f, SwiftlyTokens.Radius.control)
    val tileSmall: Float get() = on(16f, SwiftlyTokens.Radius.tileSmall)
    val tileWide: Float get() = on(16f, SwiftlyTokens.Radius.tileWide)
    /** A row of the sidebar or of a library list. */
    val sideRow: Float get() = on(16f, SwiftlyTokens.Radius.small)
    val card: Float get() = on(24f, SwiftlyTokens.Radius.card)
    val area: Float get() = on(24f, SwiftlyTokens.Radius.area)
    val group: Float get() = on(24f, SwiftlyTokens.Radius.group)
    val menu: Float get() = on(24f, SwiftlyTokens.Radius.menu)

    private fun on(value: Float, tv: Float): Float = if (this.tv) tv else value
}
