// Swiftly Music's own log. The Player keeps its `AppLog` in `VLCPlayer.swift` (it reads
// `LogRedaction` and `LogRing`, which Music does not compile), so this one only exists for Music.
#if SWIFTLY_MUSIC
import Foundation
import JellyfinKit

/// Additionally writes messages to a file in the app container.
///
/// When testing with Wi-Fi off, the log connection to the Mac drops too; without
/// a file the interesting part stays invisible.
enum AppLog {
    nonisolated(unsafe) private static var grip: FileHandle?
    private static let barrier = NSLock()

    /// **Not `Documents` on TV.**
    ///
    /// tvOS gives apps no writable documents directory; `createFile` fails there,
    /// silently, because nobody checks the return value. The log therefore
    /// **never** wrote on tvOS and nobody noticed: a tool that silently does
    /// nothing looks like one with nothing to show.
    ///
    /// `Caches` is what works there. For a file that is capped at 256 KB anyway
    /// and serves debugging only, that is right; it should not persist.
    static let path: URL = {
        #if os(tvOS)
        let folder: FileManager.SearchPathDirectory = .cachesDirectory
        #else
        let folder: FileManager.SearchPathDirectory = .documentDirectory
        #endif
        return FileManager.default
            .urls(for: folder, in: .userDomainMask)[0]
            .appendingPathComponent("swiftly.log")
    }()

    static func writeOut(_ text: String) {
        // **The buffer applies in every build.** The user shares their log from it
        // (`LogRing`, Profile -> "Share log"). Redaction happens there on
        // entry.
        LogRing.shared.append(text)

        // A debugging tool does not belong in the shipped version: the file lives in
        // `Documents`, is backed up to iCloud and grows to 256 KB at runtime.
        // `Logger` stays, it is made for this.
        // `DEVLOG` is set by `Werkzeuge/to-iphone.sh` for a fast (Release) test build.
        // **The Mac writes the file in every build** (it has no `-DDEVLOG` build step like `to-iphone.sh`, and the
        // candidate had no log at all, so a failed subtitle test could not be read). Its container's `Documents` is not
        // backed up to iCloud; the file stays capped at 256 KB.
        #if !DEBUG && !DEVLOG && !os(macOS)
        return
        #else
        print(text)
        let stamp = String(format: "%.3f", Date().timeIntervalSince1970)
        let row = "\(stamp) \(text)\n"
        barrier.lock(); defer { barrier.unlock() }
        if grip == nil {
            let fm = FileManager.default
            if !fm.fileExists(atPath: path.path) {
                fm.createFile(atPath: path.path, contents: nil)
            }
            // Truncate at launch if it has grown large. It is for debugging, not
            // archiving.
            if let size = try? fm.attributesOfItem(atPath: path.path)[.size] as? Int,
               size > 256 * 1024 {
                try? Data().write(to: path)
            }
            grip = try? FileHandle(forWritingTo: path)
            // `_ =` because `seekToEnd()` returns the new offset and `try?` turns it
            // into a `UInt64?` that nobody reads.
            _ = try? grip?.seekToEnd()
        }
        try? grip?.write(contentsOf: Data(row.utf8))
        #endif
    }
}
#endif
