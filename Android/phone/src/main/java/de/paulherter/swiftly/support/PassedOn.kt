package de.paulherter.swiftly.support

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.database.Cursor
import android.net.Uri
import android.os.Binder
import android.os.Bundle
import de.paulherter.swiftly.BuildConfig
import de.paulherter.swiftly.SwiftlyApplication
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * **The support and the looks, passed on to Swiftly Music on the same device.** Whoever supports here has the looks there too.
 *
 * Stands for itself: one small note in a file of its own, written in the background and never waited for. Whatever fails here is one
 * line in the log; the purchase, the status and the start never notice. No name, no key, no receipt and no device in it.
 * [PassedOnProvider] hands it out, only to Swiftly Music.
 */
internal object PassedOn {
    private const val FILE = "swiftly-passedon"
    private const val NOTE = "support"
    private const val UNTIL = "until"
    private const val PROBE = "probe"
    private const val DAY = 86_400L
    /** Days a plan still counts after its paid time (the core's `GRACE_DAYS`). */
    private const val GRACE_DAYS = 10L
    /** Google Play names no end, for either subscription: a month and the grace from its last good answer. */
    private const val PLAY_DAYS = 31L + GRACE_DAYS

    /** One thread, so a later state is never overwritten by an earlier one. */
    private val line by lazy { Executors.newSingleThreadExecutor { Thread(it, "passed-on").apply { isDaemon = true } } }

    private fun file(context: Context) = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    /** Until when a plan counts that Google Play has just confirmed, by the month or by the year: every start of the app asks again. */
    fun untilAfterPlay(nowSeconds: Long): Long = nowSeconds + PLAY_DAYS * DAY

    /**
     * The end a note carries. [confirmed]: a store or a key has just said that the plan runs; [end] is the end it named, if any.
     * Without a new answer the old end stays, it never moves on by itself.
     */
    fun until(supporter: Boolean, plan: String, confirmed: Boolean, end: Long?, old: Long?, now: Long): Long? = when {
        !supporter || plan == "lifetime" -> null
        confirmed -> end ?: (now + GRACE_DAYS * DAY)
        else -> old ?: (now + GRACE_DAYS * DAY)
    }

    /** The note itself, as agreed with Swiftly Music. A supporter without a noted plan counts as monthly: that one ends by itself. */
    fun note(supporter: Boolean, plan: String, until: Long?, owned: String?, selection: String?, now: Long): String = JSONObject()
        .put("v", 1)
        .put("supporter", supporter)
        .put("plan", if (!supporter) JSONObject.NULL else if (plan == "lifetime" || plan == "yearly") plan else "monthly")
        .put("until", until ?: JSONObject.NULL)
        .put("owned", owned?.let { runCatching { JSONArray(it) }.getOrNull() } ?: JSONArray())
        .put("selection", selection?.let { runCatching { JSONObject(it) }.getOrNull() } ?: JSONObject.NULL)
        .put("written", now)
        .toString()

    /** Writes the note from what the app has stored. [confirmed] and [end] (Unix seconds): see [until]. */
    fun write(app: SwiftlyApplication, confirmed: Boolean = false, end: Long? = null) = behind {
        val file = file(app)
        if (file.getBoolean(PROBE, false)) return@behind
        val now = System.currentTimeMillis() / 1000
        val supporter = app.support.isSupporter
        val plan = app.store.rememberValue(Support.PLAN).orEmpty()
        val until = until(supporter, plan, confirmed, end, file.getLong(UNTIL, 0).takeIf { it > 0 }, now)
        val note = note(supporter, plan, until, app.store.rememberValue(Looks.OWNED), app.store.rememberValue(Looks.SELECTION), now)
        file.edit().putLong(UNTIL, until ?: 0).putString(NOTE, note).apply()
    }

    /** Debug builds: a simulated purchase was made here. Nothing is passed on from this device any more. */
    fun probe(app: SwiftlyApplication) = behind { file(app).edit().putBoolean(PROBE, true).remove(NOTE).remove(UNTIL).apply() }

    fun read(context: Context): String? = file(context).getString(NOTE, null)

    private fun behind(work: () -> Unit) {
        runCatching { line.execute { runCatching(work).onFailure { failed(it) } } }.onFailure { failed(it) }
    }

    private fun failed(why: Throwable) { runCatching { Support.log("Vermerk: ${why.javaClass.simpleName}") } }
}

/** Who may read the note. The one place that names Swiftly Music and the certificates it is signed with. */
internal object PassedOnReader {
    const val MUSIC = "de.paulherter.swiftly.music"

    /** Packages straight from us. */
    private const val DIRECT = "df798727f77309a6e0e628137245cf31068274ed1a9c27d0e29e09819955227f"

    /**
     * Swiftly Music from Google Play: SHA-256 from the Play Console, "App signing key certificate" (not the upload key), lower case,
     * without colons. The only place for it. Empty, that Music gets nothing, and `Werkzeuge/store-guard-android.py` is red.
     */
    const val MUSIC_FROM_PLAY = "6369ee9ca9d299d65d2a7d70401ae8ebc3ca56360b420148b16dfecb953ae638"

    /** SHA-256 of the signing certificates (public); what is not in here gets nothing. */
    val CERTIFICATES = certificates(MUSIC_FROM_PLAY)

    fun certificates(fromPlay: String): List<String> = listOf(DIRECT, fromPlay).filter { it.isNotEmpty() }

    /** The caller is exactly Swiftly Music (no other package shares its id) and [signed] by us. */
    fun mayRead(packages: List<String>, signed: (String) -> Boolean): Boolean = packages.singleOrNull() == MUSIC && signed(MUSIC)

    fun bytes(certificate: String): ByteArray = certificate.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
}

/**
 * Hands the note of [PassedOn] to Swiftly Music, and to nobody else: [PassedOnReader] is asked in every call before anything is read.
 * Exported, because the reader is another app; a permission would not do, since both apps come with different signatures from the store.
 * Everybody else, and every other question, gets nothing. Like `TvRowPictures` it may be asked before the app itself was ever opened.
 */
internal class PassedOnProvider : ContentProvider() {
    override fun onCreate() = true

    override fun call(method: String, arg: String?, extras: Bundle?): Bundle? = runCatching {
        val context = requireNotNull(context)
        if (method != METHOD || arg != null || extras != null || !isMusic(context.packageManager, context.packageName)) return null
        PassedOn.read(context)?.let { note -> Bundle().apply { putString(ANSWER, note) } }
    }.getOrNull()

    private fun isMusic(manager: PackageManager, own: String): Boolean =
        PassedOnReader.mayRead(manager.getPackagesForUid(Binder.getCallingUid()).orEmpty().toList()) { name ->
            PassedOnReader.CERTIFICATES.any { manager.hasSigningCertificate(name, PassedOnReader.bytes(it), PackageManager.CERT_INPUT_SHA256) } ||
                // Our own debug builds of both apps carry the same debug key.
                (BuildConfig.DEBUG && manager.checkSignatures(own, name) == PackageManager.SIGNATURE_MATCH)
        }

    override fun getType(uri: Uri): String? = null
    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int = 0
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int = 0

    companion object {
        const val METHOD = "support"
        const val ANSWER = "json"
    }
}
