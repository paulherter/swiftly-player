package de.paulherter.swiftly

/** The two marks a title carries that a press on its page switches. */
internal enum class PageMark { Watched, Watchlist }

/**
 * **A press wins over a load that was already on its way.** The page switches at once and then asks the server; an answer to a load that
 * began before the server had taken the press still carries the old mark, and it used to put the button back, on a film page for good.
 * A load that begins after that is believed again. Used from the main thread only, one per page.
 */
internal class PressedMarks {
    class Press(val key: Pair<String?, PageMark>, val value: Boolean) {
        /** When the server had taken it; `null` while it is asked. */
        var savedAt: Int? = null
    }

    private val last = HashMap<Pair<String?, PageMark>, Press>()
    /** What the server last had of a mark that was pressed: the page goes back to it when it refuses. */
    private val confirmed = HashMap<Pair<String?, PageMark>, Boolean>()
    private var clock = 0

    /** A load begins; its answer is read with this number. */
    fun loadBegins(): Int = ++clock

    /** A press on the page's own title, or on one of its episodes ([episode]). */
    fun pressed(mark: PageMark, value: Boolean, episode: String? = null): Press =
        Press(episode to mark, value).also {
            // A press switches: before it stood the opposite, unless an earlier press is still being asked.
            if (last[it.key]?.savedAt != null || it.key !in last) confirmed[it.key] = !value
            last[it.key] = it
        }

    /** The server took it. Returns the mark to show: a newer press stays in front. */
    fun saved(press: Press): Boolean {
        press.savedAt = ++clock
        confirmed[press.key] = press.value
        return last[press.key]?.value ?: press.value
    }

    /**
     * The server refused, and whatever a load says counts again. Returns the mark to show: the newer press if there is one, else what the
     * server last had. Not simply the opposite of this press: two quick ones that both failed left the first one standing.
     */
    fun refused(press: Press): Boolean {
        val newer = last[press.key]?.takeIf { it !== press }
        if (newer != null) return newer.value
        last.remove(press.key)
        return confirmed[press.key] ?: !press.value
    }

    /** The mark to show after the answer to [load] said [answered]. */
    fun kept(load: Int, mark: PageMark, answered: Boolean, episode: String? = null): Boolean {
        val press = last[episode to mark] ?: return answered
        val savedAt = press.savedAt
        return if (savedAt == null || load < savedAt) press.value else answered
    }

    fun over(title: Title, load: Int): Title =
        title.copy(watched = kept(load, PageMark.Watched, title.watched), remembered = kept(load, PageMark.Watchlist, title.remembered))

    fun over(series: Series, load: Int): Series =
        series.copy(watched = kept(load, PageMark.Watched, series.watched), remembered = kept(load, PageMark.Watchlist, series.remembered))

    fun over(episodes: List<Episode>, load: Int): List<Episode> = episodes.map { f ->
        val watched = kept(load, PageMark.Watched, f.watched, f.id)
        if (watched == f.watched) f else f.marked(watched)
    }
}

internal fun Title.marked(mark: PageMark, on: Boolean): Title = if (mark == PageMark.Watched) copy(watched = on) else copy(remembered = on)
internal fun Series.marked(mark: PageMark, on: Boolean): Series = if (mark == PageMark.Watched) copy(watched = on) else copy(remembered = on)
/** A watched episode carries no bar. */
internal fun Episode.marked(watched: Boolean): Episode = copy(watched = watched, progress = if (watched) null else progress)
