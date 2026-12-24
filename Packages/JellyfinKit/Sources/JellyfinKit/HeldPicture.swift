import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// **A picture address without the token.** Where a Plex server is asked over http, its picture addresses carry
/// `held-<number>` in the place of the token (`swiftly_images::held`). ``ImageKey`` leaves the token out, so the memory finds
/// a picture under such an address as ever; only a fetch asks for the real address, at that moment.
public enum HeldPicture {
    /// Gives the real address of a held one, `nil` when nobody proved to be the server.
    public typealias Settler = @Sendable (URL) async -> URL?

    private static let lock = NSLock()
    nonisolated(unsafe) private static var settler: Settler?

    /// Who settles held addresses. Set once at launch.
    public static func settle(with new: @escaping Settler) {
        lock.lock(); defer { lock.unlock() }
        settler = new
    }

    public static func isHeld(_ url: URL) -> Bool {
        url.query?.contains("X-Plex-Token=held-") == true
    }

    private static func current() -> Settler? {
        lock.lock(); defer { lock.unlock() }
        return settler
    }

    /// The address to fetch from. Throws when nothing may be asked.
    public static func real(_ url: URL) async throws -> URL {
        guard isHeld(url) else { return url }
        guard let real = await current()?(url), !isHeld(real) else { throw URLError(.cannotConnectToHost) }
        return real
    }
}

public extension URLRequest {
    /// ``withOwnHeaders(_:)`` for a picture or subtitle whose address may still wait (``HeldPicture``).
    static func settled(_ url: URL) async throws -> URLRequest {
        withOwnHeaders(try await HeldPicture.real(url))
    }
}
