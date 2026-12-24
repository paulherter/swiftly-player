import Foundation

/// Which kind of failure a client call hit: the same groups as the core's `ErrorTopic`, for the Swift clients' own
/// errors (`JellyfinError`, `PlexError`, `URLError`). The app turns it into its page state (`Trouble`); no page compares
/// error text.
public enum FailureTopic: Equatable, Sendable {
    /// The request did not get through (offline, timeout, certificate, no address answered).
    case network
    /// The server refused the sign-in (401, `notAuthenticated`).
    case auth
    /// The sign-in is fine, the server does not allow this (403); the body may say why.
    case forbidden(body: String?)
    /// The server answered with an error.
    case server
    /// The answer could not be read.
    case decode

    public init(_ error: any Error) {
        switch error {
        case let e as JellyfinError:
            switch e {
            case .notAuthenticated: self = .auth
            case .http(401, _): self = .auth
            case .http(403, let body): self = .forbidden(body: body)
            case .http: self = .server
            case .decoding: self = .decode
            case .network, .certificate, .transport, .invalidServerURL: self = .network
            case .twoFactor, .noPlayableSource, .playbackRejected: self = .server
            }
        case let e as PlexError:
            switch e {
            case .serverUnreachable: self = .network
            default: self = .server
            }
        case is URLError, is CancellationError: self = .network
        case is DecodingError: self = .decode
        default: self = .server
        }
    }
}
