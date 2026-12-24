package de.paulherter.swiftly

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** No Live TV store is made for an account while the core still speaks as the one before (a second account was just added). */
class LiveStoreAccountTest {
    @Test fun onlyTheAccountTheCoreServes() {
        assertTrue(LiveStore.servesAccount("anna", "anna"))
        assertFalse(LiveStore.servesAccount("demo", "anna"))
        assertFalse(LiveStore.servesAccount(null, "anna"))
    }
}
