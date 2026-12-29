import Foundation
import JellyfinKit

/// **A few pictures of the Start page, kept on the device for the launch picker's ground**: their addresses, and the small blurred
/// wall the app made of them. An address is kept as the picture memory names it, without the sign-in (``JellyfinKit/ImageKey``),
/// next to the account whose Start showed it. The sign-in is added when a picture is loaded, and only for that account's server.
@MainActor
public struct StartPictures {
    /// The wall in the caches folder.
    public nonisolated static var wallFile: URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("launch-ground-wall.png")
    }
    static let key = "start.driftPictures"
    private static let ownerName = "account", picturesName = "pictures"

    /// Counts every ``forget(signedIn:)``: a wall begun before is not stored after it.
    public private(set) static var forgotten = 0

    private let defaults: UserDefaults
    private let file: URL

    public init(defaults: UserDefaults = .standard, wall: URL = StartPictures.wallFile) {
        self.defaults = defaults
        file = wall
    }

    // MARK: The addresses

    /// `Session.accountKey` of the account whose Start showed the pictures.
    public var owner: String? { stored?[Self.ownerName] as? String }

    /// As they are stored, without a sign-in.
    public var addresses: [URL] { (stored?[Self.picturesName] as? [String] ?? []).compactMap(URL.init(string:)) }

    /// `nil` also for the plain list of an earlier version (``removeOld()``).
    private var stored: [String: Any]? { defaults.dictionary(forKey: Self.key) }

    /// Keeps the pictures the Start of `account` shows. Nobody signed in, or no picture: what is stored stays.
    public func keep(_ pictures: [URL], of account: JellyfinKit.Session?) {
        guard let account else { return }
        let plain = pictures.compactMap(Self.plain)
        guard !plain.isEmpty, owner != account.accountKey || plain != stored?[Self.picturesName] as? [String] else { return }
        defaults.set([Self.ownerName: account.accountKey, Self.picturesName: plain] as [String: Any], forKey: Self.key)
    }

    /// The addresses to load from. The ones on `server`, where ``owner`` is signed in, get its `token`; every other one stays as
    /// it is stored.
    public func loadAddresses(on server: URL, token: String, kind: JellyfinKit.ServerKind) -> [URL] {
        addresses.map { address in
            guard !token.isEmpty, OwnHeaders.lies(address, under: server),
                  var parts = URLComponents(url: address, resolvingAgainstBaseURL: true) else { return address }
            let base = URLComponents(url: server, resolvingAgainstBaseURL: true)
            parts.user = base?.user
            parts.password = base?.password
            parts.queryItems = (parts.queryItems ?? []) + [URLQueryItem(name: EmbyPaths.tokenName(for: kind), value: token)]
            return parts.url ?? address
        }
    }

    /// `nil` when a sign-in is left in it under another name: such an address is not kept.
    private nonisolated static func plain(_ address: URL) -> String? {
        guard var parts = URLComponents(string: ImageKey.of(address)) else { return nil }
        parts.user = nil
        parts.password = nil
        guard let url = parts.url, !AddressAccess.isIn(url) else { return nil }
        return url.absoluteString
    }

    // MARK: The wall

    public var wall: Data? { try? Data(contentsOf: file) }

    /// `seen`: ``forgotten`` when the pictures of this wall were read.
    public func keepWall(_ image: Data, seen: Int) {
        guard seen == Self.forgotten else { return }
        try? image.write(to: file, options: .atomic)
    }

    // MARK: Going

    /// At a sign-out: the wall goes, and the addresses unless their account is one of `signedIn`. Both come back with the next
    /// Start and the launch after it.
    public func forget(signedIn: [JellyfinKit.Session]) {
        Self.forgotten += 1
        try? FileManager.default.removeItem(at: file)
        if let owner, signedIn.contains(where: { $0.accountKey == owner }) { return }
        defaults.removeObject(forKey: Self.key)
    }

    /// At the launch, before anything reads them: an earlier version stored the addresses with the sign-in in them. The
    /// wall goes too: it may be of an account that signed out under that version.
    public func removeOld() {
        guard defaults.object(forKey: Self.key) != nil, owner == nil || addresses.contains(where: { AddressAccess.isIn($0) }) else { return }
        forget(signedIn: [])
    }
}
