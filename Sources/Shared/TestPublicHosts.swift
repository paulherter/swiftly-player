import Foundation

/// Debug builds only: the launch argument `-SwiftlyTestPublicHosts host1,host2` (read through
/// UserDefaults, e.g. `xcrun simctl launch … -SwiftlyTestPublicHosts 127.0.0.1`) marks those hosts as
/// "public" for the core's http-fallback rule, so a fixture on a local address can show the
/// insecure-server prompt. The core only honours it in a debug build (`swiftly-net`); in Release this
/// file compiles to nothing.
///
/// `-SwiftlyPlexFixture http://127.0.0.1:<port>` puts the fixture server in plex.tv's place for the sign-in, the address search
/// and the watchlist (`SWIFTLY_PLEX_FIXTURE`, read by the core in a debug build only). Only an address of this machine counts.
enum TestPublicHosts {
    #if DEBUG
    /// The fixture server stands in for plex.tv: only then a proof walk may touch the Plex sign-in.
    static var plexIsFixture: Bool {
        guard let raw = ProcessInfo.processInfo.environment["SWIFTLY_PLEX_FIXTURE"], let url = URL(string: raw) else { return false }
        return url.scheme == "http" && ["127.0.0.1", "localhost"].contains(url.host() ?? "")
    }

    /// Whether this request belongs to a proof run and would leave for the real plex.tv. A core with debug assertions sends every
    /// plex.tv request to the fixture; one built without them ignores the address silently, and so does a run without one.
    static func leavesForRealPlex(_ url: URL?, arguments: [String], environment: [String: String]) -> Bool {
        guard let host = url?.host()?.lowercased(), host == "plex.tv" || host.hasSuffix(".plex.tv") else { return false }
        return environment["SWIFTLY_PLEX_FIXTURE"] != nil
            || arguments.contains { $0.hasPrefix("-SwiftlyFixture") || $0.hasPrefix("-SwiftlyPlex") || $0 == "-SwiftlyLiveMemory" }
    }
    #endif

    /// Asked before every request of the core: a proof run ends here instead of asking the real plex.tv.
    static func stopBeforeRealPlex(_ url: URL?) {
        #if DEBUG
        let process = ProcessInfo.processInfo
        guard leavesForRealPlex(url, arguments: process.arguments, environment: process.environment) else { return }
        fatalError("Proof run stopped before a request to the real \(url?.host() ?? "plex.tv"): no fixture address "
            + "(-SwiftlyPlexFixture http://127.0.0.1:<port>), or a core built without debug assertions (--profile live).")
        #endif
    }

    static func apply() {
        #if DEBUG
        if let raw = UserDefaults.standard.string(forKey: "SwiftlyPlexFixture"), let url = URL(string: raw),
           url.scheme == "http", ["127.0.0.1", "localhost"].contains(url.host() ?? "") {
            setenv("SWIFTLY_PLEX_FIXTURE", raw, 1)
        }
        guard let hosts = UserDefaults.standard.string(forKey: "SwiftlyTestPublicHosts"), !hosts.isEmpty else { return }
        setenv("SWIFTLY_TEST_PUBLIC_HOSTS", hosts, 1)
        #endif
    }
}
