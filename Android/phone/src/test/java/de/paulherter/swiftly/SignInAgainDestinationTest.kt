package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import org.junit.Assert.assertEquals
import org.junit.Test

/** u7-1b: the greyed "Emby · Neu anmelden nötig" row opens the Emby sign-in without the kind picker. */
class SignInAgainDestinationTest {
    @Test fun a_tap_on_the_emby_row_opens_the_emby_sign_in() {
        val d = signInAgainDestination(ServerKind.Emby)
        assertEquals("ServerAufnahme", d.type)
        assertEquals("emby", d.role)
        assertEquals("serveraufnahme", d.id) // no address: the flow asks for it
    }

    /** u7-5 prefill: the core knows the address of the refused account; the Destination id carries it to the sign-in form (`AddServerFlow` preset). */
    @Test fun theAddressOfTheRefusedAccountIsTheDestinationId() {
        val d = signInAgainDestination(ServerKind.Emby, "https://emby.example:8920")
        assertEquals("https://emby.example:8920", d.id)
        assertEquals("emby", d.role)
    }

    /** u7-5 prefill r3: the user name rides along as its own field, so an address-less destination can still carry it. */
    @Test fun theUserNameOfTheRefusedAccountIsCarried() {
        val d = signInAgainDestination(ServerKind.Emby, "https://emby.example:8920", "user")
        assertEquals("user", d.user)
        assertEquals(null, signInAgainDestination(ServerKind.Emby, "https://emby.example:8920", "").user)
    }

    /** A second account on a known Emby server goes through the add-account entry as Emby, so its people are listed first. */
    @Test fun aKnownEmbyServerAddsAnAccountOrSignsInAgain() {
        assertEquals(LoginFlowEntry.AddAccount("https://emby.example", CoreKind.EMBY), knownServerEntry(ServerKind.Emby, "https://emby.example", null))
        assertEquals(LoginFlowEntry.SignInAgain("", "https://emby.example", CoreKind.EMBY), knownServerEntry(ServerKind.Emby, "https://emby.example", null, firstStart = true))
        assertEquals(LoginFlowEntry.SignInAgain("user", "https://emby.example", CoreKind.EMBY), knownServerEntry(ServerKind.Emby, "https://emby.example", "user"))
    }

    @Test fun plexNeverSignsInAtAnAddress() {
        assertEquals(null, knownServerEntry(ServerKind.Plex, "https://plex.example", "user"))
        assertEquals(null, knownServerEntry(ServerKind.Plex, "https://plex.example", null, firstStart = true))
    }

    @Test fun aKnownJellyfinServerAddsAnAccountOrSignsInAgain() {
        assertEquals(LoginFlowEntry.AddAccount("https://jf.example", CoreKind.JELLYFIN), knownServerEntry(ServerKind.Jellyfin, "https://jf.example", ""))
        assertEquals(LoginFlowEntry.SignInAgain("user", "https://jf.example", CoreKind.JELLYFIN), knownServerEntry(ServerKind.Jellyfin, "https://jf.example", "user"))
        assertEquals(LoginFlowEntry.SignInAgain("", "https://jf.example", CoreKind.JELLYFIN), knownServerEntry(ServerKind.Jellyfin, "https://jf.example", null, firstStart = true))
    }

    @Test fun withoutAnAddressTheFlowAsksForIt() = assertEquals(null, knownServerEntry(ServerKind.Emby, "", "user"))
}
