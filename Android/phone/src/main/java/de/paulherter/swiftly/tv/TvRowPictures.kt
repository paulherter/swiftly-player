package de.paulherter.swiftly.tv

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import java.io.File
import java.io.FileNotFoundException

/**
 * **The pictures of the Watch Next entries, for the TV home screen.** The entries name files kept here, never an address of the server.
 *
 * Exported, because the reader is the launcher, and open to exactly the callers `TvProvider` shows the entries of other apps to
 * (`createSqlParams`): `ACCESS_ALL_EPG_DATA` (signature|privileged, the system's launcher) or `READ_TV_LISTINGS` (granted by the user, a
 * launcher from the store). A manifest takes only one permission, so [guard] asks for them here, in every call. Not a `FileProvider`:
 * that one must not be exported, and what it grants to a package ends when the device restarts, while the entries stay.
 *
 * The launcher may start the process for a picture alone and ask before `SwiftlyApplication.onCreate`: only files here, nothing of the app.
 */
internal class TvRowPictures : ContentProvider() {
    override fun onCreate() = true

    /** The caller of this call, never the app itself: `checkCallingPermission` refuses a call from the own process. */
    private fun guard() {
        val context = requireNotNull(context)
        if (READERS.none { context.checkCallingPermission(it) == PackageManager.PERMISSION_GRANTED }) throw SecurityException("not a reader of TV listings")
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        guard()
        val name = uri.pathSegments.singleOrNull()
        if (mode != "r" || name == null || !isName(name)) throw FileNotFoundException()
        val file = File(folder(requireNotNull(context)), name)
        if (!file.isFile) throw FileNotFoundException()
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri): String { guard(); return "image/*" }
    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor? { guard(); return null }
    override fun insert(uri: Uri, values: ContentValues?): Uri? { guard(); throw UnsupportedOperationException() }
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int { guard(); throw UnsupportedOperationException() }
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int { guard(); throw UnsupportedOperationException() }

    companion object {
        private val READERS = listOf("com.android.providers.tv.permission.ACCESS_ALL_EPG_DATA", "android.permission.READ_TV_LISTINGS")
        private val form = Regex("[0-9a-f]{64}")

        /** The only names there are: no separator, no dot, nothing half written. */
        fun isName(name: String) = form.matches(name)
        fun folder(context: Context) = File(context.noBackupFilesDir, "tv-row")
        fun address(context: Context, name: String): Uri =
            Uri.Builder().scheme("content").authority(context.packageName + ".tvrow").appendPath(name).build()
    }
}
