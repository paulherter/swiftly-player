package de.paulherter.swiftly

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * F-01: leaves on the device what Swiftly 1.0.9 left, for the update run (`Werkzeuge/update-lauf-android.py run109`). No app of that version
 * runs in the emulator, so the entries are written the way `Store`, `Vault` and `Downloads` of tag v1.0.9 write them. Only runs when a test
 * server is named: `-e oldServer http://10.0.2.2:<port>`; the accounts are the test server's.
 */
@RunWith(AndroidJUnit4::class)
class OldInstallWriter {
    @Test fun writeWhat109Left() {
        val server = InstrumentationRegistry.getArguments().getString("oldServer")
        assumeTrue("only for the update run", server != null)
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val address = server!!.replace("/", "\\/")
        fun session(id: String, name: String) = """{"serverURL":"$address","accessToken":"fixture-token","userID":"$id","userName":"$name"}"""
        val done = context.getSharedPreferences("swiftly", Context.MODE_PRIVATE).edit().clear()
            .putString("sitzung.tresor", encrypt(session("u1", "demo")))
            .putString("konten.tresor", encrypt("""{"konten":[${session("u1", "demo")},${session("u2", "Mara")}],"aktiveKennung":"$address|u1"}"""))
            .putString("letzterServer", server)
            .putString("de.paulherter.swiftly.deviceID", "0b5e1c1e-0000-4000-8000-000000000109")
            .putString("vorSek", "30").putString("naechsteAuto", "0").putString("loeschenSperren", "1").putString("downloadsAn", "1")
            .commit()
        assertTrue(done)
        val folder = File(context.filesDir, "Downloads").apply { deleteRecursively(); mkdirs() }
        File(folder, "liste.json").writeText(
            """[{"id":"m0","konto":"u1","art":"film","titel":"Alter Film","laufzeitTicks":72000000000,"container":"mp4","quelle":"m0","bytes":4096,"geladen":4096,"stand":"fertig","gesehen":false,"angelegt":781692800.0,"nochAufDemServer":true}]""")
        File(folder, "u1-m0.mp4").writeBytes(ByteArray(4096) { it.toByte() })
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(NAME, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        }.generateKey()
    }

    private fun encrypt(clear: String): String {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, key()) }
        return Base64.encodeToString(cipher.iv + cipher.doFinal(clear.toByteArray(Charsets.UTF_8)), Base64.NO_WRAP)
    }

    private companion object { const val NAME = "de.paulherter.swiftly.sitzung" }
}
