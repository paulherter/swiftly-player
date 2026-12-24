package de.paulherter.swiftly

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue

// MARK: - How a server kind presents itself (`ServerKindLook.swift`)

/**
 * The kinds of server the app talks to. `raw` is the core's name for it (`Kern.kind()`, the `art`
 * of an account card). Their marks are the brands' own files (`brand_*`).
 */
enum class ServerKind(val raw: String, val displayName: String) {
    Jellyfin("jellyfin", "Jellyfin"),
    Plex("plex", "Plex"),
    Emby("emby", "Emby");

    /** The name where people choose or read it: Plex and Emby carry "(Beta)" until they have run long enough. */
    val shownName: String get() = if (this == Jellyfin) displayName else "$displayName (Beta)"

    companion object {
        fun from(raw: String?): ServerKind = entries.firstOrNull { it.raw == raw } ?: Jellyfin
    }
}

// MARK: - The flows that tie the kinds to their sign-in (`ServerFlows.swift`)

/** The first page of the app, before any server is known (iOS `FirstStartView`). */
@Composable
fun FirstStartFlow(app: SwiftlyApplication, finished: () -> Unit) {
    /** The kind of an account the core could not read, picked on the welcome page: its sign-in stands instead of it. */
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var address by rememberSaveable { mutableStateOf<String?>(null) }
    var user by rememberSaveable { mutableStateOf<String?>(null) }
    val kind = chosen?.let { ServerKind.from(it) }
    if (kind != null) KnownKindFlow(app, kind, address, user, de.paulherter.swiftly.rustcore.LoginFlowEntry.FirstRun, back = { chosen = null }, finished = finished)
    else LoginFlowPage(app, de.paulherter.swiftly.rustcore.LoginFlowEntry.FirstRun, back = {}, finished = finished,
                       unreadable = { picked, at, who -> address = at; user = who; chosen = picked.raw })
}

/**
 * "Server hinzufügen" and the plus on a card (iOS `AddServerFlow`). Without `kind` the picker comes first; with it (a
 * second account on a known server) the page goes straight to that kind's sign-in.
 */
@Composable
fun AddServerFlow(app: SwiftlyApplication, kind: ServerKind?, preset: String?, back: () -> Unit, presetUser: String? = null) {
    val add = de.paulherter.swiftly.rustcore.LoginFlowEntry.AddServer
    if (kind != null) KnownKindFlow(app, kind, preset, presetUser, add, back = back, finished = {})
    else LoginFlowPage(app, add, back = back, finished = {})
}

/** The sign-in of one known kind in the core's flow, at its server when the address is known. */
@Composable
private fun KnownKindFlow(app: SwiftlyApplication, kind: ServerKind, address: String?, user: String?,
                          without: de.paulherter.swiftly.rustcore.LoginFlowEntry, back: () -> Unit, finished: () -> Unit) {
    val known = knownServerEntry(kind, address, user, firstStart = without == de.paulherter.swiftly.rustcore.LoginFlowEntry.FirstRun)
    LoginFlowPage(app, known ?: without, back = back, finished = finished, startKind = if (known == null) kind.toCore() else null)
}

/**
 * The core entry for a server whose address is known, `null` without one and for Plex, which signs in with the account and never at an
 * address: sign in again (a kept user or the first start), else a second account.
 */
internal fun knownServerEntry(kind: ServerKind, address: String?, user: String?, firstStart: Boolean = false): de.paulherter.swiftly.rustcore.LoginFlowEntry? = when {
    kind == ServerKind.Plex || address.isNullOrEmpty() -> null
    firstStart || !user.isNullOrEmpty() ->
        de.paulherter.swiftly.rustcore.LoginFlowEntry.SignInAgain(user.orEmpty(), address, kind.toCore())
    else -> de.paulherter.swiftly.rustcore.LoginFlowEntry.AddAccount(address, kind.toCore())
}
