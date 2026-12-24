// Twin of Parts/Switcher.swift: choosing who watches. As a full screen ("Wer schaut?": round pictures in a grid), as a list inside a
// group (the people of a server with a check on the active one, the other servers, "add"), as a row in the launch sheet and as the
// launch stage. Picture, name, check, press and the hairline are written once. Model-free: people and servers in, taps out.
// Differs from iOS: the design module has no image loader, so a person's server picture is drawn by `LocalSwiftlyImageLoader` (the
// app sets it to Coil and does the fade-in there); `AsyncImage` has no twin. The adaptive grid is rows computed from the width.
// The icons are slots; the stage's "settle" offset is a `DpOffset`.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.Zero
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.motion
import kotlin.math.max
import kotlin.math.min

/** What the switcher is. */
enum class SwiftlySwitcherMode {
    /** "Wer schaut?": round pictures in a grid, one tile per person. */
    Screen,
    /** Rows for a group: the people of the server, then the other servers. */
    List,
    /** "Wer schaut?" in the launch sheet: one server's people side by side, the active one ringed in the accent; more than four wrap. */
    Row,
    /** "Wer schaut?" as the launch full screen on the phone: two big round pictures a line, centred, the name under each. No ring. */
    Stage,
}

/** One person. `name` and `under` come from the server and are shown as they are. */
data class SwiftlySwitcherPerson(
    val id: String,
    val name: String,
    /** A second line (the kind of server). */
    val under: String? = null,
    /** The server's picture (a URL), drawn by [LocalSwiftlyImageLoader]. */
    val image: String? = null,
    /** The picture already in hand (the app's image memory): drawn in the first frame, nothing is fetched. */
    val picture: Painter? = null,
    /** The person who is active now (the check). */
    val active: Boolean = false,
    /** The switch to this person is running. */
    val loading: Boolean = false,
)

/** Another server in the list. [reachable] `false`: its row is dimmed and takes no tap. */
data class SwiftlySwitcherServer(val id: String, val name: String, val person: String? = null, val reachable: Boolean = true)

/** The last tile or row ("Andere Person", "Konto hinzufügen"): its word, glyph and action. */
class SwiftlySwitcherOther(val title: String, val glyph: SwiftlyGlyphSlot, val action: () -> Unit)

/** Draws a person's picture from a URL, filling its box (circle clip applied by the caller). The app sets it (Coil) and fades it in. */
val LocalSwiftlyImageLoader = compositionLocalOf<@Composable (url: String, modifier: Modifier) -> Unit> { { _, _ -> } }

/** The round picture of a person: the picture in hand at once, else the server's image, the first letter while it is missing. */
@Composable
fun SwiftlyAvatar(
    name: String,
    size: Dp,
    modifier: Modifier = Modifier,
    image: String? = null,
    picture: Painter? = null,
    /** A stroke around the circle (selection, the profile area); none by default. */
    ring: Color? = null,
    ringWidth: Dp = SwiftlyTokens.Size.edgeLine.dp,
    /** The app is fetching the picture itself: the circle stays empty instead of showing the letter first. */
    awaiting: Boolean = false,
) {
    Box(
        modifier.size(size).background(SwiftlyTokens.Colors.surfaceRaised.color, CircleShape).clip(CircleShape)
            .then(if (ring != null) Modifier.border(ringWidth, ring, CircleShape) else Modifier).clearAndSetSemantics { },
        contentAlignment = Alignment.Center,
    ) {
        if (!awaiting || picture != null) {
            BasicText(
                name.trim().take(1).uppercase(),
                style = partDrawnText(size.value * 0.42f, TypeWeight.Semibold).copy(color = SwiftlyTokens.Colors.textSecondary.color),
            )
        }
        if (picture != null) {
            Image(picture, null, Modifier.fillMaxSize().clip(CircleShape), contentScale = ContentScale.Crop)
        } else if (image != null) {
            LocalSwiftlyImageLoader.current(image, Modifier.fillMaxSize().clip(CircleShape))
        }
    }
}

/** Four people a line, as many lines as needed (the launch sheet's row). */
const val SwiftlySwitcherRowColumns = 4

/**
 * The switcher. Pure layout; the page owns what a tap does.
 *
 * @param chosen `Stage` only: the person just picked. The others fade out and this one settles a little toward the centre while
 *   the page behind comes up. Under Reduce Motion nothing travels.
 * @param flies `Stage` only: the caller draws the chosen picture itself and carries it away (a flight to the header), so the
 *   chosen tile's own picture goes out at once and nothing settles.
 * @param settle `Stage` only: where the chosen tile (picture and name) glides to, as an offset from where it stands; without it
 *   the tile settles by `pickSettleTravel`.
 * @param caption `Stage` only: one quiet line under the chosen name ("Lade …"), faded in once someone is chosen.
 * @param avatarFrame `Stage` only: reports the tapped person's picture frame in window coordinates right before [pick], for that flight.
 */
@Composable
fun SwiftlySwitcher(
    mode: SwiftlySwitcherMode,
    people: List<SwiftlySwitcherPerson>,
    modifier: Modifier = Modifier,
    servers: List<SwiftlySwitcherServer> = emptyList(),
    other: SwiftlySwitcherOther? = null,
    checkGlyph: SwiftlyGlyphSlot = { },
    accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    line: Color = SwiftlyTokens.Colors.borderHairline.color,
    chosen: String? = null,
    flies: Boolean = false,
    settle: DpOffset? = null,
    caption: String? = null,
    avatarFrame: ((String, Rect) -> Unit)? = null,
    pick: (String) -> Unit,
    pickServer: (String) -> Unit = { },
) {
    when (mode) {
        SwiftlySwitcherMode.Screen -> ScreenGrid(people, other, line, modifier, pick)
        SwiftlySwitcherMode.List -> ListRows(people, servers, other, checkGlyph, accent, line, modifier, pick, pickServer)
        SwiftlySwitcherMode.Row -> RowGrid(people, accent, modifier, pick)
        SwiftlySwitcherMode.Stage -> Stage(people, chosen, flies, settle, caption, avatarFrame, modifier, pick)
    }
}

// MARK: Row

@Composable
private fun RowGrid(people: List<SwiftlySwitcherPerson>, accent: Color, modifier: Modifier, pick: (String) -> Unit) {
    val avatar = SwiftlyTokens.Size.avatarPerson.dp
    val tile = avatar + SwiftlyTokens.Spacing.sm.dp
    Column(
        modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.page.dp),
        verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp),
    ) {
        people.chunked(SwiftlySwitcherRowColumns).forEach { line ->
            Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                line.forEach { person ->
                    Column(
                        Modifier.width(tile).switcherPress(SwitcherPress.Dim, label = person.name, selected = person.active) { pick(person.id) },
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
                    ) {
                        Box(
                            Modifier.padding((SwiftlyTokens.State.focusRing * 2).dp).let {
                                if (person.active) it.border(SwiftlyTokens.State.focusRing.dp, accent, CircleShape) else it
                            },
                        ) { SwiftlyAvatar(person.name, avatar, image = person.image) }
                        BasicText(
                            person.name, style = partText(SwiftlyTokens.TypeScale.labelChip).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

// MARK: Stage

@Composable
private fun Stage(
    people: List<SwiftlySwitcherPerson>, chosen: String?, flies: Boolean, settle: DpOffset?, caption: String?,
    avatarFrame: ((String, Rect) -> Unit)?, modifier: Modifier, pick: (String) -> Unit,
) {
    val reduce = LocalReduceMotion.current
    val ring = SwiftlyTokens.State.focusRing
    val avatar = SwiftlyTokens.Size.avatarStage.dp
    val tile = avatar + (ring * 4).dp
    // Two a line; an odd last person sits centred under the pair, like Apple TV, never alone at the left.
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xl.dp)) {
        people.chunked(2).forEach { pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.cardGap.dp), verticalAlignment = Alignment.Top) {
                pair.forEach { person ->
                    val picked = chosen == person.id
                    // Picked: the others go, this one settles toward the centre (transform and opacity only).
                    // They leave on the sheet's exit spring, as the page's words do.
                    val visible by animateAlphaAsState(if (chosen == null || picked) 1f else 0f, motion(SwiftlyMotion.Role.Sheet, exit = true), reduce, "stageVisible")
                    val shrink by animateFloatAsState(if (chosen != null && !picked && !reduce) 0.96f else 1f, motion<Float>(SwiftlyMotion.Role.Sheet, exit = true), label = "stageShrink")
                    val travel = settle ?: DpOffset(Dp.Zero, SwiftlyPending.pickSettleTravel.dp)
                    val dx by animateFloatAsState(if (picked && !reduce && !flies) travel.x.value else 0f, motion<Float>(SwiftlyMotion.Role.Standard), label = "stageDx")
                    val dy by animateFloatAsState(if (picked && !reduce && !flies) travel.y.value else 0f, motion<Float>(SwiftlyMotion.Role.Standard), label = "stageDy")
                    // The flying picture carries the person; the name goes with the others (the sheet's exit spring).
                    val nameAlpha by animateFloatAsState(if (flies && picked) 0f else 1f, motion<Float>(SwiftlyMotion.Role.Sheet, exit = true), label = "stageName")
                    // Where the picture stands right now: read again at the tap, so the flight starts from what is on screen.
                    val place = remember { arrayOfNulls<LayoutCoordinates>(1) }
                    fun report() { place[0]?.takeIf { it.isAttached }?.let { avatarFrame?.invoke(person.id, it.wholeInWindow()) } }
                    Column(
                        Modifier.width(tile)
                            .graphicsLayer { alpha = visible; scaleX = shrink; scaleY = shrink; translationX = dx * density; translationY = dy * density }
                            .switcherPress(SwitcherPress.Scale, label = person.name, selected = person.active) { report(); pick(person.id) },
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
                    ) {
                        // The ring's room stays so the tile measures the same as the other modes'; no ring is drawn. A flying copy takes
                        // over at the same spot: this one goes out in the same frame.
                        Box(
                            Modifier.padding((ring * 2).dp).graphicsLayer { alpha = if (flies && picked) 0f else 1f }
                                .onGloballyPositioned { place[0] = it },
                        ) { SwiftlyAvatar(person.name, avatar, image = person.image, picture = person.picture) }
                        BasicText(
                            person.name, Modifier.graphicsLayer { alpha = nameAlpha },
                            style = partText(SwiftlyTokens.TypeScale.labelFieldMedium).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                        if (caption != null) {
                            AnimatedVisibility(picked, enter = fadeIn(tween(250, delayMillis = 350, easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)))) {
                                BasicText(
                                    caption,
                                    style = partText(SwiftlyTokens.TypeScale.labelFieldMedium).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The whole frame in the window, also where a scroll area cuts a part of it off. */
private fun LayoutCoordinates.wholeInWindow(): Rect =
    Rect(localToWindow(Offset.Zero), localToWindow(Offset(size.width.toFloat(), size.height.toFloat())))

// MARK: Screen

/** On a wide screen the picker fills a whole display: the pictures are 1.4 x the phone's stage picture; the phone keeps the profile face. */
private const val ScreenAvatarShare = 1.4f

@Composable
private fun ScreenGrid(people: List<SwiftlySwitcherPerson>, other: SwiftlySwitcherOther?, lineColor: Color, modifier: Modifier, pick: (String) -> Unit) {
    // Twin of the iOS grid: as many columns as there are tiles, up to three a line; every tile is `profileFace + md` wide with `lg`
    // between, and each line stands centred, so a last line with fewer tiles sits under the others, never at the left edge.
    val cells: List<Any> = people + listOfNotNull(other)
    val columns = max(1, min(cells.size, 3))
    BoxWithConstraints(modifier.fillMaxWidth()) {
    val avatar = if (SwiftlyDevice.current == SwiftlyDevice.Pad) padAvatar(columns, maxWidth) else SwiftlyTokens.Size.profileFace.dp
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.blockGap.dp)) {
        cells.chunked(columns).forEach { cellsInLine ->
            // A line still wider than its column stays centred.
            Row(
                Modifier.wrapContentWidth(Alignment.CenterHorizontally, unbounded = true),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp), verticalAlignment = Alignment.Top,
            ) {
                for (cell in cellsInLine) {
                    Box(Modifier.width(avatar + SwiftlyTokens.Spacing.md.dp), contentAlignment = Alignment.TopCenter) {
                        when (cell) {
                            is SwiftlySwitcherPerson -> PersonTile(cell, avatar, pick)
                            is SwiftlySwitcherOther -> OtherTile(cell, avatar, lineColor)
                        }
                    }
                }
            }
        }
    }
    }
}

/**
 * The big pictures only where a line of [columns] fits into [width] with the page's margins: beside the profile list of an upright
 * tablet the column is narrower than three of them, and the outer ones were cut at its edges (F-413). Otherwise the phone's size.
 */
internal fun padAvatar(columns: Int, width: Dp): Dp {
    val big = (SwiftlyTokens.Size.avatarStage * ScreenAvatarShare).dp
    val line = (big + SwiftlyTokens.Spacing.md.dp) * columns + SwiftlyTokens.Spacing.lg.dp * (columns - 1)
    return if (line + SwiftlyTokens.Spacing.page.dp * 2 <= width) big else SwiftlyTokens.Size.profileFace.dp
}

@Composable
private fun PersonTile(person: SwiftlySwitcherPerson, avatar: Dp, pick: (String) -> Unit) {
    Column(
        Modifier.fillMaxWidth().switcherPress(SwitcherPress.Dim, label = listOfNotNull(person.name, person.under).joinToString(", ")) { pick(person.id) },
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
    ) {
        SwiftlyAvatar(person.name, avatar, image = person.image)
        BasicText(
            person.name, style = partText(SwiftlyTokens.TypeScale.labelChip).copy(color = SwiftlyTokens.Colors.textPrimary.color, textAlign = TextAlign.Center),
            maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        // Two people with one name (on two servers): the server's name tells them apart.
        person.under?.let {
            BasicText(
                it, style = partText(SwiftlyTokens.TypeScale.captionSmall).copy(color = SwiftlyTokens.Colors.textTertiary.color, textAlign = TextAlign.Center),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun OtherTile(o: SwiftlySwitcherOther, avatar: Dp, line: Color) {
    Column(
        Modifier.fillMaxWidth().switcherPress(SwitcherPress.Dim, label = o.title, onClick = o.action),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
    ) {
        Box(
            Modifier.size(avatar).border((SwiftlyTokens.State.focusRing * 0.75f).dp, line, CircleShape).clearAndSetSemantics { },
            contentAlignment = Alignment.Center,
        ) { DrawGlyph(o.glyph, SwiftlyTokens.TypeScale.headingSection.size.dp, SwiftlyTokens.Colors.textSecondary.color) }
        BasicText(o.title, style = partText(SwiftlyTokens.TypeScale.labelChip).copy(color = SwiftlyTokens.Colors.textSecondary.color, textAlign = TextAlign.Center))
    }
}

// MARK: List

@Composable
private fun ListRows(
    people: List<SwiftlySwitcherPerson>, servers: List<SwiftlySwitcherServer>, other: SwiftlySwitcherOther?, checkGlyph: SwiftlyGlyphSlot,
    accent: Color, line: Color, modifier: Modifier, pick: (String) -> Unit, pickServer: (String) -> Unit,
) {
    val rowAvatar = SwiftlyTokens.Size.switcherAvatar.dp
    val inGroup = LocalSwiftlyRowInGroup.current
    /** The hairline above a row (in the text column), drawn the way the settings rows draw theirs. */
    @Composable
    fun Shell(first: Boolean, dimmed: Boolean, row: @Composable () -> Unit) {
        Box(
            Modifier.graphicsLayer { alpha = if (dimmed) SwiftlyTokens.State.disabledOpacity else 1f }
                .drawBehind {
                    if (inGroup || !first) {
                        val start = (SwiftlyTokens.Spacing.rowPadH + SwiftlyTokens.Size.switcherAvatar + SwiftlyTokens.Spacing.md).dp.toPx()
                        drawRect(line, androidx.compose.ui.geometry.Offset(start, 0f), androidx.compose.ui.geometry.Size(this.size.width - start, SwiftlyPartsTheme.rowHairline.dp.toPx()))
                    }
                },
        ) { row() }
    }

    Column(modifier) {
        people.forEachIndexed { index, person ->
            Shell(index == 0, false) {
                RowFace(
                    Modifier.switcherPress(SwitcherPress.Wash, enabled = !person.loading, label = person.name, selected = person.active) { pick(person.id) },
                    lead = { SwiftlyAvatar(person.name, rowAvatar, image = person.image) },
                    text = {
                        BasicText(
                            person.name,
                            style = partText(if (person.active) SwiftlyTokens.TypeScale.labelRowTitle else SwiftlyTokens.TypeScale.labelRow).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                        person.under?.let {
                            BasicText(
                                it, style = partText(SwiftlyTokens.TypeScale.captionSmall).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                                maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                        }
                    },
                    end = {
                        if (person.loading) SwiftlySpinner(diameter = SwiftlyPartsTheme.spinnerSmall)
                        else if (person.active) Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(checkGlyph, SwiftlyTokens.TypeScale.headingCategory.size.dp, accent) }
                    },
                )
            }
        }
        servers.forEach { server ->
            Shell(false, !server.reachable) {
                RowFace(
                    Modifier.switcherPress(SwitcherPress.Wash, enabled = server.reachable, label = server.name) { pickServer(server.id) },
                    lead = { SwiftlyAvatar(server.name, rowAvatar) },
                    text = {
                        BasicText(
                            server.name, style = partText(SwiftlyTokens.TypeScale.labelRow).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    },
                    end = {
                        val who = server.person
                        if (who != null && server.reachable) {
                            BasicText(
                                who, style = partText(SwiftlyTokens.TypeScale.captionDefault).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                                maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                        }
                    },
                )
            }
        }
        if (other != null) {
            Shell(people.isEmpty() && servers.isEmpty(), false) {
                RowFace(
                    Modifier.switcherPress(SwitcherPress.Wash, label = other.title, onClick = other.action),
                    lead = {
                        Box(Modifier.size(rowAvatar).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                            DrawGlyph(other.glyph, SwiftlyTokens.TypeScale.labelRow.size.dp, SwiftlyTokens.Colors.textSecondary.color)
                        }
                    },
                    text = {
                        BasicText(
                            other.title, style = partText(SwiftlyTokens.TypeScale.labelRow).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                        )
                    },
                    end = { },
                )
            }
        }
    }
}

@Composable
private fun RowFace(modifier: Modifier, lead: @Composable () -> Unit, text: @Composable () -> Unit, end: @Composable () -> Unit) {
    Row(
        modifier.fillMaxWidth().heightIn(min = SwiftlyTokens.Size.rowSettings.dp)
            .padding(horizontal = SwiftlyTokens.Spacing.rowPadH.dp, vertical = SwiftlyTokens.Spacing.sm.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        lead()
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.xs / 2).dp)) { text() }
        end()
    }
}

// MARK: Press

/**
 * Press of a tile or row: the surface dims (`Dim`), a row shows the pressed tone (`Wash`), a stage picture scales down under the
 * finger and springs back on release (`Scale`, `state.pressed-scale`; no scale under Reduce Motion).
 */
private enum class SwitcherPress { Dim, Wash, Scale }

@Composable
private fun Modifier.switcherPress(
    kind: SwitcherPress, enabled: Boolean = true, label: String? = null, selected: Boolean = false, onClick: () -> Unit,
): Modifier {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val dim by animateFloatAsState(
        if (kind == SwitcherPress.Dim && pressed) SwiftlyTokens.State.pressedDim else 1f,
        if (pressed) motion<Float>(SwiftlyMotion.Role.Instant) else motion<Float>(SwiftlyMotion.Role.Press), label = "switcherDim",
    )
    val scale = partPressScale(kind == SwitcherPress.Scale && pressed, SwiftlyTokens.State.pressedScale)
    val wash = SwiftlyTokens.Colors.surfacePressed.color
    val showWash = kind == SwitcherPress.Wash && pressed
    return this
        .graphicsLayer { alpha = dim; scaleX = scale; scaleY = scale }
        .drawBehind { if (showWash) drawRect(wash) }
        .clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
        .semantics { if (label != null) contentDescription = label; this.selected = selected }
}
