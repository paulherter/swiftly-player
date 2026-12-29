import Foundation

/// Whether a stored password (or Plex token) may go to Seerr without the person doing anything: the host's side of
/// the core's `may_sign_in_by_itself` (crates/swiftly-seerr/src/link.rs), for the two calls that do not know the media
/// server's address (`SeerrSetupScreen.start`, `seerrAutoSignIn`). Same rule, change both together.
public enum SeerrAutomatic {
    /// Always over https. Over http only when the media server itself is on http, or when a person typed exactly this
    /// address. `config` is the per-server setting `seerrServer` (the core's JSON). With `engine` the media server is a Swiftly
    /// Engine (the core's `may_sign_in_at_engine`): only to the Engine itself or to a typed address.
    public static func mayUsePassword(mediaAddress: String?, config: String?, address: String, engine: Bool = false) -> Bool {
        if engine {
            if let mediaAddress, same(mediaAddress, address) { return true }
        } else if scheme(address) == "https" || scheme(mediaAddress) == "http" { return true }
        guard let stored = stored(config), stored.source == "typed" else { return false }
        return same(stored.address, address)
    }

    /// The same for the address inside `config`; true without one (nothing is signed in to then).
    public static func mayUsePassword(mediaAddress: String?, config: String?, engine: Bool = false) -> Bool {
        guard let stored = stored(config) else { return true }
        return mayUsePassword(mediaAddress: mediaAddress, config: config, address: stored.address, engine: engine)
    }

    /// The setting `seerrServer` next to a Swiftly Engine at `engine` (the core's `config_at_engine`): an address the search
    /// stored becomes the Engine's own, everything else stays.
    public static func configAtEngine(_ engine: String, config: String?) -> String? {
        guard let stored = stored(config), stored.source == "found", !same(stored.address, engine),
              let own = try? JSONEncoder().encode(["address": engine, "source": "found"]) else { return config }
        return String(decoding: own, as: UTF8.self)
    }

    /// Whether the session at `address` belongs to a Seerr the search found next to a Swiftly Engine at `engine` (the core's
    /// `is_found_next_to_engine`): the Engine answers requests itself, so the session gives way.
    public static func isFoundNextToEngine(_ engine: String, config: String?, address: String) -> Bool {
        !same(engine, address) && stored(config)?.source == "found"
    }

    /// Whether the session at `address` is left over from a search that still accepted http, next to a media server on
    /// https (the core's `is_leftover_of_search`): the start then looks for Seerr on https first.
    public static func isLeftoverOfSearch(mediaAddress: String?, config: String?, address: String) -> Bool {
        guard scheme(mediaAddress) == "https", scheme(address) == "http",
              let stored = stored(config), stored.source == "found" else { return false }
        // On https already: another device found it there and the sync brought the address; the session here is still the old one.
        return same(stored.address, address) || scheme(stored.address) == "https"
    }

    private struct Stored: Decodable {
        let address: String
        let source: String?
    }

    private static func stored(_ config: String?) -> Stored? {
        config.flatMap { try? JSONDecoder().decode(Stored.self, from: Data($0.utf8)) }
    }

    private static func scheme(_ address: String?) -> String? {
        address.flatMap { URLComponents(string: $0.trimmingCharacters(in: .whitespacesAndNewlines))?.scheme?.lowercased() }
    }

    private static func same(_ a: String, _ b: String) -> Bool {
        func bare(_ s: String) -> String {
            var text = s.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            while text.hasSuffix("/") { text.removeLast() }
            return text
        }
        return bare(a) == bare(b)
    }
}
