import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Lyrics beside the cover: synced lines (the current one bright and kept in the upper third, a click seeks), plain
/// text that scrolls freely, and one calm line for loading, failed and missing. Same core calls as the phone.
struct MusicMacLyricsPane: View {
    let player: PlayerModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// When the user last scrolled by hand: the follow rests for `pause` seconds after that (as the phone's pane).
    @State private var touched: Date?
    private static let pause: TimeInterval = 4   // token-lint: allow same as the phone's lyrics follow pause

    /// The song whose load has not answered within `patience` seconds: it counts as failed (the phone's `LyricsShown`).
    @State private var gaveUp: String?
    private static let patience: TimeInterval = 12   // token-lint: allow same as the phone's lyrics load timeout

    private struct LoadClock: Hashable {
        let track: String?
        let loading: Bool
    }

    var body: some View {
        let lyrics = player.lyrics
        content(lyrics)
            // A load that never answers ends here: the clock runs while the pane waits and starts again with every song.
            .task(id: LoadClock(track: lyrics.trackId, loading: lyrics.state == .loading)) {
                guard lyrics.state == .loading else { return }
                try? await Task.sleep(for: .seconds(Self.patience))
                if !Task.isCancelled { gaveUp = lyrics.trackId }
            }
    }

    @ViewBuilder private func content(_ lyrics: LyricsPart) -> some View {
        let timedOut = lyrics.state == .loading && gaveUp == lyrics.trackId
        switch timedOut ? LyricsState.failed : lyrics.state {
        case .synced, .plain:
            let synced = lyrics.state == .synced
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                        ForEach(Array(lyrics.lines.enumerated()), id: \.offset) { index, line in
                            let current = lyrics.current.map { Int($0) == index } ?? false
                            MusicMacLyricLine(text: line.text, synced: synced, current: current, index: index, player: player)
                                .equatable()
                                .id(index)
                        }
                        if lyrics.source == .lrcLib {
                            Text("Text von LrcLib")
                                .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
                                .foregroundStyle(Theme.fontVeryQuiet)
                        }
                    }
                }
                .scrollIndicators(.hidden)
                .onScrollPhaseChange { _, new in
                    if new == .interacting { touched = Date() }
                }
                .onAppear { follow(lyrics.current, proxy, animated: false) }
                .onChange(of: lyrics.current) { _, new in
                    if let touched, Date().timeIntervalSince(touched) < Self.pause { return }
                    follow(new, proxy, animated: true)
                }
                .onChange(of: lyrics.trackId) { _, _ in follow(lyrics.current, proxy, animated: false) }
            }
            .id(lyrics.trackId)
        case .loading:
            note(Text("Liedtext wird geladen"))
        case .failed:
            VStack(spacing: SwiftlyTokens.Spacing.md) {
                note(AppCore.shared.session.online ? Text("Der Liedtext ließ sich nicht laden.") : Text("Du bist offline."))
                Button("Nochmal versuchen") { gaveUp = nil; player.retryLyrics() }.buttonStyle(.plain).foregroundStyle(Theme.accent)
            }
        case .disabled:
            note(Text("Liedtexte sind in den Einstellungen ausgeschaltet."))
        case .missing:
            note(Text("Zu diesem Lied gibt es keinen Liedtext."))
        }
    }

    /// Keeps the current line in view; reduced motion jumps instead of gliding.
    private func follow(_ line: UInt32?, _ proxy: ScrollViewProxy, animated: Bool) {
        guard let line else { return }
        let target = UnitPoint(x: 0.5, y: 0.3)   // token-lint: allow current line rests in the upper third
        if animated && !reduceMotion {
            withAnimation(SwiftlyMotion.standard) { proxy.scrollTo(Int(line), anchor: target) }
        } else {
            proxy.scrollTo(Int(line), anchor: target)
        }
    }

    private func note(_ text: Text) -> some View {
        text.font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.fontQuiet)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// The queue like the phone's: "Läuft gerade", "Als Nächstes" (drag to reorder, Delete or the menu removes, "Alle
/// entfernen" with "Rückgängig") and the played rows quiet at the end. A double click plays from a row.
struct MusicMacQueuePane: View {
    let player: PlayerModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let queue = player.queue
        let rows = queue.rows
        ZStack(alignment: .bottom) {
            if rows.isEmpty {
                Text("Die Warteschlange ist leer")
                    .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.fontQuiet)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                MusicMacQueueList(player: player, rows: rows).equatable()
            }
            undo(queue)
        }
        .animation(Motion.noticeEase, value: queue.undoTitle)
    }

    /// The notice after a removal: five seconds of "Rückgängig", then it is over.
    @ViewBuilder private func undo(_ queue: QueuePart) -> some View {
        if let name = queue.undoTitle {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                Text(name.isEmpty ? String(localized: "Aus der Warteschlange entfernt") : String(localized: "„\(name)“ entfernt"))
                    .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                    .foregroundStyle(Theme.font)
                    .lineLimit(1).truncationMode(.middle)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button("Rückgängig") { player.restoreRemoved() }
                    .buttonStyle(Theme.PressButton())
                    .pointerStyle(.link)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .foregroundStyle(Theme.accent)
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.lg)
            .padding(.vertical, SwiftlyTokens.Spacing.md)
            .background(Theme.raised, in: Capsule())
            .padding(SwiftlyTokens.Spacing.md)
            .transition(Motion.notice)
            .task(id: "\(name)#\(queue.rows.count)") {
                try? await Task.sleep(for: .seconds(5))
                if !Task.isCancelled { player.dismissUndo() }
            }
        }
    }
}

/// The queue's list. Equatable on the rows: the place splits and the row ids are computed in this body, which runs only
/// when the rows change (not for the undo notice, shuffle or repeat changes of the pane around it).
@MainActor
private struct MusicMacQueueList: View, @MainActor Equatable {
    let player: PlayerModel
    let rows: [QueueRow]
    // Derived once per rows value (one pass), not per body.
    private let current: [QueueRow]
    private let upcoming: [QueueRow]
    private let played: [QueueRow]
    private let base: Int
    private let ids: [UInt64]
    @State private var selection: UInt64?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(player: PlayerModel, rows: [QueueRow]) {
        self.player = player
        self.rows = rows
        var current: [QueueRow] = [], upcoming: [QueueRow] = [], played: [QueueRow] = []
        var base: Int?
        for (index, row) in rows.enumerated() {
            switch row.place {
            case .current: current.append(row)
            case .upcoming: upcoming.append(row); if base == nil { base = index }
            case .played: played.append(row)
            @unknown default: break
            }
        }
        self.current = current
        self.upcoming = upcoming
        self.played = played
        self.base = base ?? rows.count
        self.ids = rows.map(\.entry)
    }

    static func == (a: Self, b: Self) -> Bool { a.rows == b.rows && a.player === b.player }

    var body: some View {
        List(selection: $selection) {
                    if !current.isEmpty {
                        Section { ForEach(current, id: \.entry) { row in line(row) } } header: { title(Text("Läuft gerade")) }
                    }
                    Section {
                        ForEach(upcoming, id: \.entry) { row in line(row) }
                            .onMove { source, destination in
                                guard let from = source.first else { return }
                                let a = base + from, before = base + destination
                                player.moveInQueue(from: a, to: before > a ? before - 1 : before)
                            }
                            .onDelete { offsets in offsets.map { upcoming[$0].entry }.forEach { player.removeFromQueue($0) } }
                        if upcoming.isEmpty {
                            Text("Danach kommt nichts mehr.")
                                .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.fontVeryQuiet)
                                .listRowSeparator(.hidden).listRowBackground(Color.clear)
                        }
                    } header: {
                        HStack {
                            title(Text("Als Nächstes"))
                            Spacer(minLength: 0)
                            if !upcoming.isEmpty {
                                Button("Alle entfernen") { player.clearUpcoming() }
                                    .buttonStyle(.plain)
                                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                                    .foregroundStyle(Theme.fontQuiet)
                            }
                        }
                    }
                    if !played.isEmpty {
                        Section { ForEach(played, id: \.entry) { row in line(row) } } header: { title(Text("Gespielt")) }
                    }
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
                .scrollIndicators(.hidden)
                .onKeyPress(.return) {
                    guard let id = selection, rows.contains(where: { $0.entry == id }) else { return .ignored }
                    player.playFromQueue(id)
                    return .handled
                }
                .onDeleteCommand {
                    if let id = selection, upcoming.contains(where: { $0.entry == id }) { player.removeFromQueue(id) }
                }
                .animation(reduceMotion ? nil : SwiftlyMotion.quick, value: ids)
    }

    private func title(_ text: Text) -> some View {
        text.font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontQuiet)
            .accessibilityAddTraits(.isHeader)
    }

    private func line(_ row: QueueRow) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            let address = (row.cover?.px120 ?? row.cover?.px300).flatMap(URL.init(string:))
            Picture(url: address, width: 40, height: 40, corner: SwiftlyTokens.Radius.small, symbolText: "music.note.list", characterSize: 16)   // token-lint: allow queue cover
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: row.title)
                    .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                    .foregroundStyle(row.place == .current ? Theme.accent : Theme.font)
                    .lineLimit(1)
                if let artist = row.artist, !artist.isEmpty {
                    Text(verbatim: artist)
                        .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let length = row.duration {
                Text(verbatim: PlayerClock.text(length))
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .monospacedDigit()
                    .foregroundStyle(Theme.fontQuiet)
            }
        }
        .padding(.vertical, SwiftlyTokens.Spacing.xs)
        .opacity(row.place == .played ? 0.5 : 1)   // token-lint: allow played rows step back
        .contentShape(Rectangle())
        .onTapGesture(count: 2) { player.playFromQueue(row.entry) }
        .tag(row.entry)
        .listRowSeparator(.hidden)
        .listRowBackground(Color.clear)
        .contextMenu {
            Button("Abspielen") { player.playFromQueue(row.entry) }
            if row.place == .upcoming {
                Button("Aus der Warteschlange entfernen", role: .destructive) { player.removeFromQueue(row.entry) }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [row.title, row.artist, row.duration.map { PlayerClock.text($0) }]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")))
        .accessibilityAddTraits(row.place == .current ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default) { player.playFromQueue(row.entry) }
        .accessibilityAction(named: Text("Abspielen")) { player.playFromQueue(row.entry) }
        .accessibilityActions {
            if row.place == .upcoming, let at = upcoming.firstIndex(where: { $0.entry == row.entry }) {
                if at > 0 { Button(String(localized: "Nach oben")) { player.moveInQueue(from: base + at, to: base + at - 1) } }
                if at + 1 < upcoming.count { Button(String(localized: "Nach unten")) { player.moveInQueue(from: base + at, to: base + at + 1) } }
                Button(String(localized: "Aus der Warteschlange entfernen")) { player.removeFromQueue(row.entry) }
            }
        }
    }
}

/// One lyric line. Equatable on text and state: when the current line moves, only the two lines that change are rebuilt.
@MainActor
private struct MusicMacLyricLine: View, @MainActor Equatable {
    let text: String
    let synced: Bool
    let current: Bool
    let index: Int
    let player: PlayerModel

    static func == (a: Self, b: Self) -> Bool {
        a.text == b.text && a.synced == b.synced && a.current == b.current && a.index == b.index && a.player === b.player
    }

    var body: some View {
        if synced {
            Button { player.seekToLyric(index) } label: { line }
                .buttonStyle(.plain)
                .accessibilityAddTraits(current ? .isSelected : [])
        } else {
            // Unsynced lyrics are plain text: nothing to press, nothing for VoiceOver to announce as a disabled button.
            line
        }
    }

    private var line: some View {
        Text(verbatim: text)
            .swiftlyText(SwiftlyTokens.TypeScale.titleLarge)
            .foregroundStyle(current || !synced ? Theme.font : Theme.fontQuiet)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
    }
}
