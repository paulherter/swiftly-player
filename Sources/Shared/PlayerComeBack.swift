import Foundation
import JellyfinKit

/// **When a film whose stream broke off goes on by itself** (F-651; the same rules as `come_back.rs` of Windows and Linux).
///
/// The core gives a stream up that brings no picture for half a minute and leaves the rest to the viewer. A network that was
/// away for a minute and a half then needed a press on "Erneut versuchen". This says when the app presses it itself: only
/// while the server answers, with a growing gap between the tries, and not once the break is `limit` old, so that nothing
/// starts to play in a room somebody left long ago. Times are seconds of the clock on the wall, which goes on in sleep.
struct PlayerComeBack {
    enum Shown {
        /// The picture runs.
        case plays
        /// The stream broke off and the viewer had not paused.
        case broken
        /// Anything else (a pause, a load, the end).
        case other
    }

    /// Seconds after the break in which the film may go on by itself.
    static let limit = 300.0
    /// Seconds to the second try; every further gap is twice as long, up to `gapMost`.
    private static let gap = 5.0
    private static let gapMost = 60.0
    /// A break is over once the picture ran this many seconds: the next one counts anew.
    private static let over = 30.0
    /// Seconds without a look that mean the device slept: a break found then is as old as the last look before.
    private static let slept = 60.0

    private var since: Double?
    private var tries = 0
    /// No try before this.
    private var next = 0.0
    /// Since when the picture runs again.
    private var runs: Double?
    private var looked: Double?

    /// Follows what the player shows. `true`: a try is allowed now, if the server answers.
    mutating func due(_ shown: Shown, at now: Double) -> Bool {
        let last = looked ?? now
        looked = now
        if now < last {
            // The clock was set back: the times kept say nothing any more.
            if since != nil { since = now }
            next = now
            if runs != nil { runs = now }
        } else if now - last > Self.slept {
            since = since ?? last
            runs = nil
        }
        switch shown {
        case .plays:
            if since != nil {
                runs = runs ?? now
                if now - (runs ?? now) >= Self.over {
                    self = PlayerComeBack()
                    looked = now
                }
            }
            return false
        case .other:
            runs = nil
            return false
        case .broken:
            runs = nil
            since = since ?? now
            return now >= next && now - (since ?? now) <= Self.limit
        }
    }

    /// A try goes out: the next one waits longer.
    mutating func tried(at now: Double) {
        next = now + min(Self.gap * Double(1 << min(tries, 8)), Self.gapMost)
        tries += 1
    }
}

/// **What the engine was told last**, whoever asked for it: a key, the lock screen, the group, the sleep timer.
struct PlayerTold {
    /// It is to play, not to rest.
    private(set) var plays = false
    private var pausedAt = -Double.infinity
    private var playedBefore = false

    mutating func play() { plays = true }
    mutating func pause(at now: Double) {
        playedBefore = plays
        plays = false
        pausedAt = now
    }

    /// The engine plays or rests by a word that came past us (the button of the small window, the app's own pause).
    mutating func engine(plays now: Bool, at time: Double) {
        guard now != plays else { return }
        if now { play() } else { pause(at: time) }
    }

    /// The viewer left (the home screen of the Apple TV): coming back does not start the film by itself.
    mutating func leave() {
        plays = false
        playedBefore = false
    }

    /// The stream was found broken. The core pauses a stream it gives up in the same step: that is no pause of the viewer.
    mutating func broke(at now: Double) {
        if playedBefore, abs(now - pausedAt) < 1.5 { plays = true }
    }
}

/// Whether the server of a stream answers at all. Any answer counts, a refusal too: only silence keeps the film waiting.
enum StreamServer {
    static func answers(_ stream: URL) async -> Bool {
        guard var parts = URLComponents(url: stream, resolvingAgainstBaseURL: false) else { return false }
        // Nothing of the stream's address goes along: it carries the access key.
        parts.path = "/System/Info/Public"
        parts.query = nil
        parts.fragment = nil
        guard let url = parts.url else { return false }
        var ask = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 4)
        ask.httpMethod = "GET"
        return (try? await AddressCheck.session.data(for: ask))?.1 is HTTPURLResponse
    }
}
