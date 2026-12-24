package de.paulherter.swiftly.support

import java.io.File
import java.security.MessageDigest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Every look a user can pick has its own tile and its own home screen icon, and both are the pictures the iPhone app ships.
 * Winter and Silver had neither: the tile and the home screen icon fell back to the original's, without a word.
 */
class EveryLookHasItsOwnIconTest {
    private val repo = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "crates/swiftly-support/src/look.rs").isFile }
    private val main = File(repo, "Android/phone/src/main")
    private val assets = File(repo, "Sources/iOS/Assets.xcassets")

    /** The alias names of the core's catalogue (`Looks.alias`), the original included. */
    private val aliases = listOf("Standard") + Regex("""icon_name: Some\("AppIcon-(\w+)"\)""")
        .findAll(File(repo, "crates/swiftly-support/src/look.rs").readText()).map { it.groupValues[1] }
        .map { if (it.startsWith("Look")) it else "Look$it" }.toList()

    private fun sum(f: File) = MessageDigest.getInstance("SHA-256").digest(f.readBytes()).joinToString("") { "%02x".format(it) }
    private fun look(alias: String) = if (alias == "Standard") "original" else alias.removePrefix("Look").lowercase()

    @Test fun theCatalogueIsRead() = assertTrue("$aliases", aliases.size >= 11 && "LookWinter" in aliases && "LookSilver" in aliases)

    @Test fun everyLookHasAnIconEntry() =
        assertEquals(emptyList<String>(), aliases - (AppIcons.all + AppIcons.looks).map { it.name }.toSet())

    @Test fun everyLookHasItsOwnHomeScreenIcon() {
        val manifest = File(main, "AndroidManifest.xml").readText()
        val icons = aliases.associateWith { name ->
            Regex("""android:name="\.icon\.$name"[^>]*?android:icon="@mipmap/(\w+)"""", RegexOption.DOT_MATCHES_ALL).find(manifest)?.groupValues?.get(1)
        }
        assertEquals("looks without a launcher entry", emptyList<String>(), icons.filterValues { it == null }.keys.toList())
        assertEquals("two looks share one icon", icons.size, icons.values.toSet().size)
        assertEquals("missing icon files", emptyList<String>(), icons.values.filterNotNull().filter { !File(main, "res/mipmap-anydpi-v26/$it.xml").isFile })
    }

    @Test fun everyTileIsTheIPhonesPicture() {
        val apple = assets.listFiles().orEmpty().filter { it.name.startsWith("LookIcon-") }
            .associate { it.name.removePrefix("LookIcon-").removeSuffix(".imageset").lowercase() to it.listFiles().orEmpty().first { f -> f.name.endsWith("@3x.png") } }
        val wrong = aliases.map(::look).filter { name ->
            val tile = File(main, "res/drawable-nodpi/look_tile_$name.png")
            !tile.isFile || sum(tile) != sum(apple.getValue(name))
        }
        assertEquals("tiles that are missing or not the iPhone's picture", emptyList<String>(), wrong)
    }
}
