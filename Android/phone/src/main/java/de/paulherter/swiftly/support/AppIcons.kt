package de.paulherter.swiftly.support

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import de.paulherter.swiftly.R

/**
 * **App icons on the phone, only with the looks**: one `activity-alias` per icon in the manifest, all pointing
 * at `MainActivity`; exactly one carries the launcher entry at a time. Switching enables the new
 * alias first and only then disables the others, so the app is never without an icon.
 *
 * The alias names are strings in the manifest (`.icon.Standard`, `.icon.LookNeonNight` …).
 * `Werkzeuge/manifest-classes-check.py` checks that every alias points at a class in the DEX.
 *
 * TV has no alternate icons (the banner stays), as on tvOS.
 */
object AppIcons {
    /** An alias and its tile picture in the app. */
    data class Icon(val name: String, val tile: Int)

    /** The standard icon; the others are the looks' (`looks`). */
    val all = listOf(Icon("Standard", R.drawable.look_tile_original))

    /** One icon per look (`tools/look-icons.py`), as `activity-alias` `.icon.Look<Name>`. */
    val looks = listOf(
        Icon("LookHalloween", R.drawable.look_tile_halloween),
        Icon("LookWinter", R.drawable.look_tile_winter),
        Icon("LookNeonNight", R.drawable.look_tile_neonnight),
        Icon("LookGold", R.drawable.look_tile_gold),
        Icon("LookSilver", R.drawable.look_tile_silver),
        Icon("LookAurora", R.drawable.look_tile_aurora),
        Icon("LookSunset", R.drawable.look_tile_sunset),
        Icon("LookIce", R.drawable.look_tile_ice),
        Icon("LookEmber", R.drawable.look_tile_ember),
        Icon("LookEmerald", R.drawable.look_tile_emerald),
    )

    /** Every alias there is. */
    private val universe get() = all + looks

    /** The icon of a look alias; the standard icon for none. */
    fun forAlias(alias: String?): Icon = universe.firstOrNull { it.name == alias } ?: all.first()

    private fun component(context: Context, name: String) =
        ComponentName(context.packageName, "de.paulherter.swiftly.icon.$name")

    /** The icon whose alias is enabled now; Standard when none is (fresh install: the manifest default). */
    fun current(context: Context): String {
        val pm = context.packageManager
        return universe.firstOrNull { icon ->
            when (runCatching { pm.getComponentEnabledSetting(component(context, icon.name)) }.getOrNull()) {
                PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
                PackageManager.COMPONENT_ENABLED_STATE_DEFAULT -> icon.name == "Standard"
                else -> false
            }
        }?.name ?: "Standard"
    }

    /** Switch to `name`. The launcher may take a moment to show the new icon. */
    fun set(context: Context, name: String) {
        if (universe.none { it.name == name } || current(context) == name) return
        val pm = context.packageManager
        runCatching {
            pm.setComponentEnabledSetting(component(context, name),
                if (name == "Standard") PackageManager.COMPONENT_ENABLED_STATE_DEFAULT else PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
                PackageManager.DONT_KILL_APP)
            universe.filter { it.name != name }.forEach { other ->
                pm.setComponentEnabledSetting(component(context, other.name),
                    if (other.name == "Standard") PackageManager.COMPONENT_ENABLED_STATE_DISABLED else PackageManager.COMPONENT_ENABLED_STATE_DEFAULT,
                    PackageManager.DONT_KILL_APP)
            }
            Support.log("App-Icon: $name")
        }.onFailure { Support.log("App-Icon fehlgeschlagen: $it") }
    }
}
