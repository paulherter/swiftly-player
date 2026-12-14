import Foundation
import JellyfinKit

// MARK: - Server names

/// `Session` has no server name. Whatever `/System/Info/Public` returned is kept per server address, so the launch
/// pickers (iPhone, Apple TV) and the profile page can name a server in the first frame of a cold start, before the
/// network answers. `AppModel.serverName` writes here whenever a real name arrives and reads here when it connects.
enum ServerNameCache {
    private static let key = "serverNamenCache"

    private static func id(_ url: URL) -> String { url.absoluteString.lowercased() }

    static func store(_ name: String, for url: URL) {
        let host = url.host() ?? url.absoluteString
        // The host is what `AppModel` shows until the real name arrives: not worth keeping.
        guard !name.isEmpty, name != host else { return }
        var all = UserDefaults.standard.dictionary(forKey: key) as? [String: String] ?? [:]
        guard all[id(url)] != name else { return }
        all[id(url)] = name
        UserDefaults.standard.set(all, forKey: key)
    }

    static func name(for url: URL) -> String? {
        (UserDefaults.standard.dictionary(forKey: key) as? [String: String])?[id(url)]
    }
}

extension AppModel {
    /// The cached server name, else the host.
    func profileServerName(for session: Session) -> String {
        ServerNameCache.name(for: session.serverURL)
            ?? session.serverURL.host() ?? session.serverURL.absoluteString
    }
}
