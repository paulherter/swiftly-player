package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

/** Who counts as a person when the app asks at launch (iOS `AskAtLaunchRuleTests`). */
class ProfilePickerRuleTest {
    @Test fun theSameNameOnTwoServersIsOnePerson() = assertEquals(1, ProfilePickerRule.people(listOf("Alex", "alex ")))
    @Test fun twoNamesAreTwoPeople() = assertEquals(2, ProfilePickerRule.people(listOf("Alex", "Mara")))
    @Test fun nobodySignedInIsNobody() = assertEquals(0, ProfilePickerRule.people(emptyList()))
    @Test fun onlyANameOnSeveralAccountsGetsItsServer() =
        assertEquals(setOf("demo"), ProfilePickerRule.sharedNames(listOf("demo", "Mara", "demo")))

    private fun tile(id: String, poster: String?, landscape: String? = null) = Tile(id, id, "Movie", null, poster, landscape, null)

    @Test fun theWallTakesTheFirstTilesOfTheFourRowsAndNoPictureTwice() {
        val rails = listOf(
            Rail("New", "Neue Filme", false, listOf(tile("a", "p1"), tile("b", "p2"), tile("c", "p3"), tile("d", "p4")), id = "neueFilme"),
            Rail("Genre", null, false, listOf(tile("x", "px"))),
            Rail("Continue", "Weiterschauen", true, listOf(tile("e", "p5", "l5"), tile("a", "p1")), id = "weiterschauen"),
        )
        assertEquals(listOf("l5", "p1", "p2", "p3"), WhoWatches.wallAddresses(rails))
    }
}
