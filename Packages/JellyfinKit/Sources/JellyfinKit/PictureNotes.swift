import Foundation

/// Which server each stored picture was shown from: a file beside the folder, one line `<name> <address>` each. The address has
/// no query and no user, so no sign-in either.
final class PictureNotes: @unchecked Sendable {
    private let file: URL
    private let folder: URL
    private let lock = NSLock()
    /// Read at the first use.
    private var lines: Set<String>?
    /// Above this size the lines of pictures that are gone go, once per launch.
    private static let limit = 2 * 1024 * 1024

    init(folder: URL) {
        self.folder = folder
        file = folder.deletingLastPathComponent().appendingPathComponent(folder.lastPathComponent + ".from")
    }

    var names: Set<String> { lock.withLock { Set(read().compactMap { Self.split($0)?.name }) } }

    func add(_ name: String, _ address: URL) {
        guard let place = Self.plain(address) else { return }
        let line = name + " " + place
        lock.withLock {
            var all = read()
            guard all.insert(line).inserted else { return }
            lines = all
            // A lost line costs the picture at a sign-out, nothing else.
            if let handle = try? FileHandle(forWritingTo: file) {
                defer { try? handle.close() }
                _ = try? handle.seekToEnd()
                try? handle.write(contentsOf: Data((line + "\n").utf8))
            } else {
                write(all)
            }
        }
    }

    /// Keeps the lines whose address `stays`, and gives the names that have one.
    func keep(_ stays: (URL) -> Bool) -> Set<String> {
        lock.withLock {
            let left = read().filter { Self.split($0).map { stays($0.address) } ?? false }
            lines = left
            write(left)
            return Set(left.compactMap { Self.split($0)?.name })
        }
    }

    private func read() -> Set<String> {
        if let lines { return lines }
        let text = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
        var all = Set(text.split(separator: "\n").map(String.init))
        if text.utf8.count > Self.limit {
            all = all.filter { line in
                Self.split(line).map { FileManager.default.fileExists(atPath: folder.appendingPathComponent($0.name).path) } ?? false
            }
            write(all)
        }
        lines = all
        return all
    }

    private func write(_ all: Set<String>) {
        guard !all.isEmpty else { try? FileManager.default.removeItem(at: file); return }
        try? Data((all.joined(separator: "\n") + "\n").utf8).write(to: file, options: .atomic)
    }

    private static func split(_ line: String) -> (name: String, address: URL)? {
        let parts = line.split(separator: " ", maxSplits: 1)
        guard parts.count == 2, let address = URL(string: String(parts[1])) else { return nil }
        return (String(parts[0]), address)
    }

    private static func plain(_ url: URL) -> String? {
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: true), parts.host?.isEmpty == false else { return nil }
        parts.user = nil
        parts.password = nil
        parts.query = nil
        parts.fragment = nil
        return parts.string
    }
}
