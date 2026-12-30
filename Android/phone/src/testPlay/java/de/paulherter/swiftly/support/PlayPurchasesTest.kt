package de.paulherter.swiftly.support

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The status rules of the Play build on top of Play's purchase list (`PlayPurchases`). */
class PlayPurchasesTest {
    private val tips = setOf("de.paulherter.swiftly.tip.coffee", "de.paulherter.swiftly.tip.cake", "de.paulherter.swiftly.tip.movie")

    @Test fun nothingBoughtMeansNoStatus() {
        val s = PlayPurchases.summarize(tips, emptyList())
        assertTrue(s.owned.isEmpty())
        assertTrue(s.statusGone)
    }

    @Test fun oneTipOwnsItButGivesNoStatus() {
        val s = PlayPurchases.summarize(tips, listOf(PlayPurchases.Seen(listOf("de.paulherter.swiftly.tip.cake"), purchased = true)))
        assertEquals(setOf("de.paulherter.swiftly.tip.cake"), s.owned)
        assertEquals(setOf(0), s.relevant)
        assertTrue(s.statusGone)
    }

    @Test fun pendingOwnsNothingYet() {
        val s = PlayPurchases.summarize(tips, listOf(PlayPurchases.Seen(listOf("de.paulherter.swiftly.tip.movie"), purchased = false)))
        assertTrue(s.owned.isEmpty())
        // Still handed on (it is logged as pending), but no status.
        assertEquals(setOf(0), s.relevant)
        assertTrue(s.statusGone)
    }

    @Test fun foreignProductsDoNotCount() {
        val s = PlayPurchases.summarize(tips, listOf(
            PlayPurchases.Seen(listOf("something.else"), purchased = true),
            PlayPurchases.Seen(listOf("de.paulherter.swiftly.tip.coffee"), purchased = true)))
        assertEquals(setOf("de.paulherter.swiftly.tip.coffee"), s.owned)
        assertEquals(setOf(1), s.relevant)
        assertTrue(s.statusGone)
    }

    @Test fun allThreeOwned() {
        val s = PlayPurchases.summarize(tips, tips.map { PlayPurchases.Seen(listOf(it), purchased = true) })
        assertEquals(tips, s.owned)
        assertTrue(s.statusGone)
    }

    @Test fun subscriptionAndLifetimeCountWithTips() {
        val ids = tips + "supporter" + "supporter_lifetime"
        val s = PlayPurchases.summarize(ids, listOf(PlayPurchases.Seen(listOf("supporter"), purchased = true)))
        assertEquals(setOf("supporter"), s.owned)
        assertFalse(s.statusGone)
    }

    @Test fun aTipBesideAPlanKeepsTheStatusOnlyForThePlan() {
        val ids = tips + "supporter" + "supporter_lifetime"
        val both = listOf(PlayPurchases.Seen(listOf("de.paulherter.swiftly.tip.cake"), purchased = true),
                          PlayPurchases.Seen(listOf("supporter"), purchased = true))
        assertFalse(PlayPurchases.summarize(ids, both).statusGone)
        val lapsed = listOf(PlayPurchases.Seen(listOf("de.paulherter.swiftly.tip.cake"), purchased = true),
                            PlayPurchases.Seen(listOf("supporter"), purchased = false))
        assertTrue(PlayPurchases.summarize(ids, lapsed).statusGone)
    }

    @Test fun lapsedSubscriptionWithoutAnythingElseWithdrawsTheStatus() {
        val ids = tips + "supporter" + "supporter_lifetime"
        val s = PlayPurchases.summarize(ids, emptyList())
        assertTrue(s.statusGone)
    }

    @Test fun onlyProductsWithoutAPriceAreAskedForAgain() {
        val ids = tips + "supporter" + "supporter_lifetime"
        fun ask(priced: Set<String>, asking: Boolean = false) =
            PlayPurchases.pricesToAsk(ids, priced, asking, pressed = false, areaOpen = true, now = 1_000, askedAt = 0)
        assertEquals("nothing came", ids, ask(emptySet()))
        assertEquals("one query failed", setOf("supporter"), ask(ids - "supporter"))
        assertEquals("every price is there", emptySet<String>(), ask(ids))
        assertEquals("the first answer is still on its way", emptySet<String>(), ask(emptySet(), asking = true))
    }

    /** Back in the app without the page with the plans on screen: Play is left alone for a minute. */
    @Test fun aClosedPageAsksOnceAMinute() {
        fun back(now: Long, askedAt: Long?, areaOpen: Boolean = false) =
            PlayPurchases.pricesToAsk(tips, emptySet(), asking = false, pressed = false, areaOpen = areaOpen, now = now, askedAt = askedAt)
        assertEquals("never asked", tips, back(now = 5_000, askedAt = null))
        assertEquals("a second later", emptySet<String>(), back(now = 6_000, askedAt = 5_000))
        assertEquals("just before the minute", emptySet<String>(), back(now = 64_999, askedAt = 5_000))
        assertEquals("a minute later", tips, back(now = 65_000, askedAt = 5_000))
        assertEquals("the page is open", tips, back(now = 6_000, askedAt = 5_000, areaOpen = true))
    }

    /** Play that never answers must not leave grey bars for good; a price that is there always wins. */
    @Test fun silenceCountsAsMissingPrices() {
        assertFalse("still loading", PlayPurchases.pricesMissing(priced = false, answered = false, silent = false))
        assertTrue("answered without a price", PlayPurchases.pricesMissing(priced = false, answered = true, silent = false))
        assertTrue("no answer at all", PlayPurchases.pricesMissing(priced = false, answered = false, silent = true))
        assertFalse("a late price", PlayPurchases.pricesMissing(priced = true, answered = true, silent = true))
        val source = java.io.File("src/play/java/de/paulherter/swiftly/support/FlavorSupport.kt").readText()
        assertTrue("if (open) main.postDelayed(silence, SILENCE_MS)" in source)
        assertTrue("main.removeCallbacks(silence)" in source)
    }

    /** "Google Play erneut fragen" asks at any time, also when the last answer never came. */
    @Test fun aPressAlwaysAsks() {
        for (asking in listOf(false, true)) for (areaOpen in listOf(false, true))
            assertEquals(tips, PlayPurchases.pricesToAsk(tips, emptySet(), asking, pressed = true, areaOpen = areaOpen, now = 5_001, askedAt = 5_000))
        assertEquals("prices that are there stay", emptySet<String>(),
                     PlayPurchases.pricesToAsk(tips, tips, asking = false, pressed = true, areaOpen = true, now = 5_001, askedAt = 5_000))
    }

    /** The button is the press, the page says when it is open, and the time is the clock that only runs forward. */
    @Test fun buttonPageAndClockAreWired() {
        val main = "src/main/java/de/paulherter/swiftly/"
        for (page in listOf("support/GrowSheet.kt", "tv/TvSupport.kt")) {
            val source = java.io.File(main + page).readText()
            assertTrue(page, "support.channel.askAgain()" in source)
            assertTrue(page, "support.channel.areaShown(true); onDispose { support.channel.areaShown(false) }" in source)
        }
        val source = java.io.File("src/play/java/de/paulherter/swiftly/support/FlavorSupport.kt").readText()
        assertTrue("override fun askAgain() { connect(); askPlay(pressed = true) }" in source)
        assertTrue("override fun refresh() { askPlay(pressed = false) }" in source)
        assertTrue("askedAt = SystemClock.elapsedRealtime()" in source)
        assertTrue("now = SystemClock.elapsedRealtime()" in source)
    }

    /** "Google Play erneut fragen" calls `connect`, which returns on a standing connection, and `refresh`: that one has to ask for the prices. */
    @Test fun refreshAsksForTheMissingPrices() {
        val source = java.io.File("src/play/java/de/paulherter/swiftly/support/FlavorSupport.kt").readText()
        val refresh = source.substringAfter("override fun refresh() {").substringBefore("override fun buy(")
        assertTrue("loadProducts(PlayPurchases.pricesToAsk(" in refresh)
    }
}

class PlayPlanPriorityTest {
    /** What proves the support to the other devices: plans only, the best one first. */
    @Test fun onlyPlansProveTheSupport() {
        val tip = listOf("de.paulherter.swiftly.tip.cake")
        val all = listOf(tip, listOf("supporter"), listOf("supporter_lifetime"))
        assertEquals(listOf(listOf("supporter_lifetime"), listOf("supporter")), PlayPurchases.plansFirst(all) { it })
        assertTrue(PlayPurchases.plansFirst(listOf(tip)) { it }.isEmpty())
    }

    @Test fun lifetimeBeatsSubscriptionBeatsTip() {
        val tip = listOf("de.paulherter.swiftly.tip.cake")
        val sub = listOf("supporter")
        val life = listOf("supporter_lifetime")
        assertEquals("lifetime", PlayPurchases.bestPlan(listOf(sub, life, tip)))
        assertEquals("lifetime", PlayPurchases.bestPlan(listOf(life, sub)))
        assertEquals("monthly", PlayPurchases.bestPlan(listOf(tip, sub)))
        assertEquals("", PlayPurchases.bestPlan(listOf(tip)))
        assertEquals("monthly", PlayPurchases.bestPlan(listOf(tip, sub, tip)))
    }

    /** The year is a product of its own: above the month, below forever, and it keeps the status like both. */
    @Test fun theYearStandsBetweenMonthAndForever() {
        val year = listOf("supporter_yearly")
        assertEquals("yearly", PlayPurchases.plan(year))
        assertEquals("yearly", PlayPurchases.bestPlan(listOf(listOf("supporter"), year)))
        assertEquals("lifetime", PlayPurchases.bestPlan(listOf(year, listOf("supporter_lifetime"))))
        assertFalse(PlayPurchases.summarize(setOf("supporter_yearly"), listOf(PlayPurchases.Seen(year, purchased = true))).statusGone)
    }

    @Test fun rankOrdersWeakestFirst() {
        val order = listOf(listOf("supporter_lifetime"), listOf("x.tip"), listOf("supporter")).sortedBy { PlayPurchases.rank(it) }
        assertEquals(listOf("x.tip"), order[0]); assertEquals(listOf("supporter_lifetime"), order[2])
    }
}
