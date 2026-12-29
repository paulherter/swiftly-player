package de.paulherter.swiftly

/** What the app opens on, decided from the core's start state (u7-5 round 2); the same decision on every start. */
enum class StartPhase { Main, SignInAgain, FirstRun }

/** `signedIn`: an account could be used; `needsSignIn`: the core's start state names servers that need a new sign-in. */
internal fun startPhaseFor(signedIn: Boolean, needsSignIn: Boolean): StartPhase = when {
    signedIn -> StartPhase.Main
    needsSignIn -> StartPhase.SignInAgain
    else -> StartPhase.FirstRun
}

/** Whether the token check of a page's 401 is due for `active`: once per account, so a second account that is revoked too is not left on "Sign-in refused". */
internal val revokedCheckDueFor: (String?, String) -> Boolean = { lastChecked, active -> active.isNotEmpty() && lastChecked != active }
