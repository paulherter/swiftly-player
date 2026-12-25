import Foundation

/// **Posters and backgrounds on disk**: the rule for all platforms.
///
/// Previously only on Apple (`ImageStore` in `NetworkImage.swift`); Linux and Windows
/// kept images in memory only and reloaded every poster from the server after
/// each cold start. Since both only reach the package, the store lives here and
/// Apple calls it from here.
///
/// **No ETag needed.** Which address may go to disk is decided by
/// ``Bildablageschluessel``: only with Jellyfin's `tag`, the fingerprint of the
/// image. If the image changes on the server, the address changes, and the old
/// entry is never hit again. Asking the server would be one request per tile for
/// an answer that is already known.
///
/// **Cleanup follows the age of the last access**: ``read(_:)`` refreshes the
/// date, ``aufraeumen()`` removes the oldest until three quarters of the limit
/// are reached, so that not every start cleans up.
public struct ImagePlate: Sendable {
    public let folder: URL
    public let limit: Int
    private let notes: PictureNotes

    public init(folder: URL, limit: Int) {
        self.folder = folder
        self.limit = limit
        notes = PictureNotes(folder: folder)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    /// FNV-1a, 64 bit, as the file name. Stable across launches; `hashValue` is not.
    public static func fileName(_ text: String) -> String {
        var value: UInt64 = 0xcbf29ce484222325
        for byte in text.utf8 {
            value ^= UInt64(byte)
            value &*= 0x100000001b3
        }
        return String(value, radix: 16)
    }

    /// The file name for an image address, `nil` without `tag`.
    public static func name(_ url: URL) -> String? {
        ImageStoreKey.of(url).map(fileName)
    }

    /// Reads and refreshes the date so that ``aufraeumen()`` keeps what was shown
    /// last. Do not call on the main thread.
    public func read(_ name: String) -> Data? {
        let file = folder.appendingPathComponent(name)
        guard let data = try? Data(contentsOf: file), !data.isEmpty else { return nil }
        try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: file.path)
        return data
    }

    public func write(_ data: Data, _ name: String) {
        guard !data.isEmpty else { return }
        try? data.write(to: folder.appendingPathComponent(name), options: .atomic)
    }

    /// Removes one stored picture; it comes from the server again when shown.
    public func remove(_ name: String) {
        try? FileManager.default.removeItem(at: folder.appendingPathComponent(name))
    }

    /// Notes which server the picture `name` was shown from (`address`), so the pictures of one server can go without those of
    /// the others: the names say nothing about the server. Do not call on the main thread.
    public func note(_ name: String, from address: URL) { notes.add(name, address) }

    /// Removes every picture that was not shown from one of `servers`, also those nobody noted a server for.
    /// The same rule as the core's `keep_pictures_of`. Returns how many went.
    @discardableResult
    public func keepPictures(of servers: [URL]) -> Int {
        let kept = notes.keep { address in servers.contains { OwnHeaders.lies(address, under: $0) } }
        return remove { !kept.contains($0) }
    }

    /// Removes the pictures that were shown from `server` and from no other; the rest stays, also what nobody noted.
    @discardableResult
    public func removePictures(of server: URL) -> Int {
        let before = notes.names
        let kept = notes.keep { !OwnHeaders.lies($0, under: server) }
        return remove { before.contains($0) && !kept.contains($0) }
    }

    private func remove(_ gone: (String) -> Bool) -> Int {
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        return files.count { gone($0.lastPathComponent) && (try? FileManager.default.removeItem(at: $0)) != nil }
    }

    /// What the stored pictures take on disk, in bytes (the profile's "Bilder" row).
    public func totalBytes() -> Int64 {
        guard let files = try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: [.fileSizeKey]) else { return 0 }
        return files.reduce(Int64(0)) { $0 + Int64((try? $1.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0) }
    }

    /// Removes every stored picture ("Leeren"); they come from the server again when shown.
    public func removeAll() {
        guard let files = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) else { return }
        for file in files { try? FileManager.default.removeItem(at: file) }
    }

    /// Removes the files not shown for the longest time until the total is below
    /// three quarters of the limit. Returns how many went.
    @discardableResult
    public func cleanUp() -> Int {
        let fields: [URLResourceKey] = [.fileSizeKey, .contentModificationDateKey]
        guard let files = try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: fields) else { return 0 }
        var list = files.compactMap { file -> (URL, Int, Date)? in
            guard let values = try? file.resourceValues(forKeys: Set(fields)) else { return nil }
            return (file, values.fileSize ?? 0, values.contentModificationDate ?? .distantPast)
        }
        var sum = list.reduce(0) { $0 + $1.1 }
        guard sum > limit else { return 0 }
        list.sort { $0.2 < $1.2 }
        var distance = 0
        for (file, size, _) in list where sum > limit * 3 / 4 {
            try? FileManager.default.removeItem(at: file)
            sum -= size
            distance += 1
        }
        return distance
    }
}
