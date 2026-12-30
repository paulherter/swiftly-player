package de.paulherter.swiftly.shared

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens

/**
 * **The phone's look, copied, not invented.**
 *
 * Source: `Sources/Shared/Colors.swift` (colors) and `Sources/Shared/Style.swift` (dimensions,
 * type; sections "Maße — iPhone" and "Schrift — iPhone"). **Never from `Sources/macOS/Style.swift`**:
 * that is the Mac file with different numbers, and mixing them up cost a whole round on Linux.
 *
 * If a value changes there, it changes here, with the same names.
 *
 * **dp instead of pt.** An iOS point and an Android dp are the same measure (1/160 inch vs 1/163
 * on Apple), so the numbers are taken unchanged. Type sizes are `sp` so the system font size
 * scales them (Dynamic Type on Android, at no cost).
 */
/**
 * **The app's motion names**, as `Theme.*` in `Sources/Shared/Style.swift` and `Motion.*` in `Sources/Shared/Motion.swift`: each
 * name points at a role of [SwiftlyMotion] and holds no number of its own, so a page moves exactly like the parts beside it.
 * Only the page push and the release of a gesture keep their own curves (UIKit's `NavigationStack`, which is no role).
 */
object Motion {
    val soft = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    /**
     * **UIKit's navigation curve, measured**, the one compose-cupertino uses for
     * `UINavigationController`. Several own attempts looked wrong at pixel level.
     */
    val cupertino = CubicBezierEasing(0.2833f, 0.99f, 0.31833f, 0.99f)
    /** `Theme.reveal`: tiles, images, placeholder to content. */
    fun <T> reveal(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Standard)
    /**
     * `Theme.sectionSwitch`. The travel is half a percent of the scale ([SectionMetric]), less than the distance at which a
     * Compose spring counts as arrived, so it carries its own threshold; without it the page would jump.
     */
    fun sectionSwitch(): FiniteAnimationSpec<Float> = SwiftlyMotion.spec(SwiftlyMotion.Role.Section, visibilityThreshold = SwiftlyMotion.ScaleThreshold)
    /** `Theme.leap`: expanding, chevrons. */
    fun <T> leap(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Leap)
    /** `Theme.toggle`: switching between two states. */
    fun <T> toggle(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Toggle)
    /** `Theme.sheetMotion` / `Motion.sheet`: a surface from below, a part of a sheet opening. No overshoot. */
    fun <T> sheet(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Emphasized)
    /** `Motion.change`: content that changes in place, a look's colors and glow, a step of a sheet. */
    fun <T> change(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Standard)
    /** `Motion.select`: the segments' surface, the ring around a dot. */
    fun <T> select(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Select)
    /** `Motion.pageBeforeSheet`: the page goes first, the sheet follows 0.18 s later. */
    const val PageBeforeSheetMs = 180L
    /** `Theme.fadeReduced`: the short ease-out fade that replaces every movement when reduced motion is on. */
    fun <T> fadeReduced(): FiniteAnimationSpec<T> = SwiftlyMotion.reducedFade()
    /**
     * The `NavigationStack` push: about 350 ms, quick start, long tail. **Not the UIKit curve**: for
     * opening it was too fast at pixel level; for going back it is right.
     */
    fun <T> page(): FiniteAnimationSpec<T> = tween(350, easing = CubicBezierEasing(0.25f, 0.8f, 0.25f, 1f))
    /** Back via the button: **same length as opening**; unequal durations read as a wrong curve. */
    fun <T> back(): FiniteAnimationSpec<T> = tween(350, easing = cupertino)
    /**
     * **After a gesture, continue at the finger's speed** with no overshoot, so a fling does not first
     * brake and then restart. For the back gesture and a thrown sheet.
     */
    // As compose-cupertino on release: a fast spring without overshoot (StiffnessMedium).
    fun <T> toss(): FiniteAnimationSpec<T> = spring(dampingRatio = 1f, stiffness = 1500f)
    /** `Theme.pressRelease`: the release of a press. The press itself has **no** duration: feedback that fades in comes too late. */
    fun <T> release(): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Press)
    /** `Theme.sectionMetric`: corrected downward three times; 0.97 and 0.99 were visible at the top edge. */
    const val SectionMetric = 0.995f

    /**
     * **"Remove animations" / "Reduce motion".**
     *
     * With animations off, Android sets the duration of all Compose animations to zero itself, so
     * one-off motion needs nothing. **Continuous motion is not covered:** an endless loop with
     * duration 0 keeps running, just harshly. Anything that pulses (loading grid, breathing glyph)
     * checks this, as `Theme.motionReduced` is checked on Apple.
     */
    fun reduced(context: Context): Boolean =
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f

    /**
     * **Reduce Motion, one rule for every transition that moves** (Apple: `Theme.motionReduced ? .opacity : movement`): with
     * the system's "Remove animations" on, a slide or scale becomes a crossfade over `fadeReduced`; otherwise the movement as given.
     */
    fun orFade(reduced: Boolean, moving: EnterTransition): EnterTransition = if (reduced) fadeIn(fadeReduced()) else moving
    fun orFade(reduced: Boolean, moving: ExitTransition): ExitTransition = if (reduced) fadeOut(fadeReduced()) else moving
    fun orFade(reduced: Boolean, moving: ContentTransform): ContentTransform =
        if (reduced) fadeIn(fadeReduced()) togetherWith fadeOut(fadeReduced()) else moving
}

/**
 * The activity roots give the design parts the system motion preference and the app's translated accessibility labels.
 */
@Composable
fun ProvideSwiftlyDesignEnvironment(content: @Composable () -> Unit) {
    // Haptics only on a phone and a tablet (a finger on glass): none on Android TV (nothing vibrates) and none on a desktop session.
    de.paulherter.swiftly.design.ProvideSwiftlyHaptics(enabled = de.paulherter.swiftly.design.parts.SwiftlyDevice.current.isTouch) {
        CompositionLocalProvider(
            de.paulherter.swiftly.design.LocalReduceMotion provides motionReduced(),
            // A text that names only its size and weight is in the app's font too, not in the system's.
            androidx.compose.material3.LocalTextStyle provides androidx.compose.material3.LocalTextStyle.current.copy(fontFamily = AppFont),
            // A list gives way at its edge under a finger, as on iOS, instead of Android's stretch.
            androidx.compose.foundation.LocalOverscrollFactory provides
                if (de.paulherter.swiftly.design.parts.SwiftlyDevice.current.isTouch) de.paulherter.swiftly.design.parts.SwiftlyRubberBandFactory
                else androidx.compose.foundation.LocalOverscrollFactory.current,
            de.paulherter.swiftly.design.parts.LocalSwiftlyPartLabels provides
                de.paulherter.swiftly.design.parts.SwiftlyPartLabels(
                    close = translated("Schließen"),
                    loading = translated("Lädt"),
                    actions = translated("Aktionen"),
                ),
            content = content,
        )
    }
}

/**
 * The same, **read from the system once and then only when it changes.**
 *
 * `Motion.reduced` queries system storage; in `FocusArea` the call sits behind every tile of a row and would rerun on each
 * recomposition. Turning the setting on or off reaches an open app at once, as on Apple.
 */
@Composable
fun motionReduced(): Boolean {
    val context = LocalContext.current
    return remember(context) { ReducedSetting.of(context.applicationContext ?: context) }.value
}

/** The one listener on the system setting, held by the app for as long as it runs. */
private object ReducedSetting {
    private var held: Pair<Context, State<Boolean>>? = null

    fun of(app: Context): State<Boolean> {
        held?.let { (owner, state) -> if (owner === app) return state }
        val state = mutableStateOf(Motion.reduced(app))
        app.contentResolver.registerContentObserver(
            Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE), false,
            object : ContentObserver(Handler(Looper.getMainLooper())) {
                override fun onChange(selfChange: Boolean) { state.value = Motion.reduced(app) }
            },
        )
        held = app to state
        return state
    }
}

/** The typeface: Onest, the same variable file the Apple apps load (`SwiftlyType.onest` in :design). */
val AppFont: androidx.compose.ui.text.font.FontFamily get() = de.paulherter.swiftly.design.SwiftlyType.onest

object Theme {
    /**
     * Android TV keeps its own look for now (separate pass); the phone reads every colour, radius and spacing below
     * from `SwiftlyTokens` (generated, the same names as on Apple); the type levels keep the touch ladder of `DesignTokens`, as on iOS. Set once in `TvActivity.onCreate`.
     */
    @JvmStatic var tvMode: Boolean = false
        set(value) { field = value; SwiftlyCorner.tv = value }

    // MARK: Colors (verbatim from Colors.swift)
    //
    // **All neutral tones are truly neutral: R = G = B, chroma 0.000.** They were once at hue 285.9
    // (read reddish), then at the accent's hue (greenish), then on Apple's blue track. Read the
    // brand rules before changing hue again.
    //
    // Ground and surfaces are counted out pixel by pixel from a reference app: measured, not chosen.
    // Pure black exists in exactly one place: behind the picture in the player.

    // Every neutral tone reads the palette tokens on phone and TV alike (TV had its own greys); only `font` differs.
    /** The ground of **every** page. */
    val reason get() = SwiftlyTokens.Colors.surfaceBase.color
    /** The card on a settings page: one large, calm block. */
    val groupsArea get() = SwiftlyTokens.Colors.surfaceGroup.color
    /** **Everything you can touch:** buttons, fields, pills, sheets. One tone, not two. */
    val area get() = SwiftlyTokens.Colors.surfaceControl.color
    /** What lies on a `area`: selected chip, selected row. */
    val raised get() = SwiftlyTokens.Colors.surfaceRaised.color
    /**
     * The surface of a **pressed** secondary button. Own value, not `erhoeht.copy(alpha = 1.6f)`:
     * alpha above 1 clamps to 1.0 and the press was invisible. **Only full-strength text on it**
     * (`schriftSehrLeise` has 3.94:1 here).
     */
    val pressedArea get() = SwiftlyTokens.Colors.surfacePressed.color

    /**
     * **Solid values, no alpha.** Alpha changes its effect as soon as something lies beneath: over a
     * poster "quiet" became "unreadable". Contrast on `reason`: 19.03 / 11.85 / 6.60; on `area`
     * 15.13 / 9.42 / 5.25; on `erhoeht` 13.20 / 8.22 / 4.58.
     */
    val font get() = if (tvMode) Color.White else SwiftlyTokens.Colors.textPrimary.color   // Android TV also paints pure white surfaces and glass ink with it
    /** Primary text off the glass, on every device (`text.primary`); on Android TV `font` stays the pure white of surfaces and glass ink. */
    val fontText get() = SwiftlyTokens.Colors.textPrimary.color
    val fontQuiet get() = SwiftlyTokens.Colors.textSecondary.color
    val fontVeryQuiet get() = SwiftlyTokens.Colors.textTertiary.color

    /** Hairline between rows. Alpha, because it also lies over posters. */
    val line get() = SwiftlyTokens.Colors.borderHairline.color
    /** The few places that need an edge. **Not buttons, fields or pills.** */
    val margin get() = SwiftlyTokens.Colors.borderEdge.color
    /** The surface of a selected or playing row. */
    val selected get() = SwiftlyTokens.Colors.surfaceSelected.color

    /**
     * **Carries state: never rank, never a surface, never a mere label.**
     * Progress, selection, Direct Play proof.
     */
    val accent: Color get() = tones.value.main
    /** The accent lightened: **only the selected filter chip while focused on TV.** */
    val accentLight: Color get() = tones.value.light
    /** The surface under accent text (badges use 15 %; this is that tone computed out). */
    val accentQuiet: Color get() = tones.value.quiet
    /** Text on an accent surface. */
    val onAccent: Color get() = tones.value.on

    /** Something is waiting for someone. An orange or red look turns it amber (see `LookAccent.warning`). */
    val warning: Color get() = tones.value.warning

    /**
     * **The accent's tones as state**, so a look change redraws everything that reads them. Only
     * the phone activity ever sets them (`applyTones`); everything else keeps today's turquoise.
     */
    class Tones(val main: Color, val light: Color, val quiet: Color, val on: Color,
                val warning: Color = Color(0xFFE8833A))

    private val tones = androidx.compose.runtime.mutableStateOf(
        Tones(Color(0xFF50D5DA), Color(0xFF7AE6EA), Color(0xFF113435), Color(0xFF061212)))
    fun applyTones(value: Tones) { tones.value = value }

    /** Something went wrong: **not the same as "waiting".** Carries no text on `erhoeht` (4.23). */
    val error get() = SwiftlyTokens.Colors.stateError.color

    /**
     * **The eight tones of the profile glyphs**: eight hues 45 degrees apart, the first is the
     * accent's, all with the same lightness and saturation (OKLCH L 0.52 / C 0.105 top, L 0.36 /
     * C 0.085 bottom). The color is computed from the name, so the same person always gets the
     * same one. They say nothing about state, they only tell people apart.
     */
    val profileAudio: List<Pair<Color, Color>> = listOf(
        Color(0xFF007A7F) to Color(0xFF004A4E),
        Color(0xFF286EA1) to Color(0xFF054166),
        Color(0xFF675EA1) to Color(0xFF3C3467),
        Color(0xFF8D5082) to Color(0xFF572A50),
        Color(0xFF9C4D51) to Color(0xFF62282B),
        Color(0xFF925A1B) to Color(0xFF5B3100),
        Color(0xFF6E6D14) to Color(0xFF414000),
        Color(0xFF2E7A4C) to Color(0xFF0A4A27),
    )

    /**
     * The tone of a profile glyph, from the name (`ProfileCharacter.reason`): the same number as on Apple
     * (31 times the sum so far plus the code point, modulo 1,000,003), so the same person has the same
     * colour on every device.
     */
    fun profileBrush(name: String): androidx.compose.ui.graphics.Brush {
        var digit = 0
        name.codePoints().forEach { digit = (digit * 31 + it) % 1_000_003 }
        val (top, bottom) = profileAudio[digit % profileAudio.size]
        return androidx.compose.ui.graphics.Brush.linearGradient(listOf(top, bottom))
    }

    // MARK: Corners (Style.swift)
    //
    // Nested: outer = inner + padding. **No shadows, no drawn borders**: a surface says "you can
    // press here", a border would say it a second time.
    //
    // Compose rounds like Apple's `.circular`; Apple's `.continuous` starts flatter and runs out
    // longer. At 8 to 16 dp the difference is barely at the threshold of perception and would need
    // a custom `Shape` (own Bezier math in every component). Deliberately not done.

    /** Button, poster, tile: under 48 dp height. */
    val corner get() = if (tvMode) 10.dp else SwiftlyCorner.control.dp
    val cornerTile get() = if (tvMode) 10.dp else SwiftlyTokens.Radius.tile.dp
    /** Search and input field. */
    val cornerField get() = if (tvMode) 10.dp else SwiftlyTokens.Radius.field.dp   // token radius.field (22)
    /** Under 34 dp height: season field, badges. */
    val cornerSmall get() = if (tvMode) 8.dp else SwiftlyTokens.Radius.small.dp
    /** Settings card, group. */
    val cornerCard get() = if (tvMode) 16.dp else SwiftlyCorner.card.dp
    /** Own surface, panel, info box. */
    val cornerArea get() = if (tvMode) 16.dp else SwiftlyCorner.area.dp
    /** Sheet from below: top corners only. */
    val cornerSheet get() = if (tvMode) 28.dp else SwiftlyTokens.Radius.sheet.dp
    /** The primary button on a detail page (the continue / play button). */
    val cornerButton get() = if (tvMode) 10.dp else SwiftlyTokens.Radius.button.dp
    /** Height of the thin progress line inside the primary button. */
    val buttonProgressHeight get() = SwiftlyTokens.Size.buttonProgress.dp
    /** Height of the primary button. */
    val primaryHeight get() = if (tvMode) 48.dp else SwiftlyTokens.Size.primaryHeight.dp

    // MARK: Space (Style.swift, "Maße — iPhone")

    /** The page margin, and thus the most common spacing in the app. */
    val edgeSpacing get() = if (tvMode) 18.dp else if (windowWide.value) edgePageWide else SwiftlyTokens.Spacing.page.dp
    /** The phone's own page margin, whatever the window's width. */
    val edgeNarrow get() = if (tvMode) 18.dp else SwiftlyTokens.Spacing.page.dp
    /** Whether the window is in the wide layout; set once by the root (the same switch as `LocalWide`). */
    val windowWide = androidx.compose.runtime.mutableStateOf(false)
    /** The page margin in the wide layout (tablet, unfolded foldable): the top row's own edge, so headings start on the way back's line. */
    val edgePageWide = de.paulherter.swiftly.design.parts.SwiftlyTopRow.edge
    val tileSpacing = 12.dp
    /** Row to row on the home page: the iPhone's `railsSpacing` is the token `space.rail-gap` (36); Android TV keeps its own 40. */
    val railsSpacing get() = if (tvMode) 40.dp else SwiftlyTokens.Spacing.railGap.dp
    /** Row spacing in the grid: library, watchlist, genre, search. */
    val gridRow = 32.dp
    val headerTop get() = if (tvMode) 28.dp else SwiftlyTokens.Spacing.headerTop.dp
    val tileWidth = 116.dp
    val tileHeight = 174.dp
    val heroHeightValue = 350.dp
    val heroHeightWide = 420.dp
    /** The tab bar without the system inset below it (iOS `Theme.stripHeight`). */
    val stripHeight = de.paulherter.swiftly.design.parts.SwiftlyTabBarStripHeight
    /** 30 pill height + 14 spacing: how far the value row collapses when scrolling. */
    val valueRailsDistance = 44.dp
    val readWidth = SwiftlyTokens.Size.readWidth.dp
    val formWidth = 420.dp

    /** Height of every button and every input field: token `size.control-height` (Android TV keeps 56). */
    val buttonHeight get() = if (tvMode) 56.dp else SwiftlyTokens.Size.controlHeight.dp
    /** A list row (`rowHeight`). */
    val rowHeight = SwiftlyTokens.Size.rowHeight.dp
    /** One side margin per sheet (`sheetInset`). */
    val sheetInset = SwiftlyTokens.Spacing.sheetInset.dp
    /** Space above a settings group (`groupTop`) and between cards (`cardGap`). */
    val groupTop get() = if (tvMode) 48.dp else SwiftlyTokens.Spacing.groupTop.dp
    val cardGap = SwiftlyTokens.Spacing.cardGap.dp
    // Round 2 system sizes (`Theme` in Sources/Shared/Style.swift).
    /** Icon column, title size, symbol size and vertical padding of a list row. */
    val rowIconWidth = 26.dp
    val rowTitleSize = 17.sp
    val rowSymbolSize = 20.dp
    val rowPadV get() = if (tvMode) 10.dp else SwiftlyTokens.Spacing.rowPadV.dp
    /** Left and right padding of a settings row. */
    val rowPadH get() = SwiftlyTokens.Spacing.rowPadH.dp
    /** Pulls the first settings group up under the subpage title (`firstGroupTrim`). */
    val firstGroupTrim = 20.dp
    /**
     * Where the way back stands on every page (iOS `Theme.backInset`): the 44 dp target 2 dp past the page margin, so its glass
     * circle sits on the margin, as on the film and series pages. Trailing buttons of a pushed header (the place sheet's X) mirror it.
     */
    val backInset get() = if (tvMode) 2.dp else edgeSpacing -
        ((SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass) / 2).dp
    /** Action symbol (heart, bookmark, profile mark) and the gaps in the detail header. */
    val actionSymbol = 22.dp
    val actionGap = 16.dp
    val blockGap = 20.dp
    /** Landscape row tile on Start. */
    val heroRowWidth = SwiftlyTokens.Size.landscapeWidth.dp
    val heroRowHeight = SwiftlyTokens.Size.landscapeHeight.dp
    /** Cast circle. */
    val castSize = 88.dp
    val castWidth = 88.dp
    /** Episode thumbnail, and while it is the ongoing one. */
    val episodeWidth = 148.dp
    val episodeWidthOngoing = 168.dp
    val episodeHeight = 83.dp
    /** Highest a sheet's list grows before it scrolls. */
    val sheetListMax = 420.dp

    /** Height of value pill and choice chip (as minimum height). */
    val pillsHeight get() = if (tvMode) 30.dp else SwiftlyTokens.Size.chipHeight.dp
    /** Hit area of a quiet button. */
    val stillHeight = 44.dp

    /** Target width of a grid tile: `tileTarget(wide: false)`. */
    const val tileTarget = 104f

    /** `Theme.railsWidth(wide:)`: a poster in a home row; wide it is the library grid's poster size. */
    fun railsWidth(wide: Boolean) = if (wide) 172.dp else tileWidth

    /** `Theme.rand(wide:)`: 18 narrow, 28 wide. */
    fun margin(wide: Boolean) = if (wide) edgePageWide else edgeNarrow

    /** Target width of a grid tile in the wide layout: `tileTarget(wide: true)`. */
    const val tileTargetWide = 160f

    /**
     * `Theme.columns(usableNow:wide:)`: tiles stretch, every phone ends up with three; wide, a window next to its sidebar that would
     * fit only two columns takes three when each stays at least 140 dp.
     */
    fun columns(usableNow: Float, wide: Boolean = false): Int {
        val fit = maxOf(2, ((usableNow + 12f) / ((if (wide) tileTargetWide else tileTarget) + 12f)).toInt())
        return if (wide && fit < 3 && (usableNow - 24f) / 3f >= 140f) 3 else fit
    }

    // MARK: Type (Style.swift, "Schrift — iPhone")
    //
    // **Ten levels, nine sizes, three weights.** Regular, Medium, Semibold, plus Bold exactly once
    // on the page title. There is no `.light` or `.heavy`, without exception.
    //
    // **Tracking belongs to the level, not to the place of use**; each value is the em value times
    // the point size. In Compose `letterSpacing` in `sp` is the same measure as SwiftUI's `tracking`
    // in points.
    //
    // **Only uppercase text is tracked**: the tile badge carries "3 offen", ordinary words, and does
    // not take its level's tracking.

    /** Phone text style from a `type` token (size, weight, tracking); Android TV keeps its own style. */
    private fun role(tvStyle: TextStyle, size: Float, weight: Int, tracking: Float) =
        if (tvMode) tvStyle
        else TextStyle(fontFamily = AppFont, fontSize = size.sp, fontWeight = FontWeight(weight), letterSpacing = tracking.sp)
    private fun tv(size: Int, weight: FontWeight, tracking: Float = 0f) =
        TextStyle(fontFamily = AppFont, fontSize = size.sp, fontWeight = weight, letterSpacing = tracking.sp)

    /** Token `title.large`: the title of a root page, also over a hero image. */
    val titleLarge get() = role(tv(34, FontWeight.Bold, -0.7f), DesignTokens.Touch.TEXT_TITLE_LARGE_SIZE,
        DesignTokens.Touch.TEXT_TITLE_LARGE_WEIGHT, DesignTokens.Touch.TEXT_TITLE_LARGE_TRACKING)
    /** Same level. `title` and `titleLarge` are the same value on iPhone. */
    val title get() = titleLarge
    /** Token `title.subpage`: a subpage, i.e. one with a way back. */
    val subpageTitle get() = role(tv(28, FontWeight.Bold, -0.4f), DesignTokens.Touch.TEXT_TITLE_SUBPAGE_SIZE,
        DesignTokens.Touch.TEXT_TITLE_SUBPAGE_WEIGHT, DesignTokens.Touch.TEXT_TITLE_SUBPAGE_TRACKING)
    /** Token `heading.section`: rail title on Start, group title, sheet heading. */
    val section get() = role(tv(22, FontWeight.Bold, -0.484f), DesignTokens.Touch.TEXT_HEADING_SECTION_SIZE,
        DesignTokens.Touch.TEXT_HEADING_SECTION_WEIGHT, DesignTokens.Touch.TEXT_HEADING_SECTION_TRACKING)
    /** Token `heading.rail`: row heading, group title, header of an empty state. */
    val rail get() = role(tv(20, FontWeight.SemiBold, -0.24f), DesignTokens.Touch.TEXT_HEADING_RAIL_SIZE,
        DesignTokens.Touch.TEXT_HEADING_RAIL_WEIGHT, DesignTokens.Touch.TEXT_HEADING_RAIL_TRACKING)
    /** Token `heading.category`: sheet row, detail bar, main button. */
    val categoryLarge get() = role(tv(17, FontWeight.SemiBold, -0.136f), DesignTokens.Touch.TEXT_HEADING_CATEGORY_SIZE,
        DesignTokens.Touch.TEXT_HEADING_CATEGORY_WEIGHT, DesignTokens.Touch.TEXT_HEADING_CATEGORY_TRACKING)
    /** Token `label.row-title`: the list row. */
    val listTitle get() = role(tv(15, FontWeight.SemiBold), DesignTokens.Touch.TEXT_LABEL_ROW_TITLE_SIZE,
        DesignTokens.Touch.TEXT_LABEL_ROW_TITLE_WEIGHT, DesignTokens.Touch.TEXT_LABEL_ROW_TITLE_TRACKING)
    /** Token `body.default`: body text. */
    val body get() = role(tv(15, FontWeight.Normal), DesignTokens.Touch.TEXT_BODY_DEFAULT_SIZE,
        DesignTokens.Touch.TEXT_BODY_DEFAULT_WEIGHT, DesignTokens.Touch.TEXT_BODY_DEFAULT_TRACKING)
    /** Token `label.button`: secondary and quiet button. */
    val buttonText get() = role(tv(15, FontWeight.SemiBold), DesignTokens.Touch.TEXT_LABEL_BUTTON_SIZE,
        DesignTokens.Touch.TEXT_LABEL_BUTTON_WEIGHT, DesignTokens.Touch.TEXT_LABEL_BUTTON_TRACKING)
    /** Token `label.tile`: title under a poster, value pill, count badge, choice chip. */
    val tile get() = role(tv(13, FontWeight.Medium), DesignTokens.Touch.TEXT_LABEL_TILE_SIZE,
        DesignTokens.Touch.TEXT_LABEL_TILE_WEIGHT, DesignTokens.Touch.TEXT_LABEL_TILE_TRACKING)
    /** Token `caption.default`: the hint line under a group (iOS `LoadSheet.hint`, 13 regular). */
    val caption get() = role(tv(13, FontWeight.Normal), DesignTokens.Touch.TEXT_CAPTION_DEFAULT_SIZE,
        DesignTokens.Touch.TEXT_CAPTION_DEFAULT_WEIGHT, DesignTokens.Touch.TEXT_CAPTION_DEFAULT_TRACKING)
    /** 13 Semibold: the chevron at the right of a row (no token of its own). */
    val angle = TextStyle(fontFamily = AppFont, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    /** Token `caption.default`: the quiet second line (a role under a name, a date, a count). Android TV keeps its 12. */
    val small get() = role(tv(12, FontWeight.Normal), DesignTokens.Touch.TEXT_CAPTION_DEFAULT_SIZE,
        DesignTokens.Touch.TEXT_CAPTION_DEFAULT_WEIGHT, DesignTokens.Touch.TEXT_CAPTION_DEFAULT_TRACKING)
    /** Token `caption.small` (iOS `.growing(12)`): the note under a card and the second line of a management or server row. */
    val footnote get() = role(tv(12, FontWeight.Normal), DesignTokens.Touch.TEXT_CAPTION_SMALL_SIZE,
        DesignTokens.Touch.TEXT_CAPTION_SMALL_WEIGHT, DesignTokens.Touch.TEXT_CAPTION_SMALL_TRACKING)
    /** Token `overline.group`: group title in uppercase. */
    val group get() = role(tv(11, FontWeight.SemiBold, 1.54f), DesignTokens.Touch.TEXT_OVERLINE_GROUP_SIZE,
        DesignTokens.Touch.TEXT_OVERLINE_GROUP_WEIGHT, DesignTokens.Touch.TEXT_OVERLINE_GROUP_TRACKING)
    /** Token `overline.badge`: badge and tile badge. */
    val badge get() = role(tv(10, FontWeight.SemiBold, 1.0f), DesignTokens.Touch.TEXT_OVERLINE_BADGE_SIZE,
        DesignTokens.Touch.TEXT_OVERLINE_BADGE_WEIGHT, DesignTokens.Touch.TEXT_OVERLINE_BADGE_TRACKING)

    // MARK: Glyphs
    //
    // Control glyphs are as large as the text next to them: 17 in a 20-wide column in a row, 17 in
    // a field, 20 in the nav bar.
    val characterColumn = 20.dp
}
