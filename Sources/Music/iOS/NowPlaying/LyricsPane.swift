import SwiftUI
import SwiftlyMusicCore

private typealias Tok = SwiftlyDesignTokens.Touch

/// **The lyrics in the Wiedergabe head** (Apple Music's behaviour, the Player's look).
///
/// Six states from the core (plus offline and the pane's own give-up, see `LyricsShown`), one view each, nothing mixed: synced lines (the current one bright, the sung and the
/// coming ones dimmed, the current line rests in the upper third, a tap seeks to it, a scroll by the finger pauses
/// the following for a few seconds), a plain text that scrolls freely, and the calm one-liners for loading, none,
/// switched off and failed. Only opacity and the scroll position move.
struct LyricsPane: View {
    let now: NowPlayingSource
    /// The pane is the one in front (a hidden pane does not follow or animate).
    let active: Bool
    /// The song whose load has not answered within `LyricsMetric.patience` (see `LyricsShown`).
    @State private var gaveUp: String?

    var body: some View {
        let part = now.lyrics
        let shown = LyricsShown(part.state, timedOut: part.state == .loading && gaveUp == part.trackId, online: AppCore.shared.session.online)
        Group {
            switch shown {
            case .synced:
                SyncedLyrics(lines: part.lines, current: shownLine(part), active: active) { now.onSeekToLyric($0) }
                    .id(part.trackId)
                    .creditBelow(credit(part), shown: part.source == .lrcLib)
            case .plain:
                PlainLyrics(lines: part.lines)
                    .id(part.trackId)
                    .creditBelow(credit(part), shown: part.source == .lrcLib)
            case .loading:
                LyricsSkeleton()
            case .none:
                PaneMessage(text: Text("Zu diesem Lied gibt es keinen Liedtext."))
            case .off:
                PaneMessage(text: Text("Liedtexte sind in den Einstellungen ausgeschaltet."))
            case .failed:
                PaneMessage(text: Text("Der Liedtext ließ sich nicht laden."),
                            button: (Text("Nochmal versuchen"), retry))
            case .offline:
                PaneMessage(text: Text("Du bist offline."),
                            button: (Text("Nochmal versuchen"), retry))
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("lyrics-pane")
        .accessibilityValue(Text(verbatim: shown.rawValue))
        // A load that never answers ends here: the clock runs while the pane waits and starts again with every song.
        .task(id: LoadClock(track: part.trackId, loading: part.state == .loading)) {
            guard part.state == .loading else { return }
            try? await Task.sleep(for: .seconds(LyricsMetric.patience))
            if !Task.isCancelled { gaveUp = part.trackId }
        }
        #if DEBUG
        .task { await LyricsBodyCount.speedUp(now) }
        #endif
    }

    private func retry() {
        gaveUp = nil
        now.onRetryLyrics()
    }

    private struct LoadClock: Hashable {
        let track: String?
        let loading: Bool
    }
}

/// **What the pane shows**: one value per case, every one with an end (the core's `loading` plus the pane's own
/// patience: after `LyricsMetric.patience` seconds without an answer the load counts as failed, or offline).
enum LyricsShown: String, Equatable {
    case loading, synced, plain, none, off, failed, offline

    init(_ state: LyricsState, timedOut: Bool, online: Bool) {
        switch state {
        case .synced: self = .synced
        case .plain: self = .plain
        case .missing: self = .none
        case .disabled: self = .off
        case .failed: self = online ? .failed : .offline
        case .loading: self = timedOut ? (online ? .failed : .offline) : .loading
        }
    }
}

extension LyricsPane {
    /// The line to light: the core's own while the song plays; while a finger holds the seek bar, the line at the
    /// held position (`lyricsLineAt`), so the text runs along with the thumb. `now.position` is read only then,
    /// so a playing song does not redraw the pane ten times a second.
    @MainActor
    fileprivate func shownLine(_ part: LyricsPart) -> Int? {
        if now.scrubbing { return now.lyricsLineAt(UInt64(max(now.position, 0) * 1000)) }
        return part.current.map { Int($0) }
    }

    /// "Text von LrcLib" in small quiet type under the lines, only for text that came from LrcLib.
    @ViewBuilder
    fileprivate func credit(_ part: LyricsPart) -> some View {
        if part.source == .lrcLib {
            Text("Text von LrcLib")
                .growing(Theme.captionDefaultStep)
                .foregroundStyle(Theme.fontVeryQuiet)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, LyricsMetric.side)
        }
    }
}

private extension View {
    /// The credit stands under the lines, above the pane's own soft bottom edge; the lines fade out above it
    /// (their own edge), so no line runs through the credit.
    @ViewBuilder
    func creditBelow<C: View>(_ credit: C, shown: Bool) -> some View {
        if shown {
            VStack(spacing: 0) {
                mask {
                    VStack(spacing: 0) {
                        Color.black   // token-lint: allow soft edge mask
                        PaneEdge(rising: false)
                            .frame(height: 24)   // token-lint: allow soft edge mask
                    }
                }
                credit
                    .padding(.top, 6)      // token-lint: allow credit under the faded lines
                    .padding(.bottom, 60)  // token-lint: allow credit above the pane's 56 pt soft bottom edge
            }
        } else {
            self
        }
    }
}

/// How the lines of both modes stand: 28 bold like the page titles, the same gap and inset as the old app.
fileprivate enum LyricsMetric {
    static let side = CGFloat(Tok.musicSheetInset) - 9   // token-lint: allow old app lyrics inset 26
    static let gap: CGFloat = 18                           // token-lint: allow old app lyrics line gap
    /// The sung lines and the coming ones (old app: #5C5C5C and #989898 on the dark ground).
    static let sung: Double = 0.36                         // token-lint: allow old app sung lines
    static let coming: Double = 0.6                        // token-lint: allow old app coming lines
    /// Where the current line rests, as a share of the pane's height (the upper third).
    static let rest: CGFloat = 0.33                        // token-lint: allow a third of the pane, like Apple Music
    /// How long a scroll by the finger pauses the following.
    static let pause: TimeInterval = 4                     // token-lint: allow old app follow pause
    /// How long the skeleton waits for an answer before the pane gives up.
    static let patience: TimeInterval = 12                 // token-lint: allow lyrics load timeout
}

private struct SyncedLyrics: View {
    let lines: [LyricsLine]
    let current: Int?
    let active: Bool
    let seek: (Int) -> Void

    @State private var touched: Date?
    @State private var height: CGFloat = 600   // token-lint: allow first guess until measured

    var body: some View {
        #if DEBUG
        let _ = LyricsBodyCount.hostBody()
        #endif
        ScrollViewReader { reader in
            ScrollView {
                VStack(alignment: .leading, spacing: LyricsMetric.gap) {
                    ForEach(lines.indices, id: \.self) { i in
                        line(i)
                    }
                }
                .padding(.horizontal, LyricsMetric.side)
                .padding(.top, 8)   // token-lint: allow first line clear of the soft top edge
                // So the last lines can still come up to the resting place.
                .padding(.bottom, height * (1 - LyricsMetric.rest))
                // The lit line changes by opacity only: the standard change, a short fade under Reduce Motion.
                .animation(active ? Motion.change : nil, value: current)
            }
            .scrollIndicators(.hidden)
            .onScrollPhaseChange { _, new in
                if new == .interacting { touched = Date() }
            }
            .onChange(of: current) { _, new in
                #if DEBUG
                LyricsBodyCount.currentChanged(new)
                #endif
                guard let new, active else { return }
                if let touched, Date().timeIntervalSince(touched) < LyricsMetric.pause { return }
                withAnimation(Theme.motionReduced ? nil : .smooth(duration: 0.45)) {   // token-lint: allow old app follow 0.45 s
                    reader.scrollTo(new, anchor: UnitPoint(x: 0, y: LyricsMetric.rest))
                }
            }
            .onAppear {
                if let current { reader.scrollTo(current, anchor: UnitPoint(x: 0, y: LyricsMetric.rest)) }
            }
        }
        .onGeometryChange(for: CGFloat.self, of: { $0.size.height }, action: { height = $0 })
    }

    /// How bright line `i` stands: the current one full, the sung and the coming ones dimmed.
    private func level(_ i: Int) -> Double {
        current == nil ? LyricsMetric.coming
            : i == current ? 1 : (i < (current ?? 0) ? LyricsMetric.sung : LyricsMetric.coming)
    }

    private func line(_ i: Int) -> some View {
        LyricLine(index: i, text: lines[i].text, level: level(i), isCurrent: i == current) { index in
            touched = nil
            seek(index)
        }
        .equatable()
    }
}

/// **One synced line.** Its inputs are plain values and `==` ignores the tap closure, so a change of the lit line
/// re-evaluates only the two lines whose level changed, not all of them (a song has 60 to 100).
private struct LyricLine: View, Equatable {
    let index: Int
    let text: String
    let level: Double
    let isCurrent: Bool
    let tap: (Int) -> Void

    nonisolated static func == (a: LyricLine, b: LyricLine) -> Bool {
        a.index == b.index && a.text == b.text && a.level == b.level && a.isCurrent == b.isCurrent
    }

    var body: some View {
        #if DEBUG
        let _ = LyricsBodyCount.lineBody(index)
        #endif
        Button {
            tap(index)
        } label: {
            Text(verbatim: text.allSatisfy(\.isWhitespace) ? "…" : text)
                .font(Theme.subpageTitle)
                .tracking(CGFloat(Theme.lockSubpage))
                .foregroundStyle(Theme.font)
                .opacity(level)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .id(index)
        .accessibilityAddTraits(isCurrent ? .isSelected : [])
    }
}

private struct PlainLyrics: View {
    let lines: [LyricsLine]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: LyricsMetric.gap) {
                ForEach(lines.indices, id: \.self) { i in
                    if lines[i].text.allSatisfy(\.isWhitespace) {
                        Color.clear.frame(height: LyricsMetric.gap)   // a pause between verses
                    } else {
                        Text(verbatim: lines[i].text)
                            .font(Theme.rail)
                            .foregroundStyle(Theme.font)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
            .padding(.horizontal, LyricsMetric.side)
            .padding(.top, 8)      // token-lint: allow first line clear of the soft top edge
            .padding(.bottom, 24)  // token-lint: allow last line clear of the soft bottom edge
        }
        .scrollIndicators(.hidden)
    }
}

/// Four quiet bars of the size of lines while the lyrics are on their way (final size, no jump when they arrive).
private struct LyricsSkeleton: View {
    private static let widths: [CGFloat] = [0.7, 0.5, 0.78, 0.4]   // token-lint: allow placeholder widths

    var body: some View {
        VStack(alignment: .leading, spacing: LyricsMetric.gap) {
            ForEach(Self.widths.indices, id: \.self) { i in
                GeometryReader { g in
                    RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous)
                        .fill(Theme.raised)
                        .frame(width: g.size.width * Self.widths[i], height: 28)   // token-lint: allow one 28 pt line
                }
                .frame(height: 28)   // token-lint: allow one 28 pt line
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, LyricsMetric.side)
        .padding(.top, 8)   // token-lint: allow first line clear of the soft top edge
        .accessibilityHidden(true)
    }
}
