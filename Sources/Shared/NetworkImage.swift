import CoreGraphics
import ImageIO
import JellyfinKit
import OSLog
import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// An image from the network: fetched, **decoded off the main thread**,
/// cached and faded in.
///
/// Replaces `AsyncImage`, which had three problems:
///
/// 1. **It decodes on the main thread.** A grid of fifty tiles decodes fifty
/// images where drawing happens, which shows up as stutter when a page opens.
/// 2. **It caches nothing.** Every appearance reloads.
/// 3. **The fade-in never ran.** `.animation(value: image == nil)` was tied to a
/// value that never changed after creation, so images popped in hard.
///
/// Now `URLSession` fetches, `CGImageSourceCreateThumbnailAtIndex` with
/// `ShouldCacheImmediately` decodes in its own task where it bothers nobody,
/// and only the finished image comes back.

/// Carries a `CGImage` across a concurrency boundary. `CGImage` is immutable,
/// just not declared `Sendable`.
private struct ImageBox: @unchecked Sendable { let image: CGImage }

@MainActor
final class ImageCache {
    static let shared = ImageCache()
    #if DEBUG
    /// For measuring only; this line does not exist in release builds.
    static let imageLog = Logger(subsystem: "de.paulherter.swiftly", category: "bild")
    #endif

    /// Image and its memory cost: width times height times four bytes.
    private struct Record {
        let image: Image
        let byte: Int
        /// How long fetching and decoding took; for measurement only, otherwise unused.
        var fetch: Double = 0
        /// **Computation only**, without time spent in the gate.
        var transform: Double = 0
        /// **Waiting only**, for admission to decoding.
        ///
        /// Keeping the two apart matters. Reported decode time rose from 12 to 64 ms over
        /// six consecutive images, in order of arrival. That is the signature of a queue,
        /// not of work: six images in 64 ms is about 11 ms of real work each, the same load
        /// as before, just distributed differently. Folding both into one number makes
        /// every redistribution look like an improvement.
        var wait: Double = 0
        /// The decoded picture as the bitmap it is (for callers that need pixels, `loadCGImage`).
        var bitmap: CGImage?
    }

    /// Called on the main actor with the address and the decoded picture each time a picture was fetched and
    /// decoded (not for memory hits). Swiftly Music's cover tint feeder listens here; nothing else sets it.
    var onDecoded: ((URL, CGImage) -> Void)?

    private var known: [URL: Record] = [:]
    /// Pictures whose last fetch failed for a reason that can pass (no connection, a busy server), see ``mayComeBack(_:)``.
    private var missed: Set<URL> = []
    /// Profile pictures whose stored copy was already looked up this launch (once each, hit or miss).
    private var storedTried: Set<URL> = []
    private var railsEpisode: [URL] = []
    private var used = 0
    /// Runs already in flight. Without this a grid fetches the same image several
    /// times when it appears in two rows.
    private var ongoing: [URL: Task<Record?, Never>] = [:]
    /// URLs already split. `key(_:)` builds a `URLComponents`, filters and
    /// reassembles: cheap alone, but it runs per tile and per pass on the main thread.
    private var keyCache: [URL: URL] = [:]

    // MARK: The gate

    /// **How many images may be fetched at once.**
    ///
    /// Measured on device with 134 images: decoding averages 8 ms and is **2%** of
    /// the time. Everything else is fetching, and at peak **25 requests were in
    /// flight at once**.
    ///
    /// That is why a page feels slow although nothing is missing: twenty-five
    /// requests share one connection, all arrive **equally late**, and the page is
    /// empty until then. One row of eleven images arrived within twenty milliseconds,
    /// after a second each.
    ///
    /// A gate barely changes the total time; it changes **when the first image
    /// appears**. Four requests share the line by four instead of twenty-five, so the
    /// first four arrive about six times faster, and the page fills progressively
    /// instead of all at once.
    ///
    /// Four and not one: a single connection leaves the line idle between requests.
    /// Four and not twelve: then there would be no difference again.
    private static let concurrent = 4
    private var inRun = 0
    private var waiting: [CheckedContinuation<Void, Never>] = []

    // MARK: - The second gate, for decoding
    //
    // **The first orders the connection, this one the CPU.** The admission is
    // deliberately returned **before** decoding (the gate should order the line, not
    // the machine), which left decoding **unbounded**. On a cache hit the first gate
    // is not entered at all, so scrolling over already-fetched tiles ran any number
    // of decodes at once.
    //
    // Measured in a log while scrolling:
    //
    //     Bild 27 ms holen, 26 ms wandeln, 600 KB · Primary
    //     ... same line nine times in a row
    //
    // Nine different images (Jellyfin calls every poster "Primary"), all at the
    // same time, all with **26 ms**. The same image alone takes 3 to 12 ms. So the 26
    // is not the work but waiting for a core: nine `.userInitiated` tasks next to a
    // main thread that has **8.33 ms** per frame at 120 Hz. Occupied for three
    // frames, nine times in a row, that is severe frame drops while scrolling. It
    // also explains why animations feel smooth: nothing is loaded there.
    //
    // Two and not one: a single run leaves the other cores idle, and a poster should
    // not wait for its predecessor. Two and not eight: then the limit would mean
    // nothing again.
    private static let convertSimultaneously = 2
    private var whileConverting = 0
    private var waitingConvert: [CheckedContinuation<Void, Never>] = []
    /// For measurement only: how many were decoding at once.
    private var tipConvert = 0

    private func changeInLet() async {
        if whileConverting < Self.convertSimultaneously {
            whileConverting += 1
            tipConvert = max(tipConvert, whileConverting)
            return
        }
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            waitingConvert.append(continuation)
        }
        tipConvert = max(tipConvert, whileConverting)
    }

    private func changeInLetBack() {
        if waitingConvert.isEmpty {
            whileConverting -= 1
        } else {
            waitingConvert.removeFirst().resume()
        }
    }

    /// First come, first served. Tiles ask from top to bottom, so loading goes top
    /// to bottom too.
    private func admission() async {
        if inRun < Self.concurrent {
            inRun += 1
            return
        }
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            waiting.append(continuation)
        }
        // The slot was handed over to us on release; `inRun` stays.
    }

    private func inLetBack() {
        if waiting.isEmpty {
            inRun -= 1
        } else {
            waiting.removeFirst().resume()
        }
    }

    /// **A memory limit in bytes, not a count.**
    ///
    /// This used to be "240 images" and a "1600 point long edge", with a comment
    /// saying each platform must set them. Checked later: **no platform sets them.**
    /// The knob existed, nobody turned it, and the Mac values applied everywhere,
    /// exactly the case the comment warned about.
    ///
    /// It only surfaced when the iPhone build switched from `AsyncImage` to this
    /// cache. Before, little went through here and the number had no consequence.
    ///
    /// **A count is the wrong unit anyway.** 240 posters are something entirely
    /// different from 240 landscape images; counting images does not count what runs
    /// short. Now what a decoded image really occupies (width times height times four
    /// bytes) is measured and the limit is an amount of memory. That can be answered
    /// per platform, and the count follows.
    ///
    /// The amounts are **derived, not measured**: they sit so far below what the
    /// platform allows a foreground app that images can never be the reason it gets
    /// killed. What it really tolerates only a run with the memory tool on a device
    /// can say.
    static var cacheLimit: Int = {
        #if os(macOS)
        256 * 1024 * 1024   // A window can show many grids at once.
        #elseif os(tvOS)
        64 * 1024 * 1024    // Large tiles, tight memory: the narrowest case.
        #else
        96 * 1024 * 1024    // iPhone and iPad.
        #endif
    }()

    /// Longest edge when decoding: larger means sharper and more expensive. No
    /// upscaling: what the server delivers smaller stays smaller.
    static var edgesLength: Int = {
        #if os(macOS)
        1600
        #elseif os(tvOS)
        1200            // Tiles are large and the screen is far away.
        #else
        1200            // Also carries the landscape image at the top of an iPad page.
        #endif
    }()

    /// Pictures of the same source (same path and `tag`) that the memory holds in any size. The size is part of the key,
    /// so a caller that wants "this title's picture, whatever size is there" cannot ask `image(_:)` with its own size.
    func sameSource(as url: URL) -> [URL] {
        func tag(_ u: URL) -> String? {
            URLComponents(url: u, resolvingAgainstBaseURL: false)?.queryItems?.first { $0.name.lowercased() == "tag" }?.value
        }
        let wanted = tag(url)
        return known.keys.filter { $0.path == url.path && tag($0) == wanted }
    }

    func image(_ url: URL) -> Image? {
        let attribute = key(url)
        guard let present = known[attribute] else { return nil }
        recent(attribute)
        return present.image
    }

    /// **A hit moves to the end of the order**, so eviction removes the longest
    /// unused entry and not the longest stored one. Searched from the back, since
    /// what is currently shown is usually there.
    private func recent(_ attribute: URL) {
        guard railsEpisode.last != attribute,
              let i = railsEpisode.lastIndex(of: attribute) else { return }
        railsEpisode.remove(at: i)
        railsEpisode.append(attribute)
    }

    /// **The credential is not part of the image.** Every image URL carries
    /// `api_key`; after an account switch the same poster would suddenly have a
    /// different key and the whole cache would go cold at once: every tile refetched,
    /// and the old entries sit until they fall off the back. With 240 slots for two
    /// accounts that is half.
    ///
    /// A poster is the same image for both accounts, though: the server serves it
    /// under the same id, and `tag` (Jellyfin's fingerprint) stays in the key, so a
    /// changed version still shows up. Fetching uses the full path, caching omits
    /// the credential.
    ///
    /// Nothing needs discarding here: an image carries no watch state.
    private func key(_ url: URL) -> URL {
        if let present = keyCache[url] { return present }
        let new = computed(url)
        // It must not grow along: after two account switches the same images sit under
        // three URLs. Same limit as the images themselves, only in entries; a URL pair
        // costs next to nothing.
        if keyCache.count > 2_000 { keyCache.removeAll() }
        keyCache[url] = new
        return new
    }

    /// **Both spellings.** Jellyfin 12 dropped `api_key` and takes `ApiKey`; old
    /// servers accept both. Checking only the new one would leave old URLs with the
    /// credential in a cache that survives an account switch, and the same images
    /// would sit twice, once per account.
    /// **The computation lives in the package** (`ImageKey`), so Linux and
    /// Windows get it too.
    private func computed(_ url: URL) -> URL {
        URL(string: ImageKey.of(url)) ?? url
    }

    /// Starts a page head's picture ahead (finger-down on the tile that opens the page), in the size the head decodes at
    /// (`Picture` passes `height * 3.2`), so the page's own request finds it running or done instead of starting 0.5 s
    /// later. Nothing happens when it is in memory or on its way already.
    func warmHead(_ url: URL, height: CGFloat) {
        guard image(url) == nil else { return }
        let border = Int(height * 3.2)
        Task { _ = await load(url, preRank: true, border: border) }
    }

    /// `vorrang` skips the gate.
    ///
    /// **For the one image someone is actually waiting for.** On a detail page that is
    /// the banner at the top: it fills half the screen, and while it is missing the
    /// page looks unfinished no matter how many posters below are already there.
    /// Queuing it behind twenty tiles would turn the gate against its own purpose.
    ///
    /// It is exactly **one** per page. With more it would no longer be priority but
    /// abolishing the gate.
    /// `onDevice`: also store the image on the device and show it from there; see
    /// `DevicesStore`. Profile pictures only.
    /// **`border` says how large to decode.**
    ///
    /// Every image used to get the same edge length, 1200. For a hero image that is
    /// right; for a poster shown 112 points wide it is **twelve times** the memory:
    /// 800 x 1200 x 4 bytes is 3.8 MB per tile instead of 0.3.
    ///
    /// While only the visible rows were created, that just worked. Once the home page
    /// carried all rows, dozens of such tiles sat in memory at once (over sixty images
    /// in one second in the log), and the system killed the app (signal 9).
    ///
    /// Whoever knows the size an image is shown at passes it. Whoever does not still
    /// gets 1200.
    /// **Cold start**: loads these pictures (disk first, see `ImageStore`) into memory, all at once, and returns when they
    /// are there or after `limit` seconds, whichever comes first. What is late keeps loading and shows as usual.
    func warm(_ urls: [URL], limit: Double = 0.35) async {
        let wanted = urls.filter { image($0) == nil }
        guard !wanted.isEmpty else { return }
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            var open = true
            var left = wanted.count
            func finish() { if open { open = false; done.resume() } }
            for url in wanted {
                Task { @MainActor in
                    _ = await ImageCache.shared.load(url, border: 640)
                    left -= 1
                    if left == 0 { finish() }
                }
            }
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(limit))
                finish()
            }
        }
    }

    func load(_ url: URL, preRank: Bool = false, onDevice: Bool = false,
               border wished: Int? = nil) async -> Image? {
        let attribute = key(url)
        if let present = known[attribute] { recent(attribute); return present.image }
        if let run = ongoing[attribute] { return await run.value?.image }

        // **Read before the fork.** `edgesLength` belongs to the main actor; from the
        // detached task the access would be a jump across the isolation boundary, which
        // Swift 6 rightly rejects.
        let border = min(wished ?? Self.edgesLength, Self.edgesLength)
        // Posters and backgrounds on disk too, only with `tag`; see `ImageStore`.
        // Profile pictures have their own storage.
        let slab = onDevice ? nil : ImageStore.name(attribute)
        let run = Task<Record?, Never> { [self] in
            let begun = Date()
            let data: Data
            // The gate orders the connection; a disk hit needs none and so does not wait
            // in it.
            var admitted = false
            if let slab,
               let stored = await Task.detached(priority: .userInitiated, operation: {
                   ImageStore.read(slab, from: attribute)
               }).value {
                data = stored
            } else if onDevice,
                      // **Read off the main thread, like the posters above.** The profile picture
                      // was the only disk access still on the main thread, once per account when
                      // opening the account list.
                      let stored = await Task.detached(priority: .userInitiated, operation: {
                          DevicesStore.read(attribute)
                      }).value {
                // From the device, immediately, and freshly fetched in the background so a new
                // profile picture is there next time.
                data = stored
                Task.detached(priority: .utility) { await DevicesStore.refresh(url, attribute) }
            } else {
                let fetchedAnswer: (Data, URLResponse)
                do {
                    // Before the gate: an address that waits must not keep one of its places.
                    let request = try await URLRequest.settled(url)
                    if !preRank { await admission(); admitted = true }
                    fetchedAnswer = try await URLSession.shared.guardedData(for: request)
                } catch {
                    // Into the shared log (Profile -> "Share log"): an image that never comes must
                    // say why. Only the path, never the query, which carries the token.
                    if !(error is CancellationError), (error as? URLError)?.code != .cancelled {
                        AppLog.writeOut("Bild nicht geladen: \((error as? URLError)?.code.rawValue ?? -1) · \(url.path)")
                        if !url.isFileURL { missed.insert(attribute) }
                    }
                    if admitted { inLetBack() }
                    return nil
                }
                let (fetched, answer) = fetchedAnswer
                data = fetched
                let status = (answer as? HTTPURLResponse)?.statusCode
                let ok = status == 200
                if let status, PictureMiss.mayPass(status: status) { missed.insert(attribute) } else { missed.remove(attribute) }
                if !ok {
                    // 401 = the server or a proxy wants a login for images, 404 = the tag names no image.
                    AppLog.writeOut("Bild nicht geladen: HTTP \(status ?? -1) · \(url.path)")
                }
                if onDevice, ok {
                    Task.detached(priority: .utility) { DevicesStore.write(fetched, attribute) }
                }
                if let slab, ok {
                    Task.detached(priority: .utility) { ImageStore.write(fetched, slab, from: attribute) }
                }
            }
            let fetched = Date()
            // **Return before decoding, not after.** The gate should order the connection,
            // not the machine; decoding runs off-thread anyway and costs eight milliseconds.
            if admitted { inLetBack() }
            // **And now through the second gate.** See there: decoding was unbounded, and
            // nine concurrent runs knocked the main thread off its beat while scrolling.
            let beforeGate = Date()
            await changeInLet()
            let waited = Date().timeIntervalSince(beforeGate)
            defer { changeInLetBack() }
            let container = await Task.detached(priority: .userInitiated) { () -> ImageBox? in
                guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
                let rules: [CFString: Any] = [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceCreateThumbnailWithTransform: true,
                    // **The deciding switch.** Without it CoreGraphics defers decoding until the
                    // first draw, which is the main thread again.
                    kCGImageSourceShouldCacheImmediately: true,
                    kCGImageSourceThumbnailMaxPixelSize: border
                ]
                guard let raw = CGImageSourceCreateThumbnailAtIndex(
                    source, 0, rules as CFDictionary) else { return nil }
                return ImageBox(image: raw)
            }.value
            guard let container else { return nil }
            missed.remove(attribute)
            onDecoded?(url, container.image)
            // Four bytes per pixel. The decoded image occupies this much regardless of how
            // small the file was, which is why file size says nothing here.
            let byte = container.image.width * container.image.height * 4
            return Record(image: Image(decorative: container.image, scale: 1), byte: byte,
                           fetch: fetched.timeIntervalSince(begun),
                           transform: Date().timeIntervalSince(fetched) - waited,
                           wait: waited, bitmap: container.image)
        }

        ongoing[attribute] = run
        let result = await run.value
        ongoing[attribute] = nil
        #if DEBUG
        // **Provisional, to re-measure a reported regression.** `AppLog.write`
        // only writes in developer builds; in release the line is there and does nothing.
        if let result {
            // **To the unified log**, not only the file in the container: that is not
            // readable from outside, and a measurement nobody can read is none. `%@` carries
            // the image name, which for Jellyfin is "Primary" for **every** poster, so nine
            // lines look alike and are still nine images.
            let row = String(format: "Bild %.0f ms holen, %.0f ms warten, %.0f ms rechnen, %d KB · gleichzeitig bis %d · %@ · %@",
                               (result.fetch) * 1000, (result.wait) * 1000,
                               (result.transform) * 1000,
                               result.byte / 1024, tipConvert,
                               attribute.lastPathComponent,
                               attribute.deletingLastPathComponent()
                                   .deletingLastPathComponent().lastPathComponent)
            AppLog.writeOut(row)
            Self.imageLog.notice("\(row, privacy: .public)")
        }
        #endif
        if let result { remember(result, for: attribute) }
        return result?.image
    }

    /// Whether the picture failed for a reason that can pass, so it is worth asking again once the server is back.
    func mayComeBack(_ url: URL) -> Bool { missed.contains(key(url)) }

    private func remember(_ entryRecord: Record, for url: URL) {
        if let alt = known[url] {
            used -= alt.byte
        } else {
            railsEpisode.append(url)
        }
        known[url] = entryRecord
        used += entryRecord.byte

        // **Least recently used first, until the amount fits again.** Hits move to the
        // end in `recent(_:)`. `removeFirst` shifts the array, but this moves pointers
        // against a decoded JPEG; deliberately left as is rather than swapped for a ring
        // buffer that would be more code than benefit.
        while used > Self.cacheLimit, !railsEpisode.isEmpty {
            let out = railsEpisode.removeFirst()
            used -= known.removeValue(forKey: out)?.byte ?? 0
        }
    }

    // MARK: Memory warning

    /// **Release on a memory warning.** Decoded images are the largest item the app
    /// holds itself, up to `cacheLimit`, and all of them exist on disk again.
    /// Nobody listened to the warning before; the system would kill the app sooner
    /// than we freed anything. Running requests stay.
    #if canImport(UIKit)
    private var warning: NSObjectProtocol?

    private init() {
        warning = NotificationCenter.default.addObserver(
            forName: UIApplication.didReceiveMemoryWarningNotification,
            object: nil, queue: .main
        ) { _ in
            MainActor.assumeIsolated { ImageCache.shared.wipe() }
        }
    }
    #endif

    /// The pictures of one server go from memory; the others stay.
    func forget(from server: URL) {
        for url in known.keys where OwnHeaders.lies(url, under: server) { used -= known.removeValue(forKey: url)?.byte ?? 0 }
        railsEpisode.removeAll { known[$0] == nil }
        missed = missed.filter { !OwnHeaders.lies($0, under: server) }
        storedTried = storedTried.filter { !OwnHeaders.lies($0, under: server) }
    }

    func wipe() {
        known.removeAll()
        railsEpisode.removeAll()
        keyCache.removeAll()
        missed.removeAll()
        used = 0
    }
}

/// **Whether images that arrive late fade in.** On by default (a tile in a grid fades its poster in). A detail page
/// turns it off for everything inside it (`arrivesStill()`): the page slides in as a whole, and nothing inside it
/// may animate in afterwards. Logo, colour mood and `NetworkImage` read it where they would otherwise call `withAnimation`.
/// `Picture` does not: it always cross-fades once from its placeholder (a picture replacing a preview is a change in place,
/// not an element appearing).
private struct ArrivalFadesKey: EnvironmentKey { static let defaultValue = true }

extension EnvironmentValues {
    var arrivalFades: Bool {
        get { self[ArrivalFadesKey.self] }
        set { self[ArrivalFadesKey.self] = newValue }
    }
}

extension View {
    /// Everything below this view appears in place, without a fade or a slide, when its data arrives.
    func arrivesStill() -> some View { environment(\.arrivalFades, false) }
}

extension Animation {
    /// `Theme.reveal` for content that may fade in, `nil` (no animation at all) where `arrivalFades` is off.
    @MainActor static func arrival(_ fades: Bool) -> Animation? { fades ? Theme.reveal : nil }
}

/// **The server is back**: counts up when a page whose server was silent has its answer (`asksWhenServerSilent`, F-341). It
/// asks nothing itself; the pictures that failed meanwhile listen (``PictureTask``).
@MainActor @Observable
final class ServerReturn {
    static let shared = ServerReturn()
    private(set) var round = 0
    func happened() { round += 1 }
}

/// `.task(id: url)` for a view that loads a picture, run once more when the server is back and the picture had failed (F-355).
/// Pictures that are there, or that the server does not have, ask nothing.
private struct PictureTask: ViewModifier {
    let url: URL?
    let load: @MainActor () async -> Void

    private struct Ask: Equatable { let url: URL?; let tries: Int }
    @State private var tries = 0
    @State private var miss = PictureMiss()

    func body(content: Content) -> some View {
        content
            .task(id: Ask(url: url, tries: tries)) {
                if miss != PictureMiss() { miss = PictureMiss() }
                let round = ServerReturn.shared.round
                await load()
                guard !Task.isCancelled, let url, ImageCache.shared.mayComeBack(url) else { return }
                miss = PictureMiss(in: round)
            }
            .onChange(of: miss.isDue(ServerReturn.shared.round)) { _, due in if due { tries += 1 } }
    }
}

extension View {
    /// Loads the picture at `url` with `load`, and again when the server is back after the fetch failed.
    func pictureTask(_ url: URL?, _ load: @escaping @MainActor () async -> Void) -> some View {
        modifier(PictureTask(url: url, load: load))
    }
}

struct NetworkImage: View {
    let url: URL?
    /// How the image fills its area.
    var art: ContentMode = .fill
    /// What to show when no image comes, as a system symbol.
    ///
    /// **An empty area looks like a bug in the app**, and was reported as one. A
    /// symbol says an image belongs here and the server has none.
    var symbolText: String?
    /// Skips the gate, for a page's one large image.
    var preRank = false
    /// **How large the image is shown**, so it is not decoded larger than needed.
    ///
    /// Without it `ImageCache.edgesLength` applies, 1600 on the Mac. For a hero
    /// image that is right; for a poster 150 points wide it is memory and CPU for
    /// nothing. Same calculation that `Picture` does on iPhone.
    ///
    /// The server already delivers posters small (600 KB decoded, roughly 300 x 500),
    /// so the value barely matters there. It matters for the large ones, such as a
    /// `Backdrop` at 792 KB and a `Primary` at 1599 KB.
    var displayEdge: CGFloat?
    /// Size of the symbol; twice as large on TV, where the screen is three meters
    /// away.
    var characterSize: CGFloat = 22
    /// Told when "no image will come" starts or ends, for a caller that draws its own stand-in (Live TV's initials tile).
    var onWithoutImage: ((Bool) -> Void)?

    @Environment(\.arrivalFades) private var arrivalFades
    @State private var image: Image?
    @State private var visible = false
    /// No image expected: no URL, or the request came back without an image. Only
    /// then does the symbol appear, not during loading, otherwise it would flash
    /// briefly before every tile.
    @State private var withoutImage = false

    /// **What is known is set immediately**, not on the next pass. A value supplied
    /// later comes too late, the empty pass has already happened, and that is the
    /// flash.
    @MainActor init(url: URL?, art: ContentMode = .fill, symbolText: String? = nil,
                    preRank: Bool = false, displayEdge: CGFloat? = nil,
                    characterSize: CGFloat = 22, onWithoutImage: ((Bool) -> Void)? = nil) {
        self.onWithoutImage = onWithoutImage
        self.url = url
        self.art = art
        self.symbolText = symbolText
        self.preRank = preRank
        self.displayEdge = displayEdge
        self.characterSize = characterSize
        let immediate = url.flatMap { ImageCache.shared.image($0) }
        _image = State(initialValue: immediate)
        _visible = State(initialValue: immediate != nil)
        _withoutImage = State(initialValue: url == nil)
    }

    var body: some View {
        ZStack {
            if let image {
                image.resizable().aspectRatio(contentMode: art)
                    .opacity(visible ? 1 : 0)
            } else if withoutImage, let symbolText {
                Image(icon: symbolText, size: characterSize)
                    .font(.app(size: characterSize))
                    .foregroundStyle(Theme.font)
            }
        }
        .onChange(of: withoutImage, initial: true) { _, now in onWithoutImage?(now) }
        .pictureTask(url) {
            guard let url else { image = nil; withoutImage = true; return }
            withoutImage = false
            // **A new URL replaces the old image**, as in `Picture`. This used to be
            // `guard image == nil`, which held on to any image the view once had: if the URL
            // changed while the view stayed (other account, other episode), the old image
            // stayed.
            if let present = ImageCache.shared.image(url) {
                image = present
                visible = true
                return
            }
            image = nil
            visible = false
            // The screen has at most three pixels per point; add some so nothing frays,
            // more is not needed.
            let needed = displayEdge.map { Int($0 * 3.2) }
            guard let loaded = await ImageCache.shared.load(url, preRank: preRank,
                                                                border: needed) else {
                withoutImage = true
                return
            }
            image = loaded
            // **`Theme.einblenden`, after all.** This used `.smooth(duration: 0.22)` with a
            // note that referencing `Theme` would break tvOS and macOS because `Style.swift`
            // is only in the iOS target. That is true of the *file*, not of the token:
            // `einblenden` exists in all three versions of `Theme`. The note protected the
            // deviation longer than necessary, and it was visible: on a detail page the
            // banner (0.22) faded in faster than the poster next to it (0.28).
            //
            // With the token every platform uses its own curve, and "Reduce Motion" applies
            // here at last.
            withAnimation(.arrival(arrivalFades)) { visible = true }
        }
    }
}

/// **Profile pictures on the device.**
///
/// With multiple servers, the profile shows accounts of servers the app is not
/// currently connected to, and they should keep their picture across restarts and
/// while the other server is not answering. Once loaded it is stored here and
/// appears immediately.
///
/// **Profile pictures only.** Posters and backgrounds would fill the device;
/// `ImageCache` keeps those in memory only. Stored in the cache folder: if the
/// system cleans up there, the image just comes from the server next time.
enum DevicesStore {
    private static let slab: ImagePlate? = {
        guard let base = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
        else { return nil }
        return ImagePlate(folder: base.appendingPathComponent("Profilbilder", isDirectory: true), limit: .max)
    }()

    /// A stable file name from the URL without the credential (FNV-1a, 64 bit).
    /// `hashValue` does not work: it changes on every launch.
    nonisolated private static func file(_ attribute: URL) -> URL? {
        slab?.folder.appendingPathComponent(fileName(attribute.absoluteString))
    }

    nonisolated static func read(_ attribute: URL) -> Data? {
        file(attribute).flatMap { try? Data(contentsOf: $0) }
    }

    nonisolated static func write(_ data: Data, _ attribute: URL) {
        guard let target = file(attribute) else { return }
        try? data.write(to: target, options: .atomic)
        slab?.note(fileName(attribute.absoluteString), from: attribute)
    }

    /// The pictures of the people on `server` go; `own` is the picture address of the account that signs out; it goes
    /// also when nothing is noted about where it came from.
    nonisolated static func remove(from server: URL, own: URL?) {
        slab?.removePictures(of: server)
        if let own { slab?.remove(fileName(ImageKey.of(own))) }
    }

    /// Fresh from the server, only on a real response: an error page must not
    /// overwrite a profile picture.
    static func refresh(_ url: URL, _ attribute: URL) async {
        guard let (data, answer) = try? await URLSession.shared.guardedData(for: .settled(url)) else { return }
        let status = (answer as? HTTPURLResponse)?.statusCode
        guard status == 200 else {
            AppLog.writeOut("Profilbild nicht geladen: HTTP \(status ?? -1) · \(url.path)")
            return
        }
        write(data, attribute)
    }
}

/// Stable file name; the rule lives in the package (`ImagePlate.fileName`).
private func fileName(_ text: String) -> String { ImagePlate.fileName(text) }

/// **Posters and backgrounds on disk.**
///
/// `ImageCache` held them in memory only; after every cold start each tile came
/// anew from the server. Swiftfin stores up to 1 GB. Which URLs may go to disk
/// and under which key (no host, no credential, only `tag`) is in
/// `ImageStoreKey` in the package.
///
/// Stored in the cache folder, which the system empties when space is short;
/// beyond that `aufraeumen` removes the oldest files once per launch until the
/// limit fits again.
enum ImageStore {
    /// Derived, not measured: a landscape image at 1200 points is 100-300 KB as
    /// JPEG, a poster less.
    static let limit: Int = {
        #if os(tvOS)
        256 * 1024 * 1024
        #else
        512 * 1024 * 1024
        #endif
    }()

    /// Folder, reading, writing and cleanup live in the package (`ImagePlate`) so
    /// Linux and Windows share the same storage.
    private static let slab: ImagePlate? = {
        guard let base = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
        else { return nil }
        return ImagePlate(folder: base.appendingPathComponent("Bilder", isDirectory: true), limit: limit)
    }()

    /// The file name for an image key; `nil` without `tag`.
    nonisolated static func name(_ attribute: URL) -> String? { ImagePlate.name(attribute) }

    /// Reads and refreshes the date. Do not call on the main thread.
    /// A stored file that is no picture (see `write`) is removed and counts as missing, so the server is asked again.
    /// `address`: where the picture is shown from now (`ImagePlate.note`).
    nonisolated static func read(_ name: String, from address: URL) -> Data? {
        guard let data = slab?.read(name) else { return nil }
        guard isPicture(data) else { slab?.remove(name); return nil }
        slab?.note(name, from: address)
        return data
    }

    /// **Pictures only.** A proxy or a Wi-Fi sign-in page answers a poster request with HTTP 200 and HTML. Stored under the
    /// poster's name, that page was read back on every later launch and the poster never came again.
    nonisolated static func write(_ data: Data, _ name: String, from address: URL) {
        guard isPicture(data) else { return }
        slab?.write(data, name)
        slab?.note(name, from: address)
        _ = cleanedUp
    }

    /// The bytes of a picture for code that does not show it as a tile (a logo, the hues, the lock screen): from the disk, else
    /// from the server and then stored like the tiles'. `nil` when neither has it.
    nonisolated static func bytes(of url: URL) async -> Data? {
        let address = URL(string: ImageKey.of(url)) ?? url
        let name = name(address)
        if let name, let stored = await Task.detached(priority: .userInitiated, operation: { read(name, from: address) }).value { return stored }
        guard let (data, answer) = try? await URLSession.shared.guardedData(for: .settled(url)),
              (answer as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        if let name { Task.detached(priority: .utility) { write(data, name, from: address) } }
        return data
    }

    /// The last account of a server signed out: only pictures of `others` stay on the disk. Not on the main thread.
    nonisolated static func keep(of others: [URL]) { slab?.keepPictures(of: others) }

    /// Whether the bytes hold a picture the system can read (header only, nothing is decoded).
    nonisolated private static func isPicture(_ data: Data) -> Bool {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return false }
        return CGImageSourceGetType(source) != nil && CGImageSourceGetCount(source) > 0
    }

    /// Once per launch, on the first write.
    private static let cleanedUp: Void = { _ = slab?.cleanUp() }()

    /// Bytes of the stored pictures. Walks the folder: not on the main thread.
    nonisolated static func bytes() -> Int64 { slab?.totalBytes() ?? 0 }

    /// "Leeren": the pictures on disk and in memory go; what is on screen comes again from the server.
    @MainActor static func clear() async {
        await Task.detached(priority: .utility) { slab?.removeAll() }.value
        ImageCache.shared.wipe()
    }
}

extension ImageCache {
    /// The decoded picture as a `CGImage`: the same fetch, the same gates and the same memory as `load`, for callers that
    /// work on pixels (a `UIImage` for a blur, a car list) and would otherwise have to render the SwiftUI `Image` on the
    /// main thread to get them back. `nil` when nothing was loaded.
    func loadCGImage(_ url: URL, border wished: Int? = nil) async -> CGImage? {
        guard await load(url, border: wished) != nil else { return nil }
        return known[key(url)]?.bitmap
    }

    /// The decoded picture when it is already in memory, without waiting: `nil` on a miss (nothing is fetched).
    /// For a caller that must show a new picture in the same frame as the change that asked for it.
    func cachedCGImage(_ url: URL) -> CGImage? {
        let attribute = key(url)
        guard let bitmap = known[attribute]?.bitmap else { return nil }
        recent(attribute)
        return bitmap
    }
}

extension ImageCache {
    /// The picture in memory, else the copy stored on the device, decoded right here (a small file, once per address and
    /// launch). For a profile mark that must stand in the first frame of a cold start: `load` is asynchronous, so even a
    /// disk hit arrived a pass late and the picture popped in over the letter.
    func imageOrStored(_ url: URL, edge: Int) -> Image? {
        if let present = image(url) { return present }
        guard storedTried.insert(key(url)).inserted else { return nil }
        hydrateProfilePictures([url], edge: edge)
        return image(url)
    }

    /// **Profile pictures from the device into memory, before the first frame.** The launch picker ("Wer schaut?") must
    /// show the faces in its first frame of a cold start; `load` is asynchronous, so even a disk hit arrives a pass late
    /// and the picture pops in over the letter. This reads the stored copies (`DevicesStore`, written by every fetch with
    /// `onDevice`) and decodes them here: a handful of small files, once per launch. The stored copy is then refreshed
    /// from the server in the background for the next launch; the picture on screen stays as it is (no swap).
    func hydrateProfilePictures(_ urls: [URL], edge: Int) {
        for url in urls {
            let attribute = key(url)
            guard known[attribute] == nil else { continue }
            Task.detached(priority: .utility) { await DevicesStore.refresh(url, attribute) }
            guard let data = DevicesStore.read(attribute),
                  let source = CGImageSourceCreateWithData(data as CFData, nil) else { continue }
            let rules: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: min(edge, Self.edgesLength)
            ]
            guard let raw = CGImageSourceCreateThumbnailAtIndex(source, 0, rules as CFDictionary) else { continue }
            remember(Record(image: Image(decorative: raw, scale: 1), byte: raw.width * raw.height * 4, bitmap: raw),
                     for: attribute)
        }
    }
}

#if DEBUG
extension ImageCache {
    /// Snapshot tests only (`Tests/SwiftUIParity`): an image that is already there, so an offscreen render shows
    /// pictures without a network.
    func seedForSnapshot(_ image: CGImage, for url: URL) {
        let size = image.width * image.height * 4
        remember(Record(image: Image(decorative: image, scale: 1), byte: size), for: key(url))
    }
}
#endif
