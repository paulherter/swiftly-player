package de.paulherter.swiftly

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.IBinder
import android.os.StatFs
import android.os.SystemClock
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.rustcore.DownloadFollow
import de.paulherter.swiftly.rustcore.DownloadImage
import de.paulherter.swiftly.rustcore.DownloadOrphans
import de.paulherter.swiftly.rustcore.DownloadRequest
import de.paulherter.swiftly.rustcore.DownloadWatchState
import de.paulherter.swiftly.rustcore.DownloadsIntent
import de.paulherter.swiftly.rustcore.DownloadsVm
import de.paulherter.swiftly.rustcore.host.AndroidDownloadHost
import de.paulherter.swiftly.shared.Texts
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.URL
import kotlin.coroutines.coroutineContext

/**
 * Counterpart of `DownloadItem` in the package: **the same JSON**, so the rules there can compute.
 * `created` stays the number Swift writes (seconds since 2001); it is only passed through here.
 */
data class DownloadItem(
    val id: String, val account: String, val art: String, val title: String,
    val series: String?, val seriesIdentifier: String?, val season: Int?, val episode: Int?,
    val runtimeTicks: Long?, val container: String?, val source: String?, val bytes: Long,
    val loaded: Long, val state: String, val reason: String?, val watched: Boolean,
    val created: Double, val stillOnTheServer: Boolean,
    /** Raw value of `DownloadQuality`; `null` means original. */
    val quality: String? = null,
    /**
     * Offline data, all three computed by the package and only passed through here; if they are missing
     * on save, they are lost. `sections` stays the raw JSON array (`null`: never asked), `recent`
     * like `created` the number Swift writes.
     */
    val sections: String? = null,
    val pointTicks: Long? = null,
    val recent: Double? = null,
    /** Stream index of the one audio track the server builds into the file; `null`: every track. */
    val audioIndex: Int? = null,
    /** Language key of that track, handed on to the next episode. */
    val audioLanguage: String? = null,
    /** The watched episode this one replaces once it has arrived (smart downloads). */
    val replaces: String? = null,
    /** Watched to the end, successor not looked up yet. */
    val nextPending: Boolean? = null,
    /** Codec of the video track of the loaded file (`bildcodec`); passed through so the core keeps it. */
    val videoCodec: String? = null,
) {
    /**
     * Account and id, plus the container extension so VLC guesses the demuxer. Must match
     * `DownloadItem.fileName` in the package (the core looks the file up under this name); all parts
     * come from the server and go through [Pfadteil].
     */
    val fileName: String get() = "${PathPart.safe(account)}-${PathPart.safe(id)}" +
        (PathPart.suffix(container)?.let { ".$it" } ?: "")
    /** Transcoded by the server: `bytes` is an estimate until the end. */
    val converted: Boolean get() = quality != null && quality != "original"
    /** Built by the server (converted or cut to one audio track): the size is an estimate and there is no `Range`. */
    val streamed: Boolean get() = converted || audioIndex != null
    /** Like `DownloadItem.share`: an estimate never quite reaches full before the end. */
    val share: Double? get() = if (bytes > 0) (loaded.toDouble() / bytes).coerceIn(0.0, 1.0)
        .let { if (streamed && state != "fertig") it.coerceAtMost(0.99) else it } else null

    fun json(): JSONObject = JSONObject().apply {
        put("id", id); put("konto", account); put("art", art); put("titel", title)
        putOpt("serie", series); putOpt("serienId", seriesIdentifier); putOpt("staffel", season); putOpt("folge", episode)
        putOpt("laufzeitTicks", runtimeTicks); putOpt("container", container); putOpt("quelle", source)
        put("bytes", bytes); put("geladen", loaded); put("stand", state); putOpt("grund", reason)
        put("gesehen", watched); put("angelegt", created); put("nochAufDemServer", stillOnTheServer)
        putOpt("qualitaet", quality)
        sections?.let { put("abschnitte", JSONArray(it)) }
        putOpt("stelleTicks", pointTicks); putOpt("zuletzt", recent)
        putOpt("tonIndex", audioIndex); putOpt("tonSprache", audioLanguage); putOpt("ersetzt", replaces)
        putOpt("naechsteOffen", nextPending); putOpt("bildcodec", videoCodec)
    }

    /** Where the list starts playing (`DownloadItem.resumeFrom`); `null` means from the start. */
    val resumeFrom: Double? get() = KernRules.downloadResumeFrom(json().toString()).takeIf { it > 0 }

    /** Takes over the watch state from another state of the same item; the core computed it. */
    fun withWatchState(from: DownloadItem) = copy(watched = from.watched, pointTicks = from.pointTicks, recent = from.recent)

    companion object {
        fun read(o: JSONObject) = DownloadItem(
            o.getString("id"), o.getString("konto"), o.getString("art"), o.getString("titel"),
            o.fieldText("serie"), o.fieldText("serienId"), o.optInt("staffel").takeIf { o.has("staffel") && !o.isNull("staffel") },
            o.optInt("folge").takeIf { o.has("folge") && !o.isNull("folge") },
            o.optLong("laufzeitTicks").takeIf { o.has("laufzeitTicks") && !o.isNull("laufzeitTicks") },
            o.optString("container").takeIf { o.has("container") && !o.isNull("container") },
            o.optString("quelle").takeIf { o.has("quelle") && !o.isNull("quelle") },
            o.optLong("bytes"), o.optLong("geladen"), o.getString("stand"),
            o.optString("grund").takeIf { o.has("grund") && !o.isNull("grund") },
            o.optBoolean("gesehen"), o.optDouble("angelegt", 0.0), o.optBoolean("nochAufDemServer", true),
            o.fieldText("qualitaet"),
            o.optJSONArray("abschnitte")?.toString(),
            o.optLong("stelleTicks").takeIf { o.has("stelleTicks") && !o.isNull("stelleTicks") },
            o.optDouble("zuletzt").takeIf { o.has("zuletzt") && !o.isNull("zuletzt") },
            o.optInt("tonIndex").takeIf { o.has("tonIndex") && !o.isNull("tonIndex") },
            o.fieldText("tonSprache"), o.fieldText("ersetzt"),
            o.optBoolean("naechsteOffen").takeIf { o.has("naechsteOffen") && !o.isNull("naechsteOffen") },
            o.fieldText("bildcodec"))

        fun list(entries: List<DownloadItem>): String = JSONArray().apply { entries.forEach { put(it.json()) } }.toString()
    }
}

/**
 * The download manager of the app: **the core's `DownloadsVm` over [AndroidDownloadHost]**, with the old public surface so
 * the Compose screens did not change. The queue, the rules (one at a time, Wi-Fi only, space, next episode, replaced
 * episode, watch state, sections) and the list file are the core's; this class feeds it what only Android knows (network,
 * the two settings, the account) and turns its list into the [DownloadItem]s the screens read.
 *
 * Same files as before: `files/Downloads`, `<account>-<id>.<ext>` and `.teil`, images `<account>-<id>.jpg`, the index
 * `liste.json` (the core's `downloads.list` key lands there through `DownloadIndexStore`, see [RustKern]), so a build with
 * the old manager and this one read each other's downloads.
 */
class DownloadManager(private val app: SwiftlyApplication) {
    val folder = File(app.filesDir, "Downloads").apply { mkdirs() }

    /** The items of the current account. */
    val entries = mutableStateOf<List<DownloadItem>>(emptyList())
    /** Finished files no entry claims (u2-1b): offered again, or listed for "Unbekannte Dateien entfernen". */
    val orphans = mutableStateOf(DownloadOrphans(0uL, emptyList(), emptyList()))
    /** Counts the images that came in: a row whose file was not there yet looks again (`rememberRowImage`). */
    val imagesArrived = mutableIntStateOf(0)
    /** Any network at all, for "Waiting for network" and "No network". */
    val network = mutableStateOf(true)
    /**
     * Taken immediately from the current network, not `true` until the first callback. With `true`, a waiting download
     * started on mobile data at launch and the callback stopped it again right away.
     */
    private var wLAN = false
    @Volatile private var account = ""
    private var accountClient = false

    /** Titles whose subtitle fetch met a silent server. */
    internal val subtitleDebts = SubtitleDebts()
    val subtitlesWait: Boolean get() = subtitleDebts.wait(entries.value.map { it.id })

    private val run = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    /** One thread keeps the commands to the core in order. */
    private val io = Dispatchers.IO.limitedParallelism(1)
    private val hooks = AppDownloadHooks(app)
    private val host = AndroidDownloadHost(folder, hooks)
    private val ready = CompletableDeferred<DownloadsVm>()
    private var sentWlanRule: Boolean? = null
    private var sentNextAuto: Boolean? = null
    private var knownSignature = ""
    private var serviceId: String? = null
    private var reportedAround = 0L
    private val estimated = HashSet<String>()

    init {
        val connection = app.getSystemService(ConnectivityManager::class.java)
        runCatching {
            // Without any network at launch the callback below never comes: "no network" is read here, or it stayed unknown until one appeared.
            val now = connection.getNetworkCapabilities(connection.activeNetwork)
            wLAN = now != null && isWLAN(now)
            if (now == null) { network.value = false; send(DownloadsIntent.NetworkChanged(false, true)) }
        }
        runCatching {
            connection.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(n: Network, c: NetworkCapabilities) {
                    val wlan = isWLAN(c)
                    run.launch { network.value = true; wLAN = wlan; send(DownloadsIntent.NetworkChanged(wlan, false)); coreReport() }
                }
                override fun onLost(n: Network) { run.launch { network.value = false; wLAN = false; send(DownloadsIntent.NetworkChanged(false, true)); coreReport() } }
            })
        }
        run.launch(io) {
            val marks = app.getSharedPreferences("swiftly-downloads", android.content.Context.MODE_PRIVATE)
            if (!marks.getBoolean(ReopenedSubtitles.DONE, false) && ReopenedSubtitles.run(folder))
                marks.edit().putBoolean(ReopenedSubtitles.DONE, true).apply()
            val vm = runCatching {
                app.rk.core().downloadsVm(host, Texts.language, app.settings.onlyOverWLAN, app.settings.loadNextEpisode)
            }.onFailure { AppLog.writeOut("[Download] Kern startet nicht: ${it.message}"); ready.completeExceptionally(it) }.getOrNull() ?: return@launch
            sentWlanRule = app.settings.onlyOverWLAN; sentNextAuto = app.settings.loadNextEpisode
            host.onImage = { run.launch { imagesArrived.intValue++ } }
            host.sink = { runCatching { vm.send(it) }.onFailure { e -> AppLog.writeOut("[Download] ${e.message}") } }
            ready.complete(vm)
            var seen = vm.version()
            refresh(vm)
            while (true) {
                val change = runCatching { vm.changed(seen) }.getOrNull() ?: break
                seen = change.version
                refresh(vm)
            }
        }
    }

    // Ethernet counts like Wi-Fi: both are free.
    private fun isWLAN(c: NetworkCapabilities) =
        c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || c.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)

    /** Commands go to the core in order, off the main thread; a command it refuses (unknown item, wrong state) is only logged. */
    private fun send(vararg intents: DownloadsIntent) {
        run.launch(io) {
            val vm = runCatching { ready.await() }.getOrNull() ?: return@launch
            for (i in intents) runCatching { vm.send(i) }.onFailure { AppLog.writeOut("[Download] ${it.message}") }
        }
    }

    private fun sendSynced(vararg intents: DownloadsIntent) = send(*(syncSettings() + intents))

    // ---- the list the screens read ----------------------------------------------------------------------------------

    private fun refresh(vm: DownloadsVm) {
        runCatching { vm.orphans() }.getOrNull()?.let { found -> run.launch { if (found != orphans.value) orphans.value = found } }
        val list = runCatching {
            val a = JSONArray(String(vm.itemsJson()))
            // What waits, is paused or failed has exactly what is in its `.teil` file (the old manager read it the same way);
            // the core only knows the last progress it was told.
            (0 until a.length()).map { DownloadItem.read(a.getJSONObject(it)) }.map { p ->
                if (p.state == "wartet" || p.state == "angehalten" || p.state == "fehler") part(p).takeIf { it.exists() }?.let { p.copy(loaded = it.length()) } ?: p else p
            }
        }.getOrNull() ?: return
        run.launch { show(list) }
    }

    /** [all]: what the core listed. A list read just before a switch comes late: only the titles of the person in front count. */
    internal fun show(all: List<DownloadItem>) {
        val list = all.filter { it.account == account }
        val before = entries.value
        entries.value = list
        // The legacy estimator of the progress rows (`DownloadsPage`) follows what the core reports.
        val now = SystemClock.elapsedRealtime()
        val loading = list.firstOrNull { it.state == "laedt" }
        for (p in list) {
            if (p.state == "laedt") { KernRules.downloadEstimatorReport(p.id, p.loaded, p.bytes); estimated += p.id }
            else if (p.id in estimated) {
                estimated -= p.id
                if (p.state == "fertig") KernRules.downloadEstimatorForget(p.id) else KernRules.downloadEstimatorHalt(p.id)
            }
        }
        (estimated - list.map { it.id }.toSet()).forEach { KernRules.downloadEstimatorForget(it); estimated -= it }
        // The foreground service keeps the process alive while something loads.
        if (loading == null) { if (serviceId != null) { serviceId = null }; DownloadService.from(app) }
        else {
            if (serviceId != loading.id) { serviceId = loading.id; DownloadService.an(app, loading.title, loading.share) }
            else if (now - reportedAround > 1500) { reportedAround = now; DownloadService.report(app, loading.title, loading.share) }
        }
        val signature = list.joinToString("|") { "${it.id}:${it.state}:${it.watched}:${it.pointTicks}:${it.recent}:${it.sections != null}:${it.nextPending}" }
        if (before.isEmpty() && list.isEmpty()) return
        if (signature != knownSignature) { knownSignature = signature; coreReport() }
    }

    /**
     * The Swift core (still the player's) needs the list for "Next episode", chapters and watch state without a server
     * (`playbackFromTheSlab`). Goes when the player group is on the Rust core.
     */
    private fun coreReport() {
        runCatching { app.rk.downloadsKnown(DownloadItem.list(entries.value), folder.path, !network.value) }
    }

    private fun part(p: DownloadItem) = File(folder, p.fileName + ".teil")
    fun imageFile(identifier: String) = File(folder, "${PathPart.safe(account)}-${PathPart.safe(identifier)}.jpg")

    fun mayLoad(): Boolean = KernRules.downloadMayLoad(wLAN, app.settings.onlyOverWLAN)

    fun free(): Long = runCatching { StatFs(folder.path).availableBytes }.getOrDefault(0L)
    fun total(): Long = runCatching { StatFs(folder.path).totalBytes }.getOrDefault(0L)

    /** After sign-in, what belongs to this account applies. A running item of the old one stops (the core does that). */
    fun accountSet(new: String) {
        val client = app.rk.account() != null
        if (new == account && client == accountClient) return
        // The core's list for the new account comes a moment later: until then nobody's titles, not the ones of the person before.
        val other = new != account
        account = new; accountClient = client
        if (other) show(emptyList())
        send(DownloadsIntent.SignIn(new.ifEmpty { null }, client))
    }

    fun entries(id: String): DownloadItem? = entries.value.firstOrNull { it.id == id }

    fun file(id: String): File? = entries(id)?.takeIf { it.state == "fertig" }?.let { File(folder, it.fileName) }?.takeIf { it.exists() }

    /** The entry as the list's JSON object (for the successor lookup). */
    fun itemJson(id: String): String? = entries(id)?.json()?.toString()

    /** New items into the queue; what is already there is not added again. Images load too. */
    fun insert(newOne: List<DownloadItem>, images: Map<String, String>) {
        val fresh = newOne.filter { n -> entries.value.none { it.id == n.id } }
        if (fresh.isEmpty()) return
        // The header image keys of the screens (`<series>-kopf`) are the core's `kopf:<series>`.
        val more = images.map { (key, url) -> DownloadImage(if (key.endsWith("-kopf")) "kopf:" + key.removeSuffix("-kopf") else key, url) }
        sendSynced(DownloadsIntent.Start(fresh.map { it.request() }, more, false))
    }

    /** Starts items that came as the core's own request (the Plex successor, see [AppDownloadHooks]). */
    fun insertRaw(item: DownloadItem, image: String?) =
        send(DownloadsIntent.Start(listOf(item.request()), listOfNotNull(image?.let { DownloadImage(item.id, it) }), false))

    /** Does not load what is already there; only a fully loaded file is moved into place. */
    private fun imageSafe(target: File, address: String): Boolean {
        if (target.exists()) return true
        return runCatching {
            val real = HeldPicture.real(address)
            val v = de.paulherter.swiftly.rustcore.host.RedirectWay.open(real, emptyMap(), own = ownHeadersFields(real)) { it.connectTimeout = 15000; it.readTimeout = 30000 }
            val new = File(target.path + ".neu")
            val went = v.responseCode in 200..299 && v.inputStream.use { on -> new.outputStream().use { on.copyTo(it) } } > 0
            v.disconnect()
            went && new.renameTo(target)
        }.getOrDefault(false)
    }

    /** Under this key the series page passes the large header image into `insert`. */
    fun headerId(seriesIdentifier: String) = "$seriesIdentifier-kopf"

    /**
     * **The series' header image at screen resolution** (mirrors `DownloadManager.headerImage`).
     * Poster and landscape images are sized for rows and looked stretched and soft in the header.
     */
    fun headerImage(seriesIdentifier: String): File? = imageFile(headerId(seriesIdentifier)).takeIf { it.exists() }

    /** For earlier downloads that lack it: fetched on the next open with network. */
    suspend fun headerImageCatchUp(seriesIdentifier: String, address: String): File? = withContext(Dispatchers.IO) {
        val target = imageFile(headerId(seriesIdentifier))
        if (imageSafe(target, address)) target else null
    }

    /** `ringTap`: one ring, one rule. Loaded items are removed only via the list. */
    fun paintTap(p: DownloadItem?, create: () -> Unit) {
        when (p?.state) {
            null -> create()
            "laedt" -> halt(p.id)
            "angehalten", "fehler", "wartet" -> resume(p.id)
        }
    }

    fun halt(id: String) = send(DownloadsIntent.Pause(id))

    fun resume(id: String) {
        // Same as before: loaded or loading items stay what they are.
        if (entries(id)?.state.let { it == "fertig" || it == "laedt" }) return
        sendSynced(DownloadsIntent.Resume(id))
    }

    /** Running ones cancel, file and own image go; the series poster only with the last episode. */
    fun remove(ids: Collection<String>) = send(DownloadsIntent.Delete(ids.toList()))

    fun allRemove() = send(DownloadsIntent.DeleteAll)

    /** Fetch the offered titles from the server and hand them back as finished downloads. */
    fun offerAgain() {
        val offers = orphans.value.offers
        if (offers.isEmpty()) return
        val asked = account
        run.launch(io) {
            val detail = app.rk.detail() ?: return@launch
            val answer = runCatching { JSONArray(detail.downloadItem(offers.map { it.id })) }.getOrNull() ?: return@launch
            val requests = (0 until answer.length()).mapNotNull { i ->
                val post = answer.getJSONObject(i).optJSONObject("posten") ?: return@mapNotNull null
                val item = runCatching { DownloadItem.read(post) }.getOrNull() ?: return@mapNotNull null
                val container = offers.firstOrNull { it.id == item.id }?.container ?: return@mapNotNull null
                item.copy(container = container).request()
            }
            // The answer belongs to the person who asked: after a switch nobody takes it.
            if (requests.isNotEmpty() && asked == account) send(DownloadsIntent.Reclaim(requests))
        }
    }

    /** Only ever called after the user confirmed in the dialog. */
    fun removeUnknownFiles() = send(DownloadsIntent.RemoveUnknownFiles)

    /** The two settings the core needs, when they changed since the last time it was told. */
    private fun syncSettings(): Array<DownloadsIntent> {
        val out = ArrayList<DownloadsIntent>()
        val wlanRule = app.settings.onlyOverWLAN
        if (sentWlanRule != null && sentWlanRule != wlanRule) out += DownloadsIntent.OnlyOverWlan(wlanRule)
        sentWlanRule = wlanRule
        val nextAuto = app.settings.loadNextEpisode
        if (sentNextAuto != null && sentNextAuto != nextAuto) out += DownloadsIntent.NextAuto(nextAuto)
        sentNextAuto = nextAuto
        return out.toTypedArray()
    }

    /** After every change, every network change and at launch (also after a change of the two settings). */
    fun tick() = sendSynced(DownloadsIntent.Tick)

    /** What the stops changed in the watch state (`Kern.stoppsProcess`), with and without network. */
    fun watchStateAdopt(new: List<DownloadItem>) {
        if (new.isEmpty()) return
        // A stop is a position on this device: the core's `PlaybackRemembered` records it the same way the stop rule did
        // (watched at the end, position between five and ninety percent) and queues the next episode when the rule wants it.
        sendSynced(*new.map { p ->
            val ticks = if (p.watched && (p.runtimeTicks ?: 0) > 0) p.runtimeTicks!! else p.pointTicks ?: 0L
            DownloadsIntent.PlaybackRemembered(p.id, ticks, (p.recent ?: 0.0) + APPLE_EPOCH)
        }.toTypedArray())
    }

    /** The current account's items as JSON, for the core. */
    fun listJson(): String = DownloadItem.list(entries.value)

    private suspend fun followFetch(ids: List<String>): DownloadFollow? =
        runCatching { app.rk.plexDetail()?.downloadFollowFetch(ids) ?: app.rk.detail()?.downloadFollowFetch(ids) }.getOrNull()

    /** The server says nothing at all, not even whether it has [id]. */
    internal suspend fun serverSilent(id: String): Boolean = followFetch(listOf(id)) == null

    /** Watch state and "still on the server": after every connect, only with a response. */
    suspend fun follow() {
        val own = entries.value
        if (own.isEmpty()) return
        val answer = followFetch(own.map { it.id })
        // No answer: everything stays as it was (on the road no server answers, and every title would read "gone").
        if (answer == null) return
        sendSynced(DownloadsIntent.ServerFollow(answer.available, answer.states), DownloadsIntent.SectionsCatchUp, DownloadsIntent.SmartCatchUp)
    }

    /** Missing subtitles and intro sections of finished downloads. A fetch under way stays the only one. */
    fun sectionsCatchUp() { if (!subtitleDebts.busy) sendSynced(DownloadsIntent.SectionsCatchUp) }

    /** Pick up what could not be looked up yet. Called on contact with the server. */
    fun smartCatchUp() = sendSynced(DownloadsIntent.SmartCatchUp)

    companion object {
        /** Seconds between 1970 and 2001, the epoch of the numbers in `liste.json`. */
        const val APPLE_EPOCH = 978307200.0
    }
}

/** A [DownloadItem] as the core's request to queue it. `created` is Unix seconds there. */
internal fun DownloadItem.request() = DownloadRequest(
    id, account, art == "folge", title, series, seriesIdentifier, season?.toLong(), episode?.toLong(), runtimeTicks, container, source,
    bytes, created + DownloadManager.APPLE_EPOCH, null, quality, audioIndex?.toLong(), audioLanguage, videoCodec, replaces)

/**
 * **Keeps the download alive** while the app is in the background; counterpart of the `URLSession`
 * background session. The download itself runs in `DownloadManager`.
 */
class DownloadService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val n = postDirection(this, intent?.getStringExtra("titel").orEmpty(), intent?.getDoubleExtra("anteil", -1.0) ?: -1.0)
        // **Can throw** (Android 14+): once the `dataSync` budget is used up, the system refuses; uncaught,
        // the app crashed. The download itself keeps running without the service.
        val front = runCatching {
            if (Build.VERSION.SDK_INT >= 29) startForeground(NUMBER, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            else startForeground(NUMBER, n)
        }.onFailure { AppLog.writeOut("[Dienst] Download nicht im Vordergrund: ${it.javaClass.simpleName}") }.isSuccess
        if (opened > 0) opened--
        // `aus()` came before this call: only now, after `startForeground`, may the service end.
        // With `startId`: if another start is pending, the service stays for its `startForeground`.
        if (!running || !front) { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf(startId) }
        return START_NOT_STICKY
    }

    /**
     * **Android 15: `dataSync` may run in the foreground for six hours a day at most.** After that the
     * system calls here and kills the app if the service does not end within seconds
     * (`ForegroundServiceDidNotStopInTimeException`); reachable with a long season overnight. The
     * service ends; the download continues as long as Android lets the app live, and otherwise waits
     * for the next start (`read()`).
     */
    override fun onTimeout(startId: Int, fgsType: Int) {
        AppLog.writeOut("[Dienst] Download-Frist abgelaufen, Dienst endet")
        running = false
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    companion object {
        private const val Channel = "downloads"
        private const val NUMBER = 2
        private var running = false
        /**
         * Started services whose `onStartCommand` is still pending. Every `startForegroundService` needs
         * its own `startForeground`, also on an already running service (next queued download).
         */
        private var opened = 0

        private fun postDirection(k: Context, title: String, share: Double): Notification {
            val handler = k.getSystemService(NotificationManager::class.java)
            // Every time, not only once: creating an existing channel again just renames it to the current language.
            handler.createNotificationChannel(NotificationChannel(Channel, translated("Downloads"), NotificationManager.IMPORTANCE_LOW))
            val open = PendingIntent.getActivity(k, 1, Intent(k, MainActivity::class.java),
                                                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            return Notification.Builder(k, Channel)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentTitle(title)
                .setProgress(1000, (share.coerceAtLeast(0.0) * 1000).toInt(), share < 0)
                .setContentIntent(open)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .build()
        }

        fun an(k: Context, title: String, share: Double?) {
            // A foreground service may not always start from the background; the download then runs anyway.
            runCatching {
                k.startForegroundService(Intent(k, DownloadService::class.java)
                    .putExtra("titel", title).putExtra("anteil", share ?: -1.0))
                running = true
                opened++
            }.onFailure { AppLog.writeOut("[Dienst] Download-Dienst nicht gestartet: ${it.javaClass.simpleName}") }
        }

        fun report(k: Context, title: String, share: Double?) {
            if (!running) return
            // Without notification permission (denied, Android 13+) the download continues silently.
            if (android.os.Build.VERSION.SDK_INT >= 33 && androidx.core.content.ContextCompat.checkSelfPermission(k,
                    android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) return
            runCatching { k.getSystemService(NotificationManager::class.java).notify(NUMBER, postDirection(k, title, share ?: -1.0)) }
        }

        fun from(k: Context) {
            if (!running) return
            running = false
            // If it ends before `startForeground`, Android kills the app
            // (ForegroundServiceDidNotStartInTimeException); so the service ends in `onStartCommand`.
            if (opened == 0) runCatching { k.stopService(Intent(k, DownloadService::class.java)) }
        }
    }
}

/**
 * A piece of a file name from server data, never a path out of the folder; same rule as `PathPart`
 * in the package (tested there). Real values (GUIDs, `mkv`, `mov,mp4,m4a`) stay unchanged.
 */
internal object PathPart {
    private val linkPiece = Regex("[a-z0-9]{1,8}")

    /** Letters, digits, `-` and `_` stay, everything else becomes `_`; empty becomes `_`. */
    fun safe(part: String): String = buildString {
        for (z in part) append(if (z in 'a'..'z' || z in 'A'..'Z' || z in '0'..'9' || z == '-' || z == '_') z else '_')
    }.ifEmpty { "_" }

    /** The extension: each part `[a-z0-9]{1,8}`, otherwise `null` (then no extension). */
    fun suffix(container: String?): String? {
        val c = container?.lowercase()?.takeIf { it.isNotEmpty() } ?: return null
        return c.takeIf { t -> t.split(',').all { linkPiece.matches(it) } }
    }
}
