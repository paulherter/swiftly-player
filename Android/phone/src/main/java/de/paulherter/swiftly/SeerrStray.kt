package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.SeerrAccountsText
import de.paulherter.swiftly.rustcore.SeerrPasswordNames
import de.paulherter.swiftly.rustcore.SignInMethod
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.seerrIsAccountName

/**
 * Once per device: the Seerr passwords stored under names of nobody signed in here go. The core decides which
 * (`Core.clearStraySeerrPasswords`), and keeps everything while the names or the accounts cannot be read. `true` when the
 * device is done. Reads and writes the disk: not on the main thread. Nothing here is logged.
 */
fun clearStraySeerrPasswords(core: Core, secrets: AndroidSecretStore, accounts: StoredAccounts): Boolean =
    core.clearStraySeerrPasswords(
        seerrNames(secrets),
        object : SeerrAccountsText {
            override fun text(): String? = runCatching { accounts.whole() }.getOrNull()
        },
    )

/**
 * What Seerr answered to somebody who signed out goes, everybody else's stays (`Core.keepSeerrAnswers`). After a sign-out, once the
 * account and its Seerr session are gone, and at every start for what an earlier version left. `false`: something could not be read,
 * and all of it stays. Not on the main thread.
 */
fun keepSeerrAnswers(core: Core, secrets: AndroidSecretStore, accounts: StoredAccounts): Boolean =
    core.keepSeerrAnswers(
        seerrNames(secrets),
        object : SeerrAccountsText {
            // Nobody signed in is an answer too, unlike a list that cannot be read.
            override fun text(): String? = runCatching { accounts.whole() ?: "".takeIf { accounts.readable() } }.getOrNull()
        },
    )

private fun seerrNames(secrets: AndroidSecretStore) = object : SeerrPasswordNames {
    override fun names(): List<String>? = runCatching { secrets.names("seerr|") }.getOrNull()
    override fun remove(name: String): Boolean = runCatching { secrets.erase(name) }.getOrDefault(false)
}

/**
 * Whether the password typed in the Seerr form is kept for the automatic sign-in: only once Seerr took it, only from the
 * media server's way in, and only the account's own. Another name's would lie in a slot nothing reads and "Verbindung trennen"
 * does not clear.
 */
fun seerrKeepsPassword(connected: Boolean, method: SignInMethod?, account: String?, typed: String): Boolean =
    connected && method != SignInMethod.LOCAL && method != SignInMethod.PLEX && seerrIsAccountName(account.orEmpty(), typed)
