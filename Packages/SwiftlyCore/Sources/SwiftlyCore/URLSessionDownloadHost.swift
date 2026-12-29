import Foundation
import enum JellyfinKit.AddressAccess

/// Where the downloads live on this device. **Exactly the places the Swift download manager used**
/// (`Application Support/Downloads`, the list file `liste.json`, `<file>.untertitel`, image names), so
/// downloads made by an older build keep working and the older build still reads what this one writes.
public enum DownloadFiles {
    /// Background session identifier. **Fixed and unique:** the system matches running transfers by it,
    /// and a new identifier would mean a restarted app no longer finds its running downloads.
    public static let sessionId = "de.paulherter.swiftly.downloads"

    /// The downloads folder; made when missing and **excluded from backup** (on the folder, not on each
    /// file, so a future file cannot forget it).
    public static func folder() -> URL {
        let files = FileManager.default
        let base =
            (try? files.url(
                for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true))
            ?? URL.temporaryDirectory
        var folder = base.appendingPathComponent("Downloads", isDirectory: true)
        if !files.fileExists(atPath: folder.path) {
            try? files.createDirectory(at: folder, withIntermediateDirectories: true)
        }
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
        return folder
    }

    /// The plain files directly in `folder` (no folders, no hidden entries) with their size on disk, sorted by name.
    /// Empty when it cannot be read.
    public static func files(in folder: URL) -> [DownloadFolderFile] {
        let keys: [URLResourceKey] = [.isRegularFileKey, .fileSizeKey]
        let found = try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles])
        return (found ?? [])
            .compactMap { url -> DownloadFolderFile? in
                guard let values = try? url.resourceValues(forKeys: Set(keys)), values.isRegularFile == true else { return nil }
                return DownloadFolderFile(name: url.lastPathComponent, bytes: Int64(values.fileSize ?? 0))
            }
            .sorted { $0.name < $1.name }
    }

    /// The folder of external subtitles of a media file. A separate folder, not next to the file: VLC loads
    /// subtitles named like the file by itself, so the same track would show twice.
    public static func subtitleFolder(to file: URL) -> URL {
        file.deletingLastPathComponent()
            .appendingPathComponent(file.lastPathComponent + ".untertitel", isDirectory: true)
    }

    /// Free space as the system would grant it to an important request (includes what it could purge).
    /// `0` on tvOS, which has no user storage and no downloads.
    public static func freeSpace() -> Int64 {
        #if os(tvOS)
        return 0
        #else
        let values = try? folder().resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return Int64(values?.volumeAvailableCapacityForImportantUsage ?? 0)
        #endif
    }
}

/// What went wrong with a transfer; the app turns it into the sentence the user reads.
public enum DownloadFailure: Sendable {
    /// The server answered with a status that is not a success (an expired login gives 401 and a body).
    case http(status: Int)
    case error(any Error)
}

/// The server-bound work of the host (everything that needs the signed-in client). The transfer layer
/// itself knows no server.
public struct DownloadHostHooks: Sendable {
    /// The file address for a title (`id`, media source, quality name, audio stream index).
    public var address: @Sendable (_ id: String, _ source: String?, _ quality: String, _ audioIndex: Int?) async throws -> URL
    /// Fetch the external subtitle files of a finished title next to its media file.
    public var subtitles: @Sendable (_ id: String, _ source: String?) async -> Bool
    /// The intro/credits sections of a finished title; `nil` when the server gave no answer.
    public var sections: @Sendable (_ id: String) async -> [PlayerSection]?
    /// The episodes of a series as the server's `Items` JSON and the landscape image address of the
    /// episode after `id`; `nil` when no answer came (stays pending).
    public var successor: @Sendable (_ id: String, _ seriesId: String) async -> (episodes: Data, image: String?)?
    /// Adds the user's own headers (and anything else every request of the app carries).
    public var prepare: @Sendable (inout URLRequest) -> Void
    /// The readable sentence for a failure.
    public var failureText: @Sendable (DownloadFailure) -> String

    public init(
        address: @escaping @Sendable (String, String?, String, Int?) async throws -> URL,
        subtitles: @escaping @Sendable (String, String?) async -> Bool,
        sections: @escaping @Sendable (String) async -> [PlayerSection]?,
        successor: @escaping @Sendable (String, String) async -> (episodes: Data, image: String?)?,
        prepare: @escaping @Sendable (inout URLRequest) -> Void = { _ in },
        failureText: @escaping @Sendable (DownloadFailure) -> String
    ) {
        self.address = address
        self.subtitles = subtitles
        self.sections = sections
        self.successor = successor
        self.prepare = prepare
        self.failureText = failureText
    }
}

/// **The platform side of the downloads**: a URLSession background session that carries the transfers
/// the core asks for, the files in `DownloadFiles.folder()`, resume data, the free-space measure and the
/// server-bound extras (through `DownloadHostHooks`).
///
/// Why a background session: an 18 GB file cannot finish in the thirty seconds the system gives an app
/// in the background. `URLSessionConfiguration.background` hands the transfer to a system service that
/// keeps running after the app is terminated and relaunches the app when it finishes.
///
/// Everything the host learns goes back to the core as an intent, **from a task of its own, never from
/// inside a command** (the core holds its lock while it runs effects). The delegate is deliberately not
/// `@MainActor`: its callbacks come from the session's queue, and a main-actor delegate called from
/// there aborts under Swift 6.
public final class URLSessionDownloadHost: NSObject, DownloadHost, URLSessionDownloadDelegate, @unchecked Sendable {
    private let hooks: DownloadHostHooks
    private let lock = NSLock()
    /// Item id to its running (or adopted) transfers.
    private var tasks: [String: [URLSessionDownloadTask]] = [:]
    /// Transfers whose way is still being asked for (``DownloadWay``).
    private var asking: [Asking] = []
    private struct Asking { let parts: Parts; let resume: Data?; let run: Task<Void, Never> }
    private weak var model: DownloadsModel?
    private var wake: (@Sendable () -> Void)?
    private var progressHandler: (@Sendable (String, Int64, Int64) -> Void)?
    /// Tests only: another session than the app's, another folder, and who hears the intents.
    private let ownConfiguration: URLSessionConfiguration?
    private let folder: @Sendable () -> URL
    private let heard: (@Sendable (DownloadsIntent) -> Void)?

    public convenience init(hooks: DownloadHostHooks) {
        self.init(hooks: hooks, configuration: nil, folder: DownloadFiles.folder, heard: nil)
    }

    init(
        hooks: DownloadHostHooks, configuration: URLSessionConfiguration?, folder: @escaping @Sendable () -> URL,
        heard: (@Sendable (DownloadsIntent) -> Void)?
    ) {
        self.hooks = hooks
        ownConfiguration = configuration
        self.folder = folder
        self.heard = heard
        super.init()
    }

    /// Where the intents go. Set once, right after the model is made.
    @MainActor public func attach(_ model: DownloadsModel) {
        lock.withLock { self.model = model }
    }

    /// Running bytes per title (`id`, loaded, total), for an owner that shows per-title progress next to the
    /// core's list; the throttle is the owner's.
    public func onProgress(_ handler: @escaping @Sendable (String, Int64, Int64) -> Void) {
        lock.withLock { progressHandler = handler }
    }

    /// Called by the system when the session has delivered everything for a background wake-up.
    public func onWake(_ handler: @escaping @Sendable () -> Void) { lock.withLock { wake = handler } }

    lazy var session: URLSession = {
        if let ownConfiguration { return URLSession(configuration: ownConfiguration, delegate: self, delegateQueue: nil) }
        let configuration = URLSessionConfiguration.background(withIdentifier: DownloadFiles.sessionId)
        // Both on purpose: `isDiscretionary` would let the system defer the download to a good moment
        // (night, on power); whoever taps download wants it now. And `waitsForConnectivity` makes a
        // download wait in a dead zone instead of failing.
        configuration.isDiscretionary = false
        configuration.waitsForConnectivity = true
        // Cellular is decided by the core (`only over WLAN`), so the session allows both.
        configuration.allowsCellularAccess = true
        configuration.sessionSendsLaunchEvents = true
        return URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
    }()

    /// Create the session now (a background wake-up needs its delegate alive before anything else).
    public func start() { _ = session }

    private func emit(_ intent: DownloadsIntent) {
        heard?(intent)
        let target = lock.withLock { model }
        Task { @MainActor in try? target?.send(intent) }
    }

    // MARK: Task description (id, generation, file): everything hangs on the task because the callback
    // comes from the system and cannot reach the list.

    private static let separator = "\u{1F}"

    /// Last piece of a task that loads from another server than its title's.
    private static let elsewhereMark = "elsewhere"

    static func description(id: String, generation: Int64, file: String, elsewhere: Bool = false) -> String {
        ([id, String(generation), file] + (elsewhere ? [elsewhereMark] : [])).joined(separator: separator)
    }

    struct Parts: Equatable {
        let id: String
        /// `0` for a task from a version without generations.
        let generation: Int64
        let file: String
        /// The own server had sent this transfer to another one.
        var elsewhere = false
    }

    static func parts(_ text: String?) -> Parts? {
        var pieces = (text ?? "").components(separatedBy: separator)
        if pieces.count > 3, pieces.last == elsewhereMark {
            pieces.removeLast()
            var parts = parts(pieces.joined(separator: separator))
            parts?.elsewhere = true
            return parts
        }
        switch pieces.count {
        case 2 where !pieces[0].isEmpty:
            return Parts(id: pieces[0], generation: 0, file: pieces[1])
        case 3... where !pieces[0].isEmpty:
            guard let generation = Int64(pieces[1]) else {
                return Parts(id: pieces[0], generation: 0, file: pieces.dropFirst().joined(separator: separator))
            }
            return Parts(id: pieces[0], generation: generation, file: pieces.dropFirst(2).joined(separator: separator))
        default:
            return nil
        }
    }

    // MARK: What a stop means for the core
    // `transferRejected` fails the title at once; `transferFailed` without resume data is temporary and the core
    // waits and tries again (about eight minutes). The same split as the desktop transport.

    /// A non-success status: a busy server (408, 429, 5xx) is temporary, any other status is a refusal. From another server
    /// it says nothing about the title: its address may have run out, and the next try asks the own server for a new one.
    static func statusIntent(_ parts: Parts, status: Int, reason: String) -> DownloadsIntent {
        if status == 408 || status == 429 || (500...599).contains(status) || parts.elsewhere {
            return .transferFailed(id: parts.id, generation: parts.generation, file: parts.file, reason: reason, resume: nil)
        }
        return .transferRejected(id: parts.id, generation: parts.generation, file: parts.file, reason: reason)
    }

    /// An error of the task: a disk that cannot be written and an address that is no address are refusals, every
    /// other error (the network) is temporary and keeps its resume data.
    static func errorIntent(_ parts: Parts, error: NSError, reason: String, resume: Data?) -> DownloadsIntent {
        let diskCodes = [NSFileWriteOutOfSpaceError, NSFileWriteNoPermissionError, NSFileWriteVolumeReadOnlyError]
        let refusedAddress = [URLError.badURL.rawValue, URLError.unsupportedURL.rawValue]
        let refused =
            (error.domain == NSCocoaErrorDomain && diskCodes.contains(error.code))
            || (error.domain == NSURLErrorDomain && refusedAddress.contains(error.code))
        if refused {
            return .transferRejected(id: parts.id, generation: parts.generation, file: parts.file, reason: reason)
        }
        return .transferFailed(id: parts.id, generation: parts.generation, file: parts.file, reason: reason, resume: resume)
    }

    /// The question before a transfer got no answer that shows its way. The server saying no to the title itself is a refusal as
    /// ever; anything else (a 405, a busy server) is temporary: the core asks again later.
    static func unclearIntent(_ parts: Parts, status: Int, reason: String, resume: Data?) -> DownloadsIntent {
        if [401, 403, 404, 410].contains(status) { return statusIntent(parts, status: status, reason: reason) }
        return .transferFailed(id: parts.id, generation: parts.generation, file: parts.file, reason: reason, resume: resume)
    }

    // MARK: DownloadHost

    public func startTransfer(id: String, generation: Int64, file: String, address: String, resume: Data?) {
        guard let url = URL(string: address) else {
            let parts = Parts(id: id, generation: generation, file: file)
            emit(Self.errorIntent(parts, error: URLError(.badURL) as NSError, reason: hooks.failureText(.http(status: 0)), resume: nil))
            return
        }
        var request = URLRequest(url: url)
        hooks.prepare(&request)
        let parts = Parts(id: id, generation: generation, file: file)
        guard DownloadWay.carriesAccess(request) else {
            // Resume data carries the headers of the first request.
            let task = resume.map { session.downloadTask(withResumeData: $0) } ?? session.downloadTask(with: request)
            task.taskDescription = Self.description(id: id, generation: generation, file: file)
            lock.withLock { tasks[id, default: []].append(task) }
            task.resume()
            return
        }
        // A background session follows a redirect without asking. So the way is asked for first, and each server gets the request
        // made for it. The same with resume data: the core sends the own server's address along. Not asked again is a transfer the system still has (`resumeTransfer`, a
        // restart of the app): it goes on inside the session.
        ask(request, parts, resume: resume)
    }

    private func ask(_ request: URLRequest, _ parts: Parts, resume: Data?) {
        let awake = Self.stayAwake()
        // Held until the run is listed: it must find itself there when it is done.
        lock.withLock {
            let run = Task { [weak self] in
                defer { awake.signal() }
                let way = await DownloadWay.find(request)
                guard let self, !Task.isCancelled else { return }
                switch way {
                case .own:
                    self.answered(parts, own: request.url) { self.task(for: request, asked: request, resume: resume) }
                case .elsewhere(let address):
                    self.answered(parts, own: request.url) { self.task(for: URLRequest(url: address), asked: request, resume: resume) }
                case .unclear(let status):
                    guard self.done(parts) else { return }
                    self.emit(Self.unclearIntent(
                        parts, status: status, reason: self.hooks.failureText(.http(status: status)), resume: resume))
                case .failed(let error):
                    guard self.done(parts) else { return }
                    self.emit(Self.errorIntent(
                        parts, error: error as NSError, reason: self.hooks.failureText(.error(error)), resume: resume))
                }
            }
            asking.append(Asking(parts: parts, resume: resume, run: run))
        }
    }

    /// The next title of the list often starts while the system has woken the app for a moment: without this the app would be
    /// frozen before the question is answered, and the title would wait until the app is opened. Ends with a signal.
    private static func stayAwake() -> DispatchSemaphore {
        let over = DispatchSemaphore(value: 0)
        #if !os(macOS)
        ProcessInfo.processInfo.performExpiringActivity(withReason: "Download") { expired in
            // Called a second time when the time is up: that ends the wait of the first call.
            if expired { over.signal() } else { over.wait() }
        }
        #endif
        return over
    }

    /// Starts what `make` gives, unless the core has stopped the transfer meanwhile.
    private func answered(_ parts: Parts, own: URL?, make: () -> URLSessionDownloadTask) {
        let task = make()
        // Asked of the task: resume data may lead elsewhere although the own server answers itself by now.
        let elsewhere = if let own, let goal = task.currentRequest?.url { !RedirectGuard.sameServer(own, goal) } else { false }
        task.taskDescription = Self.description(id: parts.id, generation: parts.generation, file: parts.file, elsewhere: elsewhere)
        let goes = lock.withLock { () -> Bool in
            guard let i = asking.firstIndex(where: { $0.parts == parts }) else { return false }
            asking.remove(at: i)
            // In one step with the removal: a stop finds the transfer in one of the two lists.
            tasks[parts.id, default: []].append(task)
            return true
        }
        if goes {
            task.resume()
        } else {
            task.taskDescription = nil
            task.cancel()
        }
    }

    private func done(_ parts: Parts) -> Bool {
        lock.withLock {
            guard let i = asking.firstIndex(where: { $0.parts == parts }) else { return false }
            asking.remove(at: i)
            return true
        }
    }

    /// Goes on from `resume` if its requests are the ones this server would get now; else from the start.
    /// `asked` is the request to the own server.
    private func task(for request: URLRequest, asked: URLRequest, resume: Data?) -> URLSessionDownloadTask {
        guard let resume else { return session.downloadTask(with: request) }
        let task = session.downloadTask(withResumeData: resume)
        let clean = [task.originalRequest, task.currentRequest].allSatisfy { old in
            guard let old else { return true }
            guard let from = asked.url, let to = old.url else { return false }
            let own = RedirectGuard.sameServer(from, to)
            if !own, AddressAccess.without(to, sentBy: asked) != to { return false }
            // Another server's address may have a token of its own: there only the headers count.
            guard own ? DownloadWay.carriesAccess(old) : DownloadWay.headersCarryAccess(old) else { return true }
            return own && request.url == from
        }
        if clean { return task }
        task.cancel()
        return session.downloadTask(with: request)
    }

    public func cancelTransfer(id: String, taskGeneration: Int64?, newGeneration: Int64, wantResumeData: Bool) {
        let matching = lock.withLock { () -> [URLSessionDownloadTask] in
            let all = tasks[id] ?? []
            let hit = all.filter { task in
                guard let wanted = taskGeneration else { return true }
                return Self.parts(task.taskDescription)?.generation == wanted
            }
            tasks[id] = all.filter { task in !hit.contains { $0 === task } }
            return hit
        }
        let asked = lock.withLock { () -> [Asking] in
            let hit = asking.filter { $0.parts.id == id && (taskGeneration == nil || $0.parts.generation == taskGeneration) }
            asking.removeAll { one in hit.contains { $0.parts == one.parts } }
            return hit
        }
        for one in asked {
            one.run.cancel()
            // Not begun yet: what was there of the title goes back as it came.
            if wantResumeData, let data = one.resume { emit(.resumeData(id: id, generation: newGeneration, data: data)) }
        }
        for task in matching {
            if wantResumeData {
                task.cancel { [weak self] data in
                    guard let data else { return }
                    self?.emit(.resumeData(id: id, generation: newGeneration, data: data))
                }
            } else {
                task.cancel()
            }
        }
    }

    public func resumeTransfer(id: String) {
        let suspended = lock.withLock { (tasks[id] ?? []).filter { $0.state == .suspended } }
        for task in suspended { task.resume() }
    }

    public func runningTransfers() -> [RunningTransferInfo] {
        #if DEBUG
        dispatchPrecondition(condition: .notOnQueue(.main))  // waits for the session: never on the main thread
        #endif
        // The answer is synchronous, the session's list is not: wait for it, briefly. The callback comes
        // on the session's queue, never the caller's.
        let done = DispatchSemaphore(value: 0)
        let found = Box<[URLSessionTask]>([])
        session.getAllTasks { all in
            found.value = all
            done.signal()
        }
        _ = done.wait(timeout: .now() + 3)
        var out: [RunningTransferInfo] = []
        for case let task as URLSessionDownloadTask in found.value
        where task.state == .running || task.state == .suspended {
            // The core reads the line itself and knows only the three pieces.
            let known = Self.parts(task.taskDescription)
            let line = known.flatMap { $0.elsewhere ? Self.description(id: $0.id, generation: $0.generation, file: $0.file) : nil }
            out.append(
                RunningTransferInfo(
                    description: line ?? task.taskDescription, suspended: task.state == .suspended,
                    bytesReceived: task.countOfBytesReceived))
            // Adopt it: the core may cancel or resume it later by id.
            if let parts = Self.parts(task.taskDescription) {
                lock.withLock {
                    if !(tasks[parts.id] ?? []).contains(where: { $0 === task }) { tasks[parts.id, default: []].append(task) }
                }
            }
        }
        return out
    }

    public func requestAddress(id: String, generation: Int64, source: String?, quality: String, audioIndex: Int64?) {
        let hooks = hooks
        Task { [weak self] in
            do {
                let url = try await hooks.address(id, source, quality.lowercased(), audioIndex.map(Int.init))
                self?.emit(.addressReady(id: id, generation: generation, address: url.absoluteString))
            } catch {
                // The old manager showed one sentence for every failure here; the core owns it.
                self?.emit(.addressFailed(id: id, generation: generation, reason: "Keine Adresse vom Server."))
            }
        }
    }

    public func deleteFile(kind: String, name: String) {
        let target = DownloadFiles.folder().appendingPathComponent(name)
        try? FileManager.default.removeItem(at: target)
    }

    public func fetchImage(name: String, url: String) {
        let target = DownloadFiles.folder().appendingPathComponent(name)
        guard !FileManager.default.fileExists(atPath: target.path), URL(string: url) != nil else { return }
        let hooks = hooks
        Task {
            // A Plex address may still wait for the server to prove itself.
            guard let address = (try? await settledPicture(address: url)).flatMap({ URL(string: $0) }) else { return }
            var request = URLRequest(url: address)
            hooks.prepare(&request)
            guard let data = await Self.picture(request), data.count > 0 else { return }
            try? data.write(to: target, options: .atomic)
        }
    }

    static func picture(_ request: URLRequest) async -> Data? {
        try? await URLSession.shared.data(for: request, delegate: RedirectGuard()).0
    }

    /// The core asks on sign-in which files lie in the folder; it sorts them and deletes nothing itself.
    public func listFolder() {
        emit(.folderListed(files: DownloadFiles.files(in: DownloadFiles.folder())))
    }

    public func measureSpace() {
        emit(.spaceChanged(bytes: DownloadFiles.freeSpace()))
    }

    public func fetchSubtitles(id: String, source: String?) {
        let hooks = hooks
        // The core counts the download as finished only after this answer; `false` makes it ask again later.
        Task { [weak self] in
            let ok = await hooks.subtitles(id, source)
            self?.emit(.subtitlesFetched(id: id, ok: ok))
        }
    }

    public func fetchSections(id: String) {
        let hooks = hooks
        Task { [weak self] in
            // No answer leaves the field empty; the core asks again on the next contact.
            guard let sections = await hooks.sections(id) else { return }
            self?.emit(.sectionsFetched(id: id, sections: sections))
        }
    }

    public func lookupSuccessor(id: String, seriesId: String) {
        let hooks = hooks
        Task { [weak self] in
            let answer = await hooks.successor(id, seriesId)
            self?.emit(
                .successorFound(
                    id: id, episodesJson: answer?.episodes, image: answer?.image, now: Date().timeIntervalSince1970))
        }
    }

    // MARK: URLSessionDownloadDelegate

    public func urlSession(
        _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
        totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
    ) {
        guard let parts = Self.parts(downloadTask.taskDescription) else { return }
        let observer = lock.withLock { progressHandler }
        observer?(parts.id, totalBytesWritten, max(0, totalBytesExpectedToWrite))
        emit(
            .transferProgress(
                id: parts.id, generation: parts.generation, file: parts.file, loaded: totalBytesWritten,
                total: max(0, totalBytesExpectedToWrite), now: Date.timeIntervalSinceReferenceDate))
    }

    public func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard let parts = Self.parts(downloadTask.taskDescription) else { return }
        // A status code is not success: an expired login answers 401 with a body, and that would land
        // here as a "finished file" of forty bytes.
        if let http = downloadTask.response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            emit(Self.statusIntent(parts, status: http.statusCode, reason: hooks.failureText(.http(status: http.statusCode))))
            return
        }
        // **The file must be moved here, not later.** The system deletes it as soon as this returns.
        let target = folder().appendingPathComponent(parts.file)
        try? FileManager.default.removeItem(at: target)
        let worked = (try? FileManager.default.moveItem(at: location, to: target)) != nil
        let size = (try? FileManager.default.attributesOfItem(atPath: target.path)[.size] as? Int64) ?? nil
        emit(
            .transferFinished(
                id: parts.id, generation: parts.generation, file: parts.file, worked: worked,
                realSize: worked ? size : nil))
    }

    public func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        if let parts = Self.parts(task.taskDescription) {
            lock.withLock { tasks[parts.id] = (tasks[parts.id] ?? []).filter { $0 !== task } }
            if let error = error as NSError? {
                let data = error.userInfo[NSURLSessionDownloadTaskResumeData] as? Data
                emit(Self.errorIntent(parts, error: error, reason: hooks.failureText(.error(error)), resume: data))
            }
        }
    }

    public func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        let handler = lock.withLock { wake }
        handler?()
    }
}

/// Where a download goes, asked with a small request before the background session gets it. Stops at the first step to
/// another server and gives its address.
///
/// Judged is the question, not the transfer: `willPerformHTTPRedirection` is called for default and ephemeral
/// sessions only; "tasks in background sessions automatically follow redirects" (Apple's documentation of that method).
enum DownloadWay {
    /// The own server has the file itself, or leads to itself.
    case own
    /// It leads to this address on another server.
    case elsewhere(URL)
    /// The own server led nowhere and did not give the file either, but this status.
    case unclear(status: Int)
    case failed(any Error)

    /// Whether `request` carries a sign-in or own headers, in its headers or in the address.
    static func carriesAccess(_ request: URLRequest) -> Bool { headersCarryAccess(request) || AddressAccess.isIn(request.url) }

    /// Whether the headers of `request` hold more than what every request says.
    static func headersCarryAccess(_ request: URLRequest) -> Bool {
        let plain = ["accept", "accept-encoding", "accept-language", "content-type", "if-range", "range", "user-agent"]
        return (request.allHTTPHeaderFields ?? [:]).contains { !plain.contains($0.key.lowercased()) || AddressAccess.isOwnHeader($0.key, $0.value) }
    }

    /// A server that cannot be reached is asked again until it answers or the run is cancelled: the background session would
    /// wait for it, too.
    static func find(_ request: URLRequest) async -> DownloadWay {
        var question = request
        question.cachePolicy = .reloadIgnoringLocalCacheData
        question.timeoutInterval = 30
        // A converted file starts being made with its first GET, so it is asked for with a HEAD. Not every server knows that one:
        // without a success the GET decides after all.
        let converted = URLComponents(string: request.url?.absoluteString ?? "")?.queryItems?
            .contains { $0.name.lowercased() == "static" && $0.value?.lowercased() == "false" } ?? false
        if converted {
            question.httpMethod = "HEAD"
        } else {
            question.setValue("bytes=0-0", forHTTPHeaderField: "Range")
        }
        var pause = 1
        while true {
            do {
                let (goal, status) = try await ask(question)
                if let goal { return .elsewhere(goal) }
                if (200...299).contains(status) { return .own }
                guard question.httpMethod == "HEAD" else { return .unclear(status: status) }
                question.httpMethod = "GET"
                question.setValue("bytes=0-0", forHTTPHeaderField: "Range")
            } catch {
                let away: [URLError.Code] = [
                    .cannotConnectToHost, .cannotFindHost, .dnsLookupFailed, .networkConnectionLost, .notConnectedToInternet, .timedOut,
                ]
                guard !Task.isCancelled, let code = (error as? URLError)?.code, away.contains(code) else { return .failed(error) }
                try? await Task.sleep(for: .seconds(pause))
                if Task.isCancelled { return .failed(error) }
                pause = min(pause * 2, 60)
            }
        }
    }

    /// Sends `question` and stops at the first step to another server: its address, or the status of the own one.
    static func ask(_ question: URLRequest) async throws -> (goal: URL?, status: Int) {
        let watch = Watch()
        // Only the head of the answer: a server that ignores the range would send the whole file.
        let (bytes, response) = try await URLSession.shared.bytes(for: question, delegate: watch)
        bytes.task.cancel()
        return (watch.goal, (response as? HTTPURLResponse)?.statusCode ?? 0)
    }

    private final class Watch: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
        private let lock = NSLock()
        private var found: URL?
        var goal: URL? { lock.withLock { found } }

        func urlSession(
            _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
            newRequest request: URLRequest
        ) async -> URLRequest? {
            guard let from = response.url, let to = request.url, !RedirectGuard.sameServer(from, to) else {
                return RedirectGuard.next(request, after: response, of: task)
            }
            let clean = AddressAccess.without(to, sentBy: task.originalRequest)
            lock.withLock { found = clean }
            return nil
        }
    }
}

private final class Box<Value>: @unchecked Sendable {
    var value: Value
    init(_ value: Value) { self.value = value }
}
