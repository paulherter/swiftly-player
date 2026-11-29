package de.paulherter.swiftly

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u7-5 round 2 on Android: the core's start state says "an account needs sign-in" (after the server refused the last
 * token). The start routes to the accounts page with the notice and one row per server, never to the first-run picker;
 * a tap on the row opens that server's sign-in. The state is the core's (`UnreadableAccounts` from `needsSignIn`), the
 * start phase comes from `startPhaseFor`.
 *
 * Needs the Robolectric and Compose UI test dependencies of the Android helper's `build.gradle.kts` change (u7-1b).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StartRoutingTest {
    @get:Rule val rule = createComposeRule()

    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr. Bitte neu anmelden.", listOf("emby"), "Neu anmelden nötig")

    @Test fun thePageShowsTheNoticeAndTheRowAndATapOpensThatSignIn() {
        val tapped = mutableStateOf<ServerKind?>(null)
        rule.setContent { SignInAgainStartContent(core) { kind, _, _ -> tapped.value = kind } }
        rule.onNodeWithText(core.notice!!).assertIsDisplayed()
        rule.onNodeWithText("Emby").assertIsDisplayed()
        rule.onNodeWithText("Neu anmelden nötig").performClick()
        assertEquals(ServerKind.Emby, tapped.value)
    }
}

/** u7-5 prefill: the row hands the sign-in the address the core remembered for that server. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StartRowHandsOverAddressTest {
    @get:Rule val rule = createComposeRule()
    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr. Bitte neu anmelden.", listOf("emby"), "Neu anmelden nötig",
        mapOf("emby" to "https://emby.example:8920"))

    @Test fun aTapOnTheRowPassesTheAddress() {
        val tapped = mutableStateOf<Pair<ServerKind, String?>?>(null)
        rule.setContent { SignInAgainStartContent(core) { kind, address, _ -> tapped.value = kind to address } }
        rule.onNodeWithText("Neu anmelden nötig").performClick()
        assertEquals(ServerKind.Emby to "https://emby.example:8920", tapped.value)
    }
}

/** The pure start decision, apart from the Compose class: a Compose test that sets no content before the page test left that one never idle. */
class StartPhaseTest {
    @Test fun anAccountThatNeedsSignInRoutesToTheAccountsPage() {
        assertEquals(StartPhase.SignInAgain, startPhaseFor(signedIn = false, needsSignIn = true))
        assertEquals(StartPhase.FirstRun, startPhaseFor(signedIn = false, needsSignIn = false))
        assertEquals(StartPhase.Main, startPhaseFor(signedIn = true, needsSignIn = true))
    }
}

/** u7-5 prefill r3: the row also hands the sign-in the user name the core kept (never a password). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StartRowHandsOverUserNameTest {
    @get:Rule val rule = createComposeRule()
    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr. Bitte neu anmelden.", listOf("emby"), "Neu anmelden nötig",
        mapOf("emby" to "https://emby.example:8920"), mapOf("emby" to "paul"))

    @Test fun aTapOnTheRowPassesTheUserName() {
        val tapped = mutableStateOf<Triple<ServerKind, String?, String?>?>(null)
        rule.setContent { SignInAgainStartContent(core) { kind, address, user -> tapped.value = Triple(kind, address, user) } }
        rule.onNodeWithText("Neu anmelden nötig").performClick()
        assertEquals(Triple(ServerKind.Emby, "https://emby.example:8920", "paul"), tapped.value)
    }

    @Test fun theCoreAnswerKnowsTheUserNamePerKind() {
        assertEquals("paul", core.userNameFor("emby"))
        assertEquals(null, core.userNameFor("plex"))
    }
}
