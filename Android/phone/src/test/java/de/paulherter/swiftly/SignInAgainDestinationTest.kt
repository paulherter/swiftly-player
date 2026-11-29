package de.paulherter.swiftly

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
        val d = signInAgainDestination(ServerKind.Emby, "https://emby.example:8920", "paul")
        assertEquals("paul", d.user)
        assertEquals(null, signInAgainDestination(ServerKind.Emby, "https://emby.example:8920", "").user)
    }

    /** The Emby form starts with the kept name; the single-user shortcut of the server's list never overwrites it. */
    @Test fun theEmbyFormStartsWithTheKeptUserName() {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val app = unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, SwiftlyApplication::class.java) as SwiftlyApplication
        val m = EmbySignInModel(app, kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Unconfined),
            "https://emby.example:8920", {}, {}, userName = "paul")
        assertEquals("paul", m.user)
        assertEquals("", m.password)
    }
}
