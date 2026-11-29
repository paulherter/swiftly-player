import Foundation

/// Address helpers that decide nothing about a typed address.
///
/// Which scheme a typed address starts on, whether a host is on the home network and whether plain
/// `http` may be tried at all is decided by the Rust core alone (`typedServerAddresses`,
/// `LegacyLogin.linkUp`, `swiftly_net::scheme_fallback`). The Swift copy of that rule that lived
/// here took every IP literal for the home network and sent a password over plain http for a public
/// IP (u7-2b). `Werkzeuge/lint-no-shell-scheme.py` keeps a copy from coming back.
public enum AppModelURLNormalizer {

    /// **Append a server-relative path to the server address, keeping its path.**
    ///
    /// Jellyfin gives `TranscodingUrl` and `DeliveryUrl` as a path with a leading
    /// slash ("/videos/…/master.m3u8"), without the subpath under which a reverse
    /// proxy publishes the server. `URL(string:relativeTo:)` resolves such a path
    /// per RFC 3986 against the **root** of the host: `https://h.de/jellyfin`
    /// became `https://h.de/videos/…`, a 404 at the proxy. External subtitles were
    /// then missing, and every repackaged playback (AirPlay, bitrate limit) stayed
    /// black. With IP and port and no subpath this never shows (Swiftfin#1695).
    /// The playback address itself always went through `appendingPathComponent` and
    /// was not affected.
    ///
    /// A complete address (external subtitles with `IsExternalUrl`) stays as it is.
    public static func serverRelative(_ detail: String, base: URL) -> URL? {
        if let full = URL(string: detail), full.scheme != nil { return full }
        guard let rel = URLComponents(string: detail),
              var parts = URLComponents(url: base, resolvingAgainstBaseURL: false)
        else { return nil }
        var ahead = parts.percentEncodedPath
        while ahead.hasSuffix("/") { ahead.removeLast() }
        var behind = rel.percentEncodedPath
        while behind.hasPrefix("/") { behind.removeFirst() }
        parts.percentEncodedPath = ahead + "/" + behind
        parts.percentEncodedQuery = rel.percentEncodedQuery
        parts.fragment = nil
        return parts.url
    }
}
