package de.paulherter.swiftly

/**
 * One key per row, also when a server lists a channel twice (the core's channel rows carry no `rowKey`; a key used twice crashes a
 * lazy list). The first row keeps [bases] as it is and only a repeat gets `#2`, `#3`, so a row that changes keeps its key, and with
 * it the focus and the place in the list. Work it out once per list, never per row.
 */
internal fun uniqueRowKeys(bases: List<String>): List<String> {
    val taken = bases.toHashSet()
    val seen = HashSet<String>()
    return bases.map { base ->
        if (seen.add(base)) base
        else generateSequence(2) { it + 1 }.map { "$base#$it" }.first(taken::add)
    }
}

/** The keys of a list of channels and the way back: what is on screen is known by its key, the core is told the channel. */
internal class RowKeys(channels: List<String>, bases: List<String> = channels) {
    private val keys = uniqueRowKeys(bases)
    private val channelOf = keys.zip(channels).toMap()
    val size get() = keys.size
    operator fun get(row: Int): String = keys[row]
    /** `null` for a heading or another row that is no channel. */
    fun channel(key: Any?): String? = channelOf[key]
}
