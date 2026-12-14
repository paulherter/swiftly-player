import Foundation

/// Where the app runs, as far as the support prompt cares.
public enum SupportPlatform: String, Codable, Sendable, CaseIterable {
    case iPhone = "iPhone"
    case iPad = "iPad"
    case mac = "mac"
    case appleTV = "appleTV"
    case android = "android"
    case androidTV = "androidTV"
    case linux = "linux"
    case windows = "windows"
}

/// **When to show the support notice at the top of Home: one pure decision, the same on every platform.**
///
/// The heart (the always-visible "Support Swiftly" entry) is always there. The notice (`showsCard`) comes first no
/// earlier than 14 days after the first launch, then at most once every 60 days (`sheetShownAt` holds the dates, an
/// older name for the same record). Never for a supporter, during playback, or in the first 60 seconds after the app
/// started. There is no popup and no sheet that asks by itself. Mirrors `SupportPrompt` in the Rust core.
public enum SupportPrompt {
    public static let day: TimeInterval = 86_400

    public static let quietAfterLaunch: TimeInterval = 60
    public static let noticeDelay: TimeInterval = 14 * day
    public static let noticeSpacing: TimeInterval = 60 * day

    /// Everything the decision looks at. `now` is the injected clock.
    public struct Context: Sendable {
        public var now: Date
        public var status: SupportStatus
        public var usage: SupportUsage
        public var history: SupportPromptHistory
        public var isPlaying: Bool
        public var secondsSinceLaunch: TimeInterval
        public var platform: SupportPlatform

        public init(now: Date, status: SupportStatus, usage: SupportUsage,
                    history: SupportPromptHistory, isPlaying: Bool,
                    secondsSinceLaunch: TimeInterval, platform: SupportPlatform) {
            self.now = now
            self.status = status
            self.usage = usage
            self.history = history
            self.isPlaying = isPlaying
            self.secondsSinceLaunch = secondsSinceLaunch
            self.platform = platform
        }
    }

    public struct Decision: Sendable, Equatable {
        /// The "Support Swiftly" entry in Settings and About. Always true.
        public var showsHeart: Bool
        /// The rare, closable notice at the top of Home.
        public var showsCard: Bool

        public init(showsHeart: Bool = true, showsCard: Bool) {
            self.showsHeart = showsHeart
            self.showsCard = showsCard
        }
    }

    public static func decide(_ context: Context, calendar: Calendar = Calendar(identifier: .gregorian)) -> Decision {
        Decision(showsCard: noticeIsDue(context))
    }

    static func noticeIsDue(_ context: Context) -> Bool {
        guard !context.status.isSupporter,
              !context.isPlaying,
              context.secondsSinceLaunch >= quietAfterLaunch,
              !context.history.cardDismissed,
              let firstLaunch = context.usage.firstLaunch,
              context.now.timeIntervalSince(firstLaunch) >= noticeDelay
        else { return false }
        if let until = context.history.cardSnoozedUntil, context.now < until { return false }
        if let last = context.history.sheetShownAt.max(), context.now.timeIntervalSince(last) < noticeSpacing { return false }
        return true
    }
}

// MARK: - Watch time

/// **What the apps feed with playback progress.** Call it from the same place that reports
/// progress to the server (the 500 ms playback tick is fine too), on the actor that owns
/// the counter.
public protocol WatchTimeFeed {
    /// One observation: is the video playing right now?
    mutating func playbackProgress(isPlaying: Bool, at now: Date)
    /// Playback ended, the player closed, or the app went to the background.
    mutating func playbackStopped(at now: Date)
}

/// **Sums the seconds that were actually played.** Local only, never sent.
///
/// The time between two observations counts when the earlier one said "playing". A gap
/// longer than `maximumGap` (the app was suspended, the device slept) or a clock that went
/// backwards counts nothing, so the number can only undercount, never inflate.
public struct WatchTimeCounter: WatchTimeFeed, Sendable, Equatable {
    /// Progress arrives every 0.5 to 10 seconds; anything much longer is not watching.
    public static let maximumGap: TimeInterval = 30
    /// How much unsaved time is worth one write to storage.
    public static let saveEvery: TimeInterval = 60

    public private(set) var totalSeconds: Double
    public private(set) var unsavedSeconds: Double = 0
    private var playingSince: Date?

    public init(totalSeconds: Double = 0) {
        self.totalSeconds = max(0, totalSeconds)
    }

    /// Whole hours, for "You have watched 25 hours with Swiftly."
    public var watchedHours: Int {
        Int(min(totalSeconds / 3_600, Double(Int32.max)))
    }

    /// True once enough time has piled up to store it (`SupportStore.save(_:)`).
    public var needsSave: Bool {
        unsavedSeconds >= Self.saveEvery
    }

    public mutating func playbackProgress(isPlaying: Bool, at now: Date) {
        countUntil(now)
        playingSince = isPlaying ? now : nil
    }

    public mutating func playbackStopped(at now: Date) {
        countUntil(now)
        playingSince = nil
    }

    public mutating func markSaved() {
        unsavedSeconds = 0
    }

    private mutating func countUntil(_ now: Date) {
        guard let since = playingSince else { return }
        let gap = now.timeIntervalSince(since)
        guard gap > 0, gap <= Self.maximumGap else { return }
        totalSeconds += gap
        unsavedSeconds += gap
    }
}
