import SwiftUI
import SwiftlyMusicCore

/// What the cover carousel compares: the same song is equal, whatever else changed (a picture that arrives
/// later replaces the one shown, it does not slide in as a second cover).
struct SongCover: Equatable {
    let id: String
    let image: UIImage?

    static func == (a: Self, b: Self) -> Bool { a.id == b.id }
}

/// Title and artist of one song, equal while it is the same song (they cross-fade only on a new song).
struct SongLine: Equatable {
    let id: String
    let text: String

    static func == (a: Self, b: Self) -> Bool { a.id == b.id }
}

/// Another device plays and the player mirrors it: the label the mini player and the Wiedergabe show in accent.
struct MirroredDevice: Equatable {
    let label: String
    /// An SF Symbol name of the icon map (`iphone`, `ipad`, `display`, `tv`).
    let icon: String
}

/// How the queue repeats.
enum RepeatMode: Equatable {
    case off, all, one
}

/// **What the mini player and the sheet show about the current song.**
///
/// A3/A4: only DEBUG fills it (`DebugNowPlaying.make()`). **A5/R6 replace it**: A5 feeds `tints` from the
/// core's `cover_tint` (`CoverTintFeeder`), A6/R4 drive the song, position and play state from the player
/// model (`now.step` is the signed direction of the last change); the views read only this surface, so they
/// stay as they are.
@MainActor
@Observable
final class NowPlayingSource {
    /// The id of the song; a new id is a song change.
    var id: String
    var title: String
    var artist: String
    var cover: UIImage?
    /// Counts the blurred covers that became ready (`CoverWash.prepare`), so the sheet re-reads the wash.
    var washRevision = 0
    var tints: SheetTints
    /// A line under the seek bar ("Verlustfrei"); `nil`: none.
    var quality: String?
    var isPlaying: Bool
    var isFavorite: Bool
    var shuffle: Bool = false
    var repeatMode: RepeatMode = .off
    var position: TimeInterval
    var duration: TimeInterval
    /// **The direction of the last song change**: positive = the next song, negative = the previous one
    /// (the core's `now.step`). 0 = unknown.
    var step: Int = 0
    /// A finger holds the seek bar: the source must not move the position meanwhile.
    var scrubbing = false
    /// Set while another device plays and this source mirrors it; the transport actions then go to that device.
    var device: MirroredDevice?
    /// The device button: opens "Abspielen auf".
    var onDevices: () -> Void = {}

    /// The lyrics of the running song (the core's part; the views read only this).
    var lyrics = LyricsPart(trackId: nil, state: .missing, lines: [], current: nil)
    /// The sleep timer (the core's part): the choice, the end on the core's clock (`monoNow`) and the fade.
    var sleep = SleepPart(choice: .off, endsAt: nil, fading: false)
    /// The core's sleep menu (title and options in order, the chosen one marked); `nil` in the DEBUG stand-in.
    var sleepMenu: () -> SleepMenu? = { nil }
    var onSleep: (SleepChoice) -> Void = { _ in }
    /// The core's monotonic clock in seconds; `sleep.endsAt` is on it.
    var monoNow: () -> Double = { 0 }
    /// The queue: played, running and upcoming rows, shuffle and repeat, and the title of a removal that can be undone.
    var queue = QueuePart(rows: [], current: nil, repeat: .off, shuffle: false, undoTitle: nil)

    #if DEBUG
    /// Proof runs only: a lifted queue row held by the script.
    var debugDrag: QueueDrag?
    #endif

    // The lyrics and queue actions (the player model's intents; the DEBUG stand-in edits its own copy).
    var onSeekToLyric: (Int) -> Void = { _ in }
    var onRetryLyrics: () -> Void = {}
    /// The synced line at a position in ms (the core's `lyricsLineAt`): the preview while the seek bar is held.
    var lyricsLineAt: (UInt64) -> Int? = { _ in nil }
    var onPlayFromQueue: (UInt64) -> Void = { _ in }
    var onRemoveFromQueue: (UInt64) -> Void = { _ in }
    /// Row indices of `queue.rows`; `to` counted in the new order.
    var onMoveInQueue: (_ from: Int, _ to: Int) -> Void = { _, _ in }
    var onRestoreRemoved: () -> Void = {}
    var onDismissUndo: () -> Void = {}
    var onClearUpcoming: () -> Void = {}

    // The actions go to whoever drives the source: the DEBUG stand-in now, the player model (A6/R4) later.
    var onNext: () -> Void = {}
    var onPrevious: () -> Void = {}
    var onSeek: (TimeInterval) -> Void = { _ in }
    /// The transport actions of a real player; without them (DEBUG stand-in) the source flips its own flags.
    var onTogglePlay: (() -> Void)?
    var onToggleFavorite: (() -> Void)?
    var onToggleShuffle: (() -> Void)?
    var onCycleRepeat: (() -> Void)?
    /// The mini player was swiped away: playback stops and the pill goes (`nil` for the DEBUG stand-in, which cannot).
    var onDismiss: (() -> Void)?

    init(id: String = "", title: String, artist: String, cover: UIImage?, tints: SheetTints, quality: String? = nil,
         isPlaying: Bool = true, isFavorite: Bool = false, position: TimeInterval = 0, duration: TimeInterval = 1) {
        self.id = id
        self.title = title
        self.artist = artist
        self.cover = cover
        self.tints = tints
        self.quality = quality
        self.isPlaying = isPlaying
        self.isFavorite = isFavorite
        self.position = position
        self.duration = duration
    }

    /// `tint/mini`, the tone of the mini player.
    var tint: SheetRGB { tints.mini }
    var progress: Double { duration > 0 ? min(max(position / duration, 0), 1) : 0 }

    /// The value the cover carousel and the cross-fades follow.
    var coverValue: SongCover { SongCover(id: id, image: cover) }
    var titleLine: SongLine { SongLine(id: id, text: title) }
    var artistLine: SongLine { SongLine(id: id, text: artist) }

    func togglePlay() { if let onTogglePlay { onTogglePlay() } else { isPlaying.toggle() } }
    func toggleFavorite() { if let onToggleFavorite { onToggleFavorite() } else { isFavorite.toggle() } }
    func toggleShuffle() { if let onToggleShuffle { onToggleShuffle() } else { shuffle.toggle() } }
    func cycleRepeat() {
        if let onCycleRepeat { onCycleRepeat(); return }
        switch repeatMode {
        case .off: repeatMode = .all
        case .all: repeatMode = .one
        case .one: repeatMode = .off
        }
    }
    func next() { onNext() }
    func previous() { onPrevious() }
}
