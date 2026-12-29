package de.paulherter.swiftly.tv

import android.app.Application
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.PackageManager
import android.content.pm.ProviderInfo
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Binder
import android.os.Process
import androidx.test.core.app.ApplicationProvider
import androidx.tvprovider.media.tv.TvContractCompat
import de.paulherter.swiftly.Rail
import de.paulherter.swiftly.Tile
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowBinder

/** The Watch Next table as far as the shelf uses it. */
internal class WatchNextTable : ContentProvider() {
    val rows = sortedMapOf<Long, ContentValues>()
    private var last = 0L
    private fun id(uri: Uri) = uri.lastPathSegment?.toLongOrNull()

    override fun onCreate() = true
    @Synchronized override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor =
        MatrixCursor(projection!!).apply {
            rows.forEach { (id, v) -> addRow(projection.map { if (it == TvContractCompat.WatchNextPrograms._ID) id else v.get(it) }) }
        }
    @Synchronized override fun insert(uri: Uri, values: ContentValues?): Uri {
        rows[++last] = ContentValues(values!!)
        return uri.buildUpon().appendPath("$last").build()
    }
    @Synchronized override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int =
        id(uri)?.let { rows[it] }?.let { it.putAll(values!!); 1 } ?: 0
    @Synchronized override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int {
        val id = id(uri) ?: return rows.size.also { rows.clear() }
        return if (rows.remove(id) != null) 1 else 0
    }
    override fun getType(uri: Uri): String? = null

    @Synchronized fun posters(): Map<String, String?> = rows.values.associate {
        it.getAsString(TvContractCompat.WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID) to it.getAsString(TvContractCompat.WatchNextPrograms.COLUMN_POSTER_ART_URI)
    }

    companion object {
        fun install(): WatchNextTable = Robolectric.buildContentProvider(WatchNextTable::class.java).create(TvContractCompat.AUTHORITY).get()
    }
}

/** F-496: what the TV home screen is given names no server and opens nothing there, and it goes with its account. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class TvContinueWatchingShelfTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()
    private lateinit var table: WatchNextTable
    private val asked = mutableListOf<String>()
    private var answer: (String, File) -> Boolean = { address, into -> into.writeText("picture of $address"); true }
    private lateinit var shelf: TvContinueWatchingShelf

    @Before fun setUp() {
        table = WatchNextTable.install()
        shelf = again()
    }

    /** The app started anew: nothing in memory, the device as it was. */
    private fun again() = TvContinueWatchingShelf(context) { address, into -> asked += address; answer(address, into) }

    private fun tile(id: String, poster: String?, landscape: String? = null) =
        Tile(id = id, name = "Glas", type = "Movie", subline = null, poster = poster, landscape = landscape, progress = null)
    private fun rail(key: String, vararg tiles: Tile, landscape: Boolean = false) = Rail(key, key, landscape, tiles.toList())

    private val jellyfin = "https://media.example/Items/m1/Images/Primary?tag=aa&ApiKey=made-up-jellyfin"
    private val emby = "https://media.example/emby/Items/m2/Images/Primary?tag=bb&api_key=made-up-emby"
    private val plex = "https://media.example/photo/:/transcode?url=%2Flibrary%2Fmetadata%2F3%2Fthumb%2F1700000000&X-Plex-Token=made-up-plex"
    private val held = "http://192.168.1.5:32400/photo/:/transcode?url=%2Flibrary%2Fmetadata%2F4%2Fthumb%2F1700000000&X-Plex-Token=held-3"

    private fun all() = listOf(rail("Weiterschauen", tile("m1", null, jellyfin), tile("m2", emby), landscape = true),
                               rail("Nächste Folge", tile("m3", plex)), rail("Zuletzt hinzugefügt", tile("m4", held)))
    private fun files() = TvRowPictures.folder(context).list().orEmpty().toSet()
    private fun load(rails: List<Rail>, owner: String = "anna") = shelf.update(shelf.turn(owner)!!, rails)

    /** The rule of Android's own `ContextImpl`, word for word: Robolectric's copy asks about the app itself instead of the caller. */
    private val device: Context get() = object : ContextWrapper(context) {
        override fun checkCallingPermission(permission: String): Int =
            if (Binder.getCallingPid() == Process.myPid()) PackageManager.PERMISSION_DENIED
            else checkPermission(permission, Binder.getCallingPid(), Binder.getCallingUid())
    }
    private fun provider(): TvRowPictures {
        val entry = ProviderInfo().apply { authority = "${device.packageName}.tvrow"; exported = true }
        return TvRowPictures().also { it.attachInfo(device, entry) }
    }

    /** The next calls come from another app, which holds these permissions. */
    private fun caller(vararg permissions: String) {
        val number = ++callers
        shadowOf(context as Application).grantPermissions(number, number, *permissions)
        ShadowBinder.setCallingPid(number); ShadowBinder.setCallingUid(number)
    }
    private var callers = 20_000
    private val system = "com.android.providers.tv.permission.ACCESS_ALL_EPG_DATA"
    private val store = "android.permission.READ_TV_LISTINGS"
    @After fun ownCaller() = ShadowBinder.reset()

    private fun read(address: String) =
        android.os.ParcelFileDescriptor.AutoCloseInputStream(provider().openFile(Uri.parse(address), "r")).use { it.readBytes().decodeToString() }

    @Test fun noEntryNamesTheServer() {
        load(all())
        val posters = table.posters()
        assertEquals(setOf("m1", "m2", "m3", "m4"), posters.keys)
        for ((id, poster) in posters) {
            val uri = Uri.parse(poster!!)
            assertEquals(id, "content", uri.scheme)
            assertEquals(context.packageName + ".tvrow", uri.authority)
            assertTrue(poster, TvRowPictures.isName(uri.pathSegments.single()))
        }
        for (row in table.rows.values) for (secret in listOf("made-up", "held-", "media.example", "192.168", "http"))
            assertFalse("$secret in an entry", secret in row.toString())
        caller(system)
        assertEquals("picture of $jellyfin", read(posters["m1"]!!))
        assertEquals("picture of $held", read(posters["m4"]!!))
    }

    @Test fun theNamesCannotBeWorkedOutFromTheAddress() {
        load(all()); val here = files()
        shelf.forget(); shelf.settle()
        load(all())
        assertEquals(here.size, files().size)
        assertEquals("another time, other names", emptySet<String>(), here intersect files())
    }

    @Test fun anotherLoadFetchesNothingAgainAndOldFilesGo() {
        load(all()); val first = table.posters()
        load(all())
        assertEquals(4, asked.size)
        assertEquals(first, table.posters())
        load(listOf(rail("Nächste Folge", tile("m3", plex))))
        assertEquals(setOf("m3"), table.posters().keys)
        assertEquals(setOf(Uri.parse(first["m3"]!!).lastPathSegment), files())
        // A new picture for the same title takes the place of the old one.
        load(listOf(rail("Nächste Folge", tile("m3", plex.replace("1700000000", "1800000000")))))
        assertNotEquals(first["m3"], table.posters()["m3"])
        assertEquals(1, files().size)
    }

    @Test fun entriesOfAnEarlierVersionGoAtTheStartWithoutTheServer() {
        context.contentResolver.insert(TvContractCompat.WatchNextPrograms.CONTENT_URI, ContentValues().apply {
            put(TvContractCompat.WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID, "m1")
            put(TvContractCompat.WatchNextPrograms.COLUMN_POSTER_ART_URI, jellyfin)
        })
        // Also while the accounts cannot be read.
        shelf.start { null }
        assertEquals(0, table.rows.size)
        assertEquals(emptyList<String>(), asked)
    }

    /** The first load may be quicker than the check at the start, and its server may have no picture. */
    @Test fun anEntryOfAnEarlierVersionIsNeverCarriedOn() {
        context.contentResolver.insert(TvContractCompat.WatchNextPrograms.CONTENT_URI, ContentValues().apply {
            put(TvContractCompat.WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID, "m1")
            put(TvContractCompat.WatchNextPrograms.COLUMN_POSTER_ART_URI, jellyfin)
        })
        answer = { _, _ -> throw IOException("away") }
        load(all())
        assertNull(table.posters()["m1"])
        val rows = table.rows.size
        shelf.start { "anna" }
        assertEquals("the check afterwards leaves the new entries", rows, table.rows.size)
    }

    @Test fun aStartKeepsTheRowOfItsAccountOnly() {
        load(all())
        shelf = again(); shelf.start { "anna" }
        assertEquals(4, table.rows.size)
        shelf = again(); shelf.start { null }
        assertEquals("accounts that cannot be read are not nobody", 4, table.rows.size)
        assertEquals(4, files().size)
        shelf = again(); shelf.start { "ben" }
        assertEquals(0, table.rows.size)
        assertEquals(emptySet<String>(), files())
        load(all(), "ben")
        shelf = again(); shelf.start { "" }
        assertEquals("nobody is signed in", 0, table.rows.size)
    }

    @Test fun aServerThatIsAwayLeavesThePicturesThatAreThere() {
        load(listOf(rail("Nächste Folge", tile("m3", plex))))
        val before = table.posters()["m3"]
        asked.clear(); answer = { _, _ -> throw IOException("away") }
        val more = (10..17).map { tile("n$it", "https://media.example/Items/n$it/Images/Primary?tag=t&ApiKey=made-up") }.toTypedArray()
        load(listOf(rail("Nächste Folge", tile("m3", plex)), rail("Zuletzt hinzugefügt", *more)))
        assertEquals(before, table.posters()["m3"])
        assertEquals(9, table.rows.size)
        assertNull(table.posters()["n10"])
        assertEquals("it is not asked for each of them", 3, asked.size)
    }

    /** The account leaves while its pictures are on their way: gone at once, and the update that was under way brings nothing back. */
    @Test fun anUpdateUnderWayWritesNothingAfterTheAccountLeft() {
        load(all())
        val late = shelf.turn("anna")!!
        answer = { _, into ->
            into.writeText("late")
            shelf.forget(); shelf.settle()
            assertEquals("gone before the update ends", 0, table.rows.size)
            true
        }
        shelf.update(shelf.turn("anna")!!, listOf(rail("Weiterschauen", tile("m9", jellyfin.replace("m1", "m9")))))
        assertEquals(0, table.rows.size)
        assertEquals(emptySet<String>(), files())
        // An answer that was asked for before the switch.
        shelf.update(late, all())
        assertEquals(0, table.rows.size)
    }

    /** The home key right after the app opened: the row is there before the first picture is. */
    @Test fun theEntriesAreThereBeforeTheirPictures() {
        load(listOf(rail("Nächste Folge", tile("m3", plex))))
        val before = table.posters()["m3"]
        var seen: Map<String, String?>? = null
        answer = { _, into -> if (seen == null) seen = table.posters(); into.writeText("p"); true }
        load(all())
        assertEquals(setOf("m1", "m2", "m3", "m4"), seen!!.keys)
        assertEquals("what is here is shown at once", before, seen!!["m3"])
        assertNull(seen!!["m1"])
        assertTrue("then the others", table.posters().values.all { it != null })
        assertEquals(4, table.rows.size)
    }

    @Test fun aTitleInTwoRowsHasItsPictureInBoth() {
        val twice = listOf(rail("Weiterschauen", tile("m2", emby)), rail("Zuletzt hinzugefügt", tile("m2", emby)))
        fun pictures() = table.rows.values.map { it.getAsString(TvContractCompat.WatchNextPrograms.COLUMN_POSTER_ART_URI) }
        load(twice)
        assertEquals(2, pictures().size)
        assertTrue(pictures().all { it != null })
        load(twice)
        assertEquals(2, pictures().size)
        load(twice.take(1))
        assertEquals("the one of the row that lost it goes", 1, pictures().size)
    }

    @Test fun whileSigningOutNoRowsAreTaken() {
        shelf.forget(leaving = true)
        assertNull(shelf.turn("anna"))
        shelf.forget()
        load(all(), "ben")
        assertEquals(4, table.rows.size)
    }

    @Test fun onlyThePicturesCanBeOpened() {
        load(all())
        val base = "content://${context.packageName}.tvrow"
        val name = files().first()
        caller(system)
        File(TvRowPictures.folder(context), "$name.new").writeText("half")
        File(context.noBackupFilesDir, "other").writeText("private")
        for (path in listOf("", "/", "/..%2Fother", "/%2e%2e%2Fother", "/../other", "/$name.new", "/x/$name", "/$name/..%2F..%2Fother", "/" + "0".repeat(64)))
            assertThrows(path, FileNotFoundException::class.java) { provider().openFile(Uri.parse(base + path), "r") }
        for (mode in listOf("w", "rw", "rwt", "wa"))
            assertThrows(mode, FileNotFoundException::class.java) { provider().openFile(Uri.parse("$base/$name"), mode) }
    }

    /** The callers `TvProvider` shows the entries of other apps to, each by one permission; for all others every door is shut. */
    @Test fun onlyWhoMayReadTheEntriesMayReadThePictures() {
        load(all())
        val poster = table.posters()["m1"]!!
        val uri = Uri.parse(poster)
        for (permission in listOf(system, store)) {
            caller(permission)
            assertEquals(permission, "picture of $jellyfin", read(poster))
            assertEquals("image/*", provider().getType(uri))
            assertThrows(UnsupportedOperationException::class.java) { provider().delete(uri, null, null) }
        }
        caller("android.permission.INTERNET")
        val doors = listOf<(TvRowPictures) -> Unit>({ it.openFile(uri, "r") }, { it.openFile(Uri.parse("$uri.new"), "r") }, { it.getType(uri) }, { it.query(uri, null, null, null, null) },
            { it.insert(uri, null) }, { it.update(uri, null, null, null) }, { it.delete(uri, null, null) })
        doors.forEachIndexed { n, door -> assertThrows("door $n", SecurityException::class.java) { door(provider()) } }
        ShadowBinder.reset()
        doors.forEachIndexed { n, door -> assertThrows("door $n, nobody calls", SecurityException::class.java) { door(provider()) } }
    }

    @Test fun theLauncherFindsThePictures() {
        val info = context.packageManager.resolveContentProvider(context.packageName + ".tvrow", 0)!!
        assertEquals(TvRowPictures::class.java.name, info.name)
        assertTrue(info.exported)
        assertNull("one permission here would shut out the other launchers", info.readPermission)
        assertFalse(info.grantUriPermissions)
    }
}
