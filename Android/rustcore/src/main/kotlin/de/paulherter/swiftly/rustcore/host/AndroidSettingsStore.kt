package de.paulherter.swiftly.rustcore.host

import de.paulherter.swiftly.rustcore.SettingValue
import de.paulherter.swiftly.rustcore.SettingsStore
import org.json.JSONArray
import org.json.JSONObject

/**
 * The core's typed `SettingsStore` over the old Android preferences.
 *
 * **Old preferences hold every setting as a string** (`Store.remember(key, String)` in the file `swiftly`): booleans
 * as `"1"`/`"0"`, numbers in decimal, lists as a JSON array, maps as a JSON object, `Data` (the subtitle look, the
 * library rails) as the UTF-8 text of the JSON the old app wrote. The value stays a string on disk, so an old and a
 * new build read each other's values. The type comes from [TYPES], key by key (the names and types of
 * `crates/swiftly-settings/src/keys.rs`; a unit test compares both). A value that does not parse as its type reads as
 * absent, so the core falls back to its default, exactly as the old `bool(k, default)` helpers did.
 *
 * One difference between the Android names and the core's keys is bridged here: `gesehenVonServer` (a list) is
 * assembled from the per-server flags `gesehenVonPlugin|<server>` = `"1"`. Every other key is stored under the core's
 * name; the old name `gesehenVon` of "Gesehen von" is moved to `gesehenVonAn` once ([migrate]).
 */
class AndroidSettingsStore(
    private val prefs: StringPrefs,
    /** Told after every write, like `Store.onChange` (the settings sync watches the synced keys through it). */
    private val onChange: ((String) -> Unit)? = null,
) : SettingsStore {

    init { migrate(prefs) }

    enum class Kind { BOOL, INT, DOUBLE, TEXT, DATA, LIST, MAP }

    override fun get(key: String): SettingValue? {
        if (key == SERVER_LIST_KEY) return serversWithPlugin()?.let { SettingValue.Items(it) }
        val raw = prefs.get(disk(key)) ?: return null
        return decode(kindOf(key), raw)
    }

    override fun set(key: String, value: SettingValue) {
        if (key == SERVER_LIST_KEY) {
            val want = (value as? SettingValue.Items)?.value.orEmpty().toSet()
            serverFlagKeys().forEach { k -> if (prefs.get(k) == "1" && k.removePrefix(PLUGIN_PREFIX) !in want) prefs.remove(k) }
            want.forEach { prefs.put(PLUGIN_PREFIX + it, "1") }
        } else {
            prefs.put(disk(key), encode(value))
        }
        onChange?.invoke(key)
    }

    override fun remove(key: String) {
        if (key == SERVER_LIST_KEY) serverFlagKeys().forEach { prefs.remove(it) } else prefs.remove(disk(key))
        onChange?.invoke(key)
    }

    override fun keys(): List<String> {
        val held = prefs.keys()
        val out = LinkedHashSet<String>()
        for (k in held) {
            val core = core(k)
            if (known(core)) out += core
        }
        if (serverFlagKeys().any { prefs.get(it) == "1" }) out += SERVER_LIST_KEY
        return out.toList()
    }

    // ---- names ----------------------------------------------------------------------------------------------------

    private fun disk(key: String) = key
    private fun core(key: String) = key

    /** The type of a key: the table, a family (`sortierung.<x>`, `filter.<x>`), or a per-server key (`<base>|<server>`). */
    private fun kindOf(key: String): Kind {
        TYPES[key]?.let { return it }
        if (key.startsWith("sortierung.") || key.startsWith("filter.")) return Kind.TEXT
        val base = key.substringBefore('|')
        TYPES[base]?.let { return it }
        // The value of a profile that is not in front (`<name>Parked|...`) or the one from before the update (`<name>Kept...`).
        for (end in KEPT_ELSEWHERE) if (base.endsWith(end)) TYPES[base.removeSuffix(end)]?.let { return it }
        return Kind.TEXT
    }

    private fun known(key: String) =
        key in TYPES || key.startsWith("sortierung.") || key.startsWith("filter.") ||
            (key.contains('|') && key.substringBefore('|') in TYPES && key.substringBefore('|') != "gesehenVonPlugin")

    private fun serverFlagKeys() = prefs.keys().filter { it.startsWith(PLUGIN_PREFIX) }
    private fun serversWithPlugin(): List<String>? =
        serverFlagKeys().filter { prefs.get(it) == "1" }.map { it.removePrefix(PLUGIN_PREFIX) }.sorted().takeIf { it.isNotEmpty() }

    // ---- values ---------------------------------------------------------------------------------------------------

    private fun decode(kind: Kind, raw: String): SettingValue? = when (kind) {
        Kind.BOOL -> when (raw) { "1", "true" -> SettingValue.Bool(true); "0", "false" -> SettingValue.Bool(false); else -> null }
        Kind.INT -> raw.trim().toLongOrNull()?.let { SettingValue.Int(it) }
            ?: raw.trim().toDoubleOrNull()?.takeIf { it % 1.0 == 0.0 }?.let { SettingValue.Int(it.toLong()) }
        Kind.DOUBLE -> raw.trim().toDoubleOrNull()?.takeIf { it.isFinite() }?.let { SettingValue.Double(it) }
        Kind.TEXT -> SettingValue.Text(raw)
        Kind.DATA -> SettingValue.Data(if (raw.startsWith(B64)) java.util.Base64.getDecoder().decode(raw.removePrefix(B64)) else raw.toByteArray(Charsets.UTF_8))
        Kind.LIST -> runCatching { JSONArray(raw).let { j -> SettingValue.Items((0 until j.length()).map { j.getString(it) }) } }.getOrNull()
        Kind.MAP -> runCatching {
            val o = JSONObject(raw)
            SettingValue.Pairs(o.keys().asSequence().associateWith { o.getString(it) })
        }.getOrNull()
    }

    private fun encode(value: SettingValue): String = when (value) {
        is SettingValue.Bool -> if (value.value) "1" else "0"
        is SettingValue.Int -> value.value.toString()
        is SettingValue.Double -> value.value.let { if (it % 1.0 == 0.0 && kotlin.math.abs(it) < 1e15) it.toLong().toString() + ".0" else it.toString() }
        is SettingValue.Text -> value.value
        is SettingValue.Data -> runCatching {
            // JSON written by either app stays readable text; arbitrary bytes get a marker.
            Charsets.UTF_8.newDecoder().decode(java.nio.ByteBuffer.wrap(value.value)).toString().takeIf { !it.startsWith(B64) }
        }.getOrNull() ?: (B64 + java.util.Base64.getEncoder().encodeToString(value.value))
        is SettingValue.Items -> JSONArray(value.value).toString()
        is SettingValue.Pairs -> JSONObject(value.value as Map<*, *>).toString()
    }

    companion object {
        /** The old Android name of `gesehenVonAn`; only [migrate] knows it. */
        private const val OLD_WATCHERS = "gesehenVon"

        private const val DISMISSED = "seerrArrivalDismissed"

        /**
         * Once: a value stored under the old name moves to the core's key (a value already there wins), and the closed arrival cards
         * of every profile, written as `70,71` up to 1.2.0-beta.8, become the list the core reads and syncs (F-418). Idempotent.
         */
        fun migrate(prefs: StringPrefs) {
            for (key in prefs.keys()) if (key.startsWith(DISMISSED)) prefs.get(key)?.let { raw ->
                if (raw.isNotEmpty() && raw.all { it.isDigit() || it == ',' })
                    prefs.put(key, JSONArray(raw.split(',').filter { it.isNotEmpty() }).toString())
            }
            val old = prefs.get(OLD_WATCHERS) ?: return
            if (prefs.get("gesehenVonAn") == null) prefs.put("gesehenVonAn", old)
            prefs.remove(OLD_WATCHERS)
        }

        private val KEPT_ELSEWHERE = listOf("Parked", "Kept")
        private const val B64 = "\u0000b64:"
        private const val PLUGIN_PREFIX = "gesehenVonPlugin|"
        private const val SERVER_LIST_KEY = "gesehenVonServer"

        /** Name and type of every key of `swiftly-settings/src/keys.rs` (generated from it, compared by a unit test). */
        val TYPES: Map<String, Kind> = mapOf(
        "technikschild" to Kind.BOOL,
        "technikschildMessen" to Kind.BOOL,
        "introAbspannAuto" to Kind.BOOL,
        "naechsteKnopfAus" to Kind.BOOL,
        "endzeitImPlayer" to Kind.BOOL,
        "bildfuellend" to Kind.BOOL,
        "bildformat" to Kind.TEXT,
        "querformatFest" to Kind.BOOL,
        "zurueckSek" to Kind.INT,
        "vorSek" to Kind.INT,
        "playerLautstaerke" to Kind.DOUBLE,
        "playerLautstaerkeDavor" to Kind.DOUBLE,
        "immerDirectPlay" to Kind.BOOL,
        "bitratenGrenze" to Kind.INT,
        "bitratenGrenzeMobil" to Kind.INT,
        "bildrateAnpassen" to Kind.BOOL,
        "startmessung" to Kind.BOOL,
        "utAussehen" to Kind.DATA,
        "utAuto" to Kind.BOOL,
        "utAutoNachgezogen" to Kind.BOOL,
        "utAutoAusFuer" to Kind.LIST,
        "tonSprache" to Kind.TEXT,
        "utSprache" to Kind.TEXT,
        "naechsteAuto" to Kind.BOOL,
        "utJeTitel" to Kind.MAP,
        "tonJeTitel" to Kind.MAP,
        "pufferstufe" to Kind.TEXT,
        "titelAlsLogo" to Kind.BOOL,
        "fortschritt" to Kind.BOOL,
        "merklisteAn" to Kind.BOOL,
        "alphabetAn" to Kind.BOOL,
        "gesehenVonAn" to Kind.BOOL,
        "gesehenVonServer" to Kind.LIST,
        "neuGetrennt" to Kind.BOOL,
        "naechsteWiederschauen" to Kind.BOOL,
        "naechsteMaxTage" to Kind.INT,
        "bibliothekenAus" to Kind.LIST,
        "anfragenAn" to Kind.BOOL,
        "seerrModus" to Kind.TEXT,
        "seerrRequestsRail" to Kind.BOOL,
        "seerrArrivalExpanded" to Kind.BOOL,
        "gattung.merkliste" to Kind.TEXT,
        "whatsnew.lastSeen" to Kind.TEXT,
        "look.selection" to Kind.DATA,
        "look.owned" to Kind.LIST,
        "look.gift.offered" to Kind.LIST,
        "look.effects" to Kind.BOOL,
        "look.debug.season" to Kind.BOOL,
        "support.status" to Kind.DATA,
        "support.usage" to Kind.DATA,
        "support.promptHistory" to Kind.DATA,
        "support.plan" to Kind.TEXT,
        "support.key" to Kind.TEXT,
        "support.keyChecked" to Kind.TEXT,
        "support.preview.profileIntroShown" to Kind.BOOL,
        "support.debug.simulatePurchases" to Kind.BOOL,
        "seerrArrivalHint" to Kind.BOOL,
        "seerrArrivalDismissed" to Kind.LIST,
        "seerrServer" to Kind.DATA,
        "seerrModus" to Kind.TEXT,
        "leereSerienAusblenden" to Kind.BOOL,
        "loeschenSperren" to Kind.BOOL,
        "fehlendeFolgenAn" to Kind.BOOL,
        "weiterschauenEineReihe" to Kind.BOOL,
        "folgenbildInListen" to Kind.BOOL,
        "sammlungenQuer" to Kind.BOOL,
        "startReihen" to Kind.LIST,
        "startReihenfolge" to Kind.LIST,
        "startAus" to Kind.LIST,
        "startGenres" to Kind.LIST,
        "genreChips" to Kind.BOOL,
        "startBibliotheken" to Kind.DATA,
        "letzteSuchen" to Kind.TEXT,
        "askProfileAtLaunch" to Kind.BOOL,
        "serverNamenCache" to Kind.MAP,
        "gattung.merkliste" to Kind.TEXT,
        "downloadsAn" to Kind.BOOL,
        "nurUeberWLAN" to Kind.BOOL,
        "naechsteFolgeLaden" to Kind.BOOL,
        "einstellungenSync" to Kind.BOOL,
        "einstellungenSyncZeit" to Kind.DOUBLE,
        "einstellungenSyncKonto" to Kind.TEXT,
        "einstellungenSyncServer" to Kind.DOUBLE,
        "einstellungenSyncAbgeglichen" to Kind.DOUBLE,
        "letzterServer" to Kind.DATA,
        "nachmeldungen" to Kind.DATA,
        "unsichereServer" to Kind.TEXT,
        "discordAnzeigen" to Kind.BOOL,
        "discordHinweisGezeigt" to Kind.BOOL,
        "bewertungFassung" to Kind.TEXT,
        "bewertungFertig" to Kind.INT,
        "whatsnew.lastSeen" to Kind.TEXT,
        "look.selection" to Kind.DATA,
        "look.owned" to Kind.LIST,
        "look.gift.offered" to Kind.LIST,
        "look.effects" to Kind.BOOL,
        "look.debug.season" to Kind.BOOL,
        "support.status" to Kind.DATA,
        "support.usage" to Kind.DATA,
        "support.promptHistory" to Kind.DATA,
        "support.plan" to Kind.TEXT,
        "support.key" to Kind.TEXT,
        "support.keyChecked" to Kind.TEXT,
        "support.preview.profileIntroShown" to Kind.BOOL,
        "support.debug.simulatePurchases" to Kind.BOOL,
        "liveLetzterSender" to Kind.TEXT,
        "liveOffenerStream" to Kind.TEXT,
        "liveFavoritenLokal" to Kind.LIST,
        "liveVersteckt" to Kind.LIST,
        "liveFavoritenZuerst" to Kind.BOOL,
        "liveStart" to Kind.TEXT,
        "liveAktiv" to Kind.BOOL,
        "startLive" to Kind.BOOL,
        "liveGruppe" to Kind.TEXT,
        "liveMinZellenMinuten" to Kind.INT,
        "liveSortierung" to Kind.TEXT,
        // Desktop and music keys of the registry: Android only stores them, so the core reads every key it knows.
        "oberflaecheGroesse" to Kind.INT,
        "seitenleisteBibliotheken" to Kind.LIST,
        "droppedneedleServer" to Kind.DATA,
        "appearance.cover_tint" to Kind.BOOL,
        "offline.wifi_only" to Kind.BOOL,
        "playback.crossfade_s" to Kind.INT,
        "playback.eq_custom" to Kind.TEXT,
        "playback.eq_preset" to Kind.TEXT,
        "playback.loudness_levelling" to Kind.BOOL,
        "playback.lyrics" to Kind.BOOL,
        "playback.lyrics_online" to Kind.BOOL,
        "playback.scrobble" to Kind.BOOL,
        "quality.cellular_kbps" to Kind.INT,
        "quality.wifi_kbps" to Kind.INT,
        "smart.budget_gb" to Kind.INT,
        "smart.favourites" to Kind.BOOL,
        "smart.frequent" to Kind.BOOL,
        "smart.new" to Kind.BOOL,
        "smart.recent" to Kind.BOOL,
        )
    }
}
