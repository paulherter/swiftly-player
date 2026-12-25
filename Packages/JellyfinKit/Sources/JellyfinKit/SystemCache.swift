import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

public extension URLSessionConfiguration {
    /// Answers are not kept, neither in memory nor on the disk: for every session that talks to a server with a sign-in or
    /// asks for something that must be fresh.
    func keepNothing() {
        urlCache = nil
        requestCachePolicy = .reloadIgnoringLocalCacheData
    }
}

#if canImport(Darwin)
/// **The system's cache of answers (`URLCache.shared`) lives in memory only.**
///
/// Pictures the app wants again after a start have their own store (``ImagePlate``), under a name without the sign-in.
public enum SystemCache {
    /// What the system writes into its folder, by name.
    static let files = ["Cache.db", "Cache.db-wal", "Cache.db-shm", "Cache.db-journal", "fsCachedData"]

    /// At the launch, **before the first request**: `URLSession.shared` keeps the cache that is set then.
    ///
    /// Also clears the system's files from the disk. The files are moved aside first, which takes no time, and
    /// deleted in the background: there can be hundreds of megabytes of them.
    public static func inMemoryOnly(bytes: Int, folder: URL? = systemFolder) {
        URLCache.shared = URLCache(memoryCapacity: bytes, diskCapacity: 0, directory: folder)
        guard let folder, let aside = moveAside(in: folder) else { return }
        Task.detached(priority: .utility) { try? FileManager.default.removeItem(at: aside) }
    }

    /// Where the system keeps the cache of this app.
    public static var systemFolder: URL? {
        guard let app = Bundle.main.bundleIdentifier else { return nil }
        return FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?.appendingPathComponent(app, isDirectory: true)
    }

    /// Moves the files out of the way, into one folder of a fixed name; what a launch that ended too early left there goes too.
    /// `nil` when there is nothing.
    static func moveAside(in folder: URL) -> URL? {
        let manager = FileManager.default
        let aside = folder.appendingPathComponent("Cache.old", isDirectory: true)
        let there = files.filter { manager.fileExists(atPath: folder.appendingPathComponent($0).path) }
        guard !there.isEmpty else { return manager.fileExists(atPath: aside.path) ? aside : nil }
        let place = aside.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? manager.createDirectory(at: place, withIntermediateDirectories: true)
        for name in there {
            let file = folder.appendingPathComponent(name)
            do { try manager.moveItem(at: file, to: place.appendingPathComponent(name)) } catch { try? manager.removeItem(at: file) }
        }
        return aside
    }
}
#endif
