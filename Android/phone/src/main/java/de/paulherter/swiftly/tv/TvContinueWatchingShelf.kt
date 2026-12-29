package de.paulherter.swiftly.tv

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import androidx.tvprovider.media.tv.TvContractCompat
import androidx.tvprovider.media.tv.WatchNextProgram
import de.paulherter.swiftly.HeldPicture
import de.paulherter.swiftly.Rail
import de.paulherter.swiftly.Tile
import de.paulherter.swiftly.ownHeadersFields
import de.paulherter.swiftly.rustcore.host.RedirectWay
import java.io.File
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.atomic.AtomicInteger

/**
 * Android counterpart to Top Shelf on tvOS (`shelfWrite()` in `HomeView.swift` and the
 * `ShelfProvider.swift` extension). There the app writes eight entries each for the three rows
 * "Continue watching", "Next episode" and "Recently added" to a shared file on every home load;
 * an extension reads it when the home screen fills.
 * **Android TV has no extension and no app-group folder.** Instead there is a system provider,
 * `TvContractCompat.WatchNextPrograms`, which each app writes to directly. This file therefore
 * does what two files do on Apple: on every home load (`TvStart.kt`) it puts the same three rows
 * into the same system row "Continue watching" on the TV home screen, eight entries per row, in the
 * same order. `Rail.key` tells them apart: the raw, untranslated name from
 * `StartRail.railsTitle` (`StartRails.swift`), the same in every language.
 * **Checked on Android 14 / Google TV:** Watch Next stays open to every app without special
 * permission. The "Channels" route (`TvContractCompat.Channels` / `PreviewPrograms`, an own channel
 * row below Watch Next) now requires the system permission `WRITE_EPG_DATA`, which third-party apps
 * no longer get. Hence Watch Next only, no own channel.
 * **The home screen never gets an address of the server.** Such an address opens only with the sign-in (Plex) or with the server's own
 * headers, and the row belongs to another app. The app fetches the pictures itself; the entries name the files ([TvRowPictures]).
 * Errors here must never disturb the app: the callers run it in `runCatching` and off the main thread. Only [turn] and [forget] are
 * quick and belong on the main thread.
 */
internal class TvContinueWatchingShelf(private val context: Context, private val fetch: (address: String, into: File) -> Boolean = ::tvPictureFetch) {
    /** Whose rows a load brings, taken before it asks: after [forget] an answer that was under way counts no longer. */
    class Turn(val epoch: Int, val owner: String)

    private val epoch = AtomicInteger()
    @Volatile private var closed = false
    /** Entries and files still have to go; whoever touches the row next does it first. */
    @Volatile private var pending = false
    private val asked = AtomicInteger()
    /** One update at a time, with its downloads. [forget] and [settle] never wait for it. */
    private val updates = Any()
    /** Entries, files and [kept] change only under this; never held during a download. */
    private val rows = Any()
    private val kept by lazy { context.getSharedPreferences("tvRow", Context.MODE_PRIVATE) }
    private val folder get() = TvRowPictures.folder(context)

    /** `null` while an account is being signed out: its session may still answer. */
    fun turn(owner: String): Turn? = if (closed) null else Turn(epoch.get(), owner)

    /** The account in front leaves. Counts at once; [settle] then deletes. [leaving]: nothing is written until the next [forget]. */
    fun forget(leaving: Boolean = false) {
        closed = leaving
        epoch.incrementAndGet()
        pending = true
    }

    fun settle() = synchronized(rows) { if (pending) wipe() }

    /**
     * At the start of the app, without the server. Entries without a noted owner go in any case: that is every entry of a version that
     * gave the home screen the server's addresses. Those of another account than the one in front go too. [owner]: empty when nobody is
     * signed in, `null` when the accounts cannot be read right now; that is not nobody, and the row stays.
     */
    fun start(owner: () -> String?) = synchronized(rows) {
        val noted = kept.getString(OWNER, null)
        if (noted == null) wipe() else owner()?.let { if (it.isEmpty() || digest(it) != noted) wipe() }
    }

    private fun wipe() {
        pending = false
        try {
            kept.edit().clear().commit()
            folder.deleteRecursively()
            context.contentResolver.delete(TvContractCompat.WatchNextPrograms.CONTENT_URI, null, null)
        } catch (e: Exception) { pending = true; throw e }
    }

    /** The row is this account's from here on; `false` when the account left meanwhile. */
    private fun take(turn: Turn): Boolean = synchronized(rows) {
        if (pending) wipe()
        if (turn.epoch != epoch.get()) return false
        if (kept.getString(OWNER, null) != digest(turn.owner)) {
            wipe()
            kept.edit().putString(NAMES, UUID.randomUUID().toString()).putString(OWNER, digest(turn.owner)).commit()
        }
        true
    }

    /** The file name for a picture: the same at every load, and without the random part in [kept] it says nothing about where it came from. */
    private fun name(address: String): String = digest(kept.getString(NAMES, null).orEmpty() + "|" + HeldPicture.memoryName(address))

    private fun digest(text: String): String =
        MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }

    /** The pictures of [addresses] that are on the device, by address. */
    private fun there(addresses: List<String>): Map<String, String> =
        addresses.associateWith(::name).filterValues { File(folder, it).isFile }

    /** Fetches [missing]; whether one came. One that does not leaves its entry as it was; the next load asks again. */
    private fun fetched(turn: Turn, missing: List<String>, current: () -> Boolean): Boolean {
        var came = 0
        var silent = 0
        for (address in missing) {
            // A server that does not answer is not asked for every single picture.
            if (!current() || silent >= 3) break
            val file = File(folder, name(address))
            folder.mkdirs()
            val new = File(folder, file.name + ".new")
            val whole = try { fetch(address, new) } catch (_: Exception) { silent++; false }
            if (synchronized(rows) { whole && turn.epoch == epoch.get() && new.renameTo(file) }) came++ else new.delete()
        }
        return came > 0
    }

    /**
     * Writes the three rows from the already loaded home rows into the Watch Next shelf.
     * `rails` is exactly what `TvStart.kt` holds for the home page itself: same source, no second fetch.
     * At once with the pictures that are here, since the home screen may be up next; then again with the ones that had to be fetched.
     */
    fun update(turn: Turn, rails: List<Rail>) {
        val mine = asked.incrementAndGet()
        synchronized(updates) {
            val current = { mine == asked.get() && turn.epoch == epoch.get() }
            if (!current() || !take(turn)) return
            // Same order as on the home page: Continue watching, then Next episode, then Recently added.
            // Empty rows drop out, as in `shelfWrite()`.
            val categories = listOfNotNull(
                rails.firstOrNull { it.key == KEY_CONTINUE_WATCHING }
                    ?.let { it to TvContractCompat.WatchNextPrograms.WATCH_NEXT_TYPE_CONTINUE },
                rails.firstOrNull { it.key == KEY_NEXT_EPISODE }
                    ?.let { it to TvContractCompat.WatchNextPrograms.WATCH_NEXT_TYPE_NEXT },
                rails.firstOrNull { it.key == KEY_LAST }
                    ?.let { it to TvContractCompat.WatchNextPrograms.WATCH_NEXT_TYPE_NEW })
            val addresses = categories.flatMap { (rail, _) -> rail.tiles.take(8).mapNotNull { picture(it, rail.landscape) } }.distinct()
            val put = { synchronized(rows) { if (current()) write(categories, there(addresses)) } }
            put()
            if (fetched(turn, addresses - there(addresses).keys, current)) put()
        }
    }

    private fun picture(k: Tile, landscape: Boolean): String? = if (landscape) k.landscape ?: k.poster else k.poster

    private fun write(categories: List<Pair<Rail, Int>>, pictures: Map<String, String>) {
        val resolver = context.contentResolver

        // **Do not delete and recreate existing entries**; that makes the entry vanish briefly from the
        // home screen. `internalProviderId` carries the Jellyfin id and tells what to update and what is
        // stale. The provider shows only this app's rows anyway, so a foreign Watch Next row never arrives here.
        // A title may stand in two of the rows: it has an entry for each, and each keeps its own.
        val alreadyThere = mutableMapOf<String, MutableList<Long>>()
        resolver.query(TvContractCompat.WatchNextPrograms.CONTENT_URI,
            arrayOf(TvContractCompat.WatchNextPrograms._ID,
                    TvContractCompat.WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID),
            null, null, null)?.use { c ->
            val indexId = c.getColumnIndex(TvContractCompat.WatchNextPrograms._ID)
            val providerIndex = c.getColumnIndex(TvContractCompat.WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID)
            while (c.moveToNext()) {
                val jellyfinId = c.getString(providerIndex) ?: continue
                alreadyThere.getOrPut(jellyfinId) { mutableListOf() } += c.getLong(indexId)
            }
        }

        var railsEpisode = 0
        categories.forEach { (rail, watchNextType) ->
            rail.tiles.take(8).forEach { k ->
                val values = values(k, picture(k, rail.landscape)?.let { pictures[it] }, watchNextType, railsEpisode++)
                val existingRow = alreadyThere[k.id]?.removeFirstOrNull()
                if (existingRow != null) {
                    resolver.update(withId(existingRow), values, null, null)
                } else {
                    resolver.insert(TvContractCompat.WatchNextPrograms.CONTENT_URI, values)
                }
            }
        }
        // Stale: was in the shelf before and belongs to none of the three rows now, e.g. finished or dropped off the home page.
        alreadyThere.values.flatten().forEach { row -> resolver.delete(withId(row), null, null) }
        // A file no entry names any more goes.
        val named = mutableSetOf<String>()
        resolver.query(TvContractCompat.WatchNextPrograms.CONTENT_URI,
            arrayOf(TvContractCompat.WatchNextPrograms.COLUMN_POSTER_ART_URI), null, null, null)?.use { c ->
            while (c.moveToNext()) c.getString(0)?.let { Uri.parse(it).lastPathSegment }?.let { named += it }
        } ?: return
        folder.listFiles().orEmpty().forEach { if (it.name !in named) it.delete() }
    }

    /** The same URL as in tvOS Top Shelf (`ShelfProvider.swift`: `swiftly://titel/<id>`). */
    private fun address(id: String): Uri = Uri.parse("swiftly://titel/$id")

    private fun withId(row: Long) =
        TvContractCompat.WatchNextPrograms.CONTENT_URI.buildUpon().appendPath(row.toString()).build()

    private fun values(k: Tile, picture: String?, watchNextType: Int, railsEpisode: Int): ContentValues {
        val type = if (k.type == "Episode") TvContractCompat.PreviewPrograms.TYPE_TV_EPISODE
                  else TvContractCompat.PreviewPrograms.TYPE_MOVIE
        val build = WatchNextProgram.Builder()
            .setType(type)
            .setWatchNextType(watchNextType)
            .setTitle(k.name)
            .setInternalProviderId(k.id)
            .setIntentUri(address(k.id))
            // Controls only the order **within** this app row, the same as on the home page. Newer than the
            // last entry of the previous row, or Android orders them as it sees fit.
            .setLastEngagementTimeUtcMillis(System.currentTimeMillis() - railsEpisode * 1000L)
        // Episode title / series name as in tvOS Top Shelf: for episodes `subline` carries the
        // season/episode code and `name` already the series title (see `tile()` in `Core.swift`).
        k.subline?.let { build.setEpisodeTitle(it) }
        picture?.let { build.setPosterArtUri(TvRowPictures.address(context, it)) }
        // Real milliseconds for the progress bar, not just the share; otherwise the system launcher
        // showed an invented remaining time. See `TileResponse` in `Core.swift`.
        val runtime = k.runtimeSeconds
        val position = k.positionSeconds
        if (watchNextType == TvContractCompat.WatchNextPrograms.WATCH_NEXT_TYPE_CONTINUE
            && runtime != null && runtime > 0 && position != null && position > 0) {
            build.setDurationMillis((runtime * 1000).toInt())
            build.setLastPlaybackPositionMillis((position * 1000).toInt())
        }
        return build.build().toContentValues()
    }

    private companion object {
        const val KEY_CONTINUE_WATCHING = "Weiterschauen"
        const val KEY_NEXT_EPISODE = "Nächste Folge"
        const val KEY_LAST = "Zuletzt hinzugefügt"
        /** In [kept]: whose entries these are (as a digest), and the random part of the file names. */
        const val OWNER = "owner"
        const val NAMES = "names"
    }
}

/** Fetches a picture as the app shows it: with the real address, the server's own headers and its redirects. `false`: the server has none. */
internal fun tvPictureFetch(address: String, into: File): Boolean {
    val real = HeldPicture.real(address)
    val answer = RedirectWay.open(real, emptyMap(), own = ownHeadersFields(real)) { it.connectTimeout = 15000; it.readTimeout = 30000 }
    try {
        // A sign-in page of a service in front of the server is no picture.
        if (answer.responseCode !in 200..299 || answer.contentType?.startsWith("image/", ignoreCase = true) == false) return false
        return answer.inputStream.use { on -> into.outputStream().use { on.copyTo(it) } } > 0
    } finally { answer.disconnect() }
}
