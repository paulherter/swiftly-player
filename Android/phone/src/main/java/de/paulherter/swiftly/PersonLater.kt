package de.paulherter.swiftly

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.rustcore.PersonInfo
import de.paulherter.swiftly.rustcore.PersonModel
import de.paulherter.swiftly.rustcore.host.AndroidDateText
import de.paulherter.swiftly.shared.Texts
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * A person's filmography past the page's first answer, which ends after sixty titles (`PersonView.titleVisible`), on the phone and on
 * the TV. [ask] answers with every title known after one more page, `null` when nothing could be asked. It is called when the row's
 * end is on screen, whatever the number of titles: the first answer has fewer than sixty when a film stands in two libraries.
 * [reload] answers with the same titles read again, for a page that loads again after something was watched.
 */
internal class PersonLater(private val reload: suspend () -> List<GridTile>? = { null }, private val ask: suspend () -> List<GridTile>?) {
    private var titles by mutableStateOf<List<GridTile>>(emptyList())
    private val one = Mutex()

    /** The row: the page's own titles in their order, then what came later. */
    fun row(first: List<GridTile>): List<GridTile> {
        val there = first.mapTo(HashSet()) { it.id }
        return first + titles.filter { it.id !in there }
    }

    suspend fun next() {
        if (!one.tryLock()) return
        try { ask()?.let { titles = it } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { /* The next time the row's end is on screen asks again. */ }
        finally { one.unlock() }
    }

    /** The later titles again, with their present marks. Without any there is nothing to ask. */
    suspend fun again(): Unit = one.withLock {
        if (titles.isEmpty()) return@withLock
        try { reload()?.let { titles = it } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { /* What stands stays. */ }
    }
}

/** The later titles of [target], kept with the page's answer, so a page that comes back still has the row it was left with. */
internal fun personLater(app: SwiftlyApplication, target: Destination): PersonLater = app.peopleLater.getOrPut(target.id) {
    var model: PersonModel? = null
    PersonLater(reload = {
        // The core reads an open page again as far as it was shown.
        withContext(Dispatchers.IO) { model?.load(AndroidDateText())?.titles?.map { gridTileOf(it) } }
    }) {
        // A person of a Seerr title has no titles on the server.
        if (target.tmdb != null) null else withContext(Dispatchers.IO) {
            val account = app.rk.account() ?: return@withContext null
            val core = model ?: app.rk.core().personModel(account, Texts.language,
                PersonInfo(target.id, target.name, target.role, null, null, null, null), target.origin).also { it.load(AndroidDateText()) }
            // Without titles the core's own first page failed: the model is not kept, the next ask loads it again.
            val last = core.pageNow().titles.lastOrNull() ?: return@withContext null
            model = core
            core.titleVisible(last.id).titles.map { gridTileOf(it) }
        }
    }
}
