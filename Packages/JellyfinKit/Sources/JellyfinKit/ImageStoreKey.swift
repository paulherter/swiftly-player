import Foundation

/// **The key under which an image lies on disk**, without host and without
/// credentials.
///
/// The same server is often reachable under two addresses (home, away), and an
/// account switch changes only the credentials. Both should hit the same stored
/// image. What remains is path and query: ID, image type, size and `tag`.
///
/// **Only with `tag`.** That is Jellyfin's fingerprint of the image: if it
/// changes on the server, the address changes and the old entry is no longer
/// hit. Without `tag` a stale image would never be noticed, so `nil`, and the
/// image does not go to disk.
///
/// Two other kinds of address name a picture for good and may go to disk too: a Plex picture (the server's path ends with the
/// time of its last change) and one of the public picture servers, where the file name is made of the picture.
///
/// Unlike ``Bildschluessel``, which keeps the host for memory: that only lives
/// for the process lifetime.
public enum ImageStoreKey {

    public static func of(_ url: URL) -> String? {
        guard let withoutAccess = URL(string: ImageKey.of(url)),
              var parts = URLComponents(url: withoutAccess, resolvingAgainstBaseURL: false) else { return nil }
        if let host = parts.host?.lowercased(), publicHosts.contains(host) { return "//" + host + parts.path }
        guard parts.queryItems?.contains(where: { $0.name.lowercased() == "tag" && $0.value?.isEmpty == false }) == true
                || isPlexWithTime(parts) else { return nil }
        parts.scheme = nil
        parts.user = nil
        parts.password = nil
        parts.host = nil
        parts.port = nil
        return parts.string
    }

    private static let publicHosts: Set<String> = ["image.tmdb.org", "metadata-static.plex.tv"]

    /// `/photo/:/transcode?url=/library/metadata/12/thumb/1700000000`. A path without the time stays the same when the picture
    /// changes and is not kept.
    private static func isPlexWithTime(_ parts: URLComponents) -> Bool {
        guard parts.path.hasSuffix("/photo/:/transcode"),
              let picture = parts.queryItems?.first(where: { $0.name == "url" })?.value, picture.hasPrefix("/"),
              let time = picture.split(separator: "/").last else { return false }
        return time.count >= 9 && time.allSatisfy(\.isNumber)
    }
}
