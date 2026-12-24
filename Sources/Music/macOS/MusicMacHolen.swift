import AppKit
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

// **Holen (DroppedNeedle) on the Mac.** The same core calls, states and words as the phone's `HolenParts` (ring, button,
// row, words); the state of an item is read from `MusicSession.dropped` by its key. Without DroppedNeedle
// (`dropped.connected == false`) none of these is drawn. Nothing here talks to a server itself.

/// Opens an outside title: its library page when it is there, else the outside album page (songs have none).
@MainActor
enum MusicMacHolenOpen {
    static func key(_ key: String) {
        let dropped = AppCore.shared.session.dropped
        if case .inLibrary(let id?) = dropped.state(of: key) { MusicMacNavigator.shared.openAlbum(id: id) }
        else if key.hasPrefix("album:") { MusicMacNavigator.shared.openOutsideAlbum(key: key) }
    }
}
// MARK: - Rows

/// One thing outside the library as a row: cover, title, a quiet line (or the words of its state) and the ring.
struct MusicMacHolenRow: View {
    let key: String
    let title: String
    let line: String?
    let imageUrl: String?
    let open: () -> Void
    private let dropped = AppCore.shared.session.dropped
    @State private var hovered = false

    var body: some View {
        let words = HolenWords.line(for: key, in: dropped)
        HStack(spacing: 0) {
            Button(action: open) {
                HStack(spacing: 12) {   // token-lint: allow cover to title
                    DnCover(url: imageUrl, side: 44)   // token-lint: allow row cover, as the Mac's song rows
                    VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                        Text(verbatim: title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                        if let text = words?.text ?? line {
                            Text(verbatim: text).font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                                .foregroundStyle(words?.tone.colour ?? Theme.fontQuiet).lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.leading, MusicMacAlbumMetric.rowInset)
                .frame(minHeight: 56)   // token-lint: allow row height
                .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            .pointerStyle(.link)
            HolenRing(key: key).padding(.trailing, 4)   // token-lint: allow ring box
        }
        .background(hovered ? Theme.hoverArea : .clear, in: RoundedRectangle(cornerRadius: MusicMacAlbumMetric.rowCorner, style: .continuous))
        .contrastOutline(RoundedRectangle(cornerRadius: MusicMacAlbumMetric.rowCorner, style: .continuous), shown: hovered)
        .onHover { hovered = $0 }
        .accessibilityElement(children: .contain)
    }
}

/// One chart row: place, cover, title and artist, the ring while the title is not in the library.
struct MusicMacChartRow: View {
    let rank: Int
    let tile: Tile
    private let dropped = AppCore.shared.session.dropped
    @State private var hovered = false

    var body: some View {
        let key: String? = if case .outside(let key) = tile.target { key } else { nil }
        let opens: (() -> Void)? = key.map { key in { MusicMacHolenOpen.key(key) } }
        HStack(spacing: 0) {
            Button { opens?() } label: {
                HStack(spacing: 12) {   // token-lint: allow place to cover
                    Text(verbatim: String(rank)).font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).monospacedDigit()
                        .foregroundStyle(Theme.fontVeryQuiet).frame(width: 22)   // token-lint: allow chart place column
                    MusicMacCover(urls: tile.images, side: 44)   // token-lint: allow row cover
                        .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
                    VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to line
                        Text(verbatim: tile.title).font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                        if let line = tile.line {
                            Text(verbatim: line).font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.leading, MusicMacAlbumMetric.rowInset)
                .frame(minHeight: 56)   // token-lint: allow row height
                .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            .pointerStyle(.link)
            if let key, !inLibrary(key) {
                HolenRing(key: key).padding(.trailing, 4)   // token-lint: allow ring box
            } else {
                Color.clear.frame(width: 40, height: 36)   // token-lint: allow keeps the text column the same width
            }
        }
        .background(hovered ? Theme.hoverArea : .clear, in: RoundedRectangle(cornerRadius: MusicMacAlbumMetric.rowCorner, style: .continuous))
        .contrastOutline(RoundedRectangle(cornerRadius: MusicMacAlbumMetric.rowCorner, style: .continuous), shown: hovered)
        .onHover { hovered = $0 }
        .accessibilityElement(children: .contain)
    }

    private func inLibrary(_ key: String) -> Bool {
        if case .inLibrary = dropped.state(of: key) { true } else { false }
    }
}

/// **The Charts rail of Start:** ranked rows, four to a column, the columns scroll sideways.
struct MusicMacChartsRail: View {
    let tiles: [Tile]
    var pager: MusicMacRailPager?
    private static let perColumn = 4
    static let columnWidth: CGFloat = 360   // token-lint: allow chart column on the desktop

    var body: some View {
        let columns = stride(from: 0, to: tiles.count, by: Self.perColumn).map { Array(tiles[$0 ..< min($0 + Self.perColumn, tiles.count)]) }
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(alignment: .top, spacing: MusicMacMetric.tileGap) {
                ForEach(Array(columns.enumerated()), id: \.offset) { column, rows in
                    VStack(spacing: 0) {
                        ForEach(Array(rows.enumerated()), id: \.element.rowKey) { index, tile in
                            MusicMacChartRow(rank: column * Self.perColumn + index + 1, tile: tile)
                        }
                    }
                    .frame(width: Self.columnWidth)
                }
            }
            .padding(.horizontal, MusicMacMetric.margin - MusicMacAlbumMetric.rowInset)
        }
        .musicMacPaging(pager)
    }
}

// MARK: - The outside album page

/// **The page of an album or single that is not in the library:** the album page's frame (head left, songs right), "Album
/// holen" under the head, a ring on every song. One phase enum: loading, page, not found.
struct MusicMacOutsideAlbum: View {
    let key: String
    let back: () -> Void

    private enum Phase { case loading, page(OutsideAlbum), missing }
    @State private var phase: Phase = .loading
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        MusicMacTrackPage(identifier: "music-outside-album", state: state, back: back, play: { _ in },
                          cover: { if case .page(let album) = phase { URL(string: album.imageUrl ?? "") } else { nil } }(),
                          trailing: { track in AnyView(HolenRing(key: track.id)) })
            .task(id: key) { await load() }
    }

    private var state: MusicMacTrackPageState<AnyView> {
        switch phase {
        case .loading: .loading
        case .missing:
            .error(message: String(localized: "Nichts Passendes gefunden"), retryLabel: String(localized: "Nochmal versuchen"),
                   retry: { Task { await load() } })
        case .page(let album):
            .loaded(head: head(album), tracks: album.tracks.map {
                MusicMacTrack(id: $0.key, index: Int($0.index), number: Int($0.index), title: $0.title, extra: nil,
                              duration: $0.duration, playing: false, favourite: false)
            })
        }
    }

    private func head(_ album: OutsideAlbum) -> AnyView {
        let kind: OutsideKind = album.kindLabel == nil || album.kindLabel == String(localized: "Album") ? .album : .single
        return AnyView(VStack(alignment: .leading, spacing: MusicMacAlbumMetric.headGap) {
            MusicMacPageHead(title: album.title, line: album.artist, facts: Self.facts(album), buttons: nil) {
                DnCover(url: album.imageUrl, side: MusicMacAlbumMetric.cover, corner: 0)
            }
            HolenButton(key: album.key, kind: kind) { id in MusicMacNavigator.shared.openAlbum(id: id) }
        })
    }

    private func load() async {
        phase = .loading
        if let album = await dropped.albumPage(key) { phase = .page(album) } else { phase = .missing }
    }

    private static func facts(_ album: OutsideAlbum) -> String {
        var parts: [String] = []
        if let label = album.kindLabel { parts.append(label) }
        if let year = album.year { parts.append(String(year)) }
        if !album.tracks.isEmpty { parts.append(String(localized: "\(album.tracks.count) Lieder")) }
        return parts.joined(separator: " · ")
    }
}

// MARK: - Wird geholt

/// **"Wird geholt":** one list, sorted by the core; the state in the second line, the ring starts, stops or asks again.
struct MusicMacFetching: View {
    let back: () -> Void
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let part = dropped.part
        MusicMacAllFrame(title: String(localized: "Wird geholt"), identifier: "music-fetching", back: back) {
            if part.connection == .unreachable {
                MusicMacStartMessage(title: String(localized: "DroppedNeedle ist gerade nicht erreichbar. Was schon geholt wird, läuft dort weiter."),
                                     line: nil, button: String(localized: "Nochmal versuchen")) { dropped.refresh() }
            } else if part.downloads.isEmpty {
                MusicMacStartMessage(title: String(localized: "Gerade wird nichts geholt. Such einen Künstler und tipp auf den Pfeil."),
                                     line: nil, button: String(localized: "Suchen")) { MusicMacNavigator.shared.requestSearch() }
            } else {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(part.downloads, id: \.key) { row in
                        MusicMacHolenRow(key: row.key, title: row.title, line: row.artist, imageUrl: row.imageUrl) { open(row) }
                    }
                    Text("Was fertig ist, steht danach ganz normal in deiner Bibliothek. Fertige Zeilen verschwinden hier nach einem Tag.")
                        .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                        .foregroundStyle(Theme.fontQuiet)
                        .padding(.horizontal, MusicMacAlbumMetric.rowInset)
                        .padding(.top, 20)   // token-lint: allow list to footnote
                }
                .frame(maxWidth: 720, alignment: .leading)   // token-lint: allow reading width
                .padding(.horizontal, MusicMacMetric.margin - MusicMacAlbumMetric.rowInset)
                .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.2), value: part.downloads.map(\.key))   // token-lint: allow rows come and go
            }
        }
    }

    private func open(_ row: DnDownloadRow) {
        guard row.kind != .song else { return }
        MusicMacHolenOpen.key(row.key)
    }
}

// MARK: - Arrival banner

/// **The short "ist da" hint:** a wish arrived in the library. It floats at the top of the window for 4 s with "Abspielen".
struct MusicMacArrivalBanner: View {
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let arrival = dropped.connected ? dropped.part.arrivals.first : nil
        Group {
            if let arrival {
                HStack(spacing: 12) {   // token-lint: allow cover to text
                    DnCover(url: dropped.part.downloads.first { $0.key == arrival.key }?.imageUrl, side: 40)   // token-lint: allow banner cover
                    VStack(alignment: .leading, spacing: 1) {   // token-lint: allow banner lines
                        Text(verbatim: String(localized: "„\(arrival.title)“ ist da"))
                            .font(.swiftly(SwiftlyTokens.TypeScale.labelRow)).foregroundStyle(Theme.font).lineLimit(1)
                        Text("Jetzt in deiner Bibliothek")
                            .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Button { play(arrival) } label: {
                        HStack(spacing: 5) {   // token-lint: allow glyph gap
                            Image(icon: "play.fill", size: 11)
                            Text("Abspielen").font(.swiftly(SwiftlyTokens.TypeScale.labelRow))
                        }
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 12)   // token-lint: allow pill inset
                        .frame(height: 30)          // token-lint: allow pill height
                        .background(Color.white.opacity(0.12), in: Capsule())   // token-lint: allow onTint/fill
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    Button { dropped.dismissArrival(arrival.key) } label: {
                        Image(icon: "xmark", size: 13).foregroundStyle(Theme.fontQuiet)
                            .frame(width: 28, height: 30)   // token-lint: allow hit target
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    .accessibilityLabel(Text("Abbrechen"))
                }
                .padding(.leading, 10)    // token-lint: allow banner inset
                .padding(.trailing, 8)    // token-lint: allow banner inset
                .padding(.vertical, 8)    // token-lint: allow banner inset
                .frame(maxWidth: 440)     // token-lint: allow banner width
                .background(Theme.raised, in: RoundedRectangle(cornerRadius: 22, style: .continuous))   // token-lint: allow banner corner
                .overlay { RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(Theme.margin, lineWidth: 1) }   // token-lint: allow banner corner
                .transition(Motion.notice)
                .task(id: arrival.key) {
                    try? await Task.sleep(for: .seconds(4))
                    if !Task.isCancelled { dropped.dismissArrival(arrival.key) }
                }
                .accessibilityIdentifier("music-arrival")
            }
        }
        .animation(Motion.noticeEase, value: arrival?.key)
    }

    /// Plays what arrived: a song straight away, an album once its tracks are loaded.
    private func play(_ arrival: DnArrival) {
        dropped.dismissArrival(arrival.key)
        let session = AppCore.shared.session
        if arrival.key.hasPrefix("track:") {
            session.searchModel().playSong(id: arrival.itemId)
            session.recentChanged()
            return
        }
        Task { @MainActor in
            let album = session.albumModel(albumId: arrival.itemId)
            let watching = Task { await album.observe() }
            album.load()
            for _ in 0 ..< 60 {
                if case .loaded = album.view.screen { album.playAll(); session.recentChanged(); break }
                try? await Task.sleep(for: .milliseconds(100))
            }
            watching.cancel()
        }
    }
}

// MARK: - Library row

/// The pinned row of Bibliothek while something is being fetched ("4 Titel · 1 wartet auf Freigabe").
@MainActor
enum MusicMacFetchingLine {
    static func text(_ part: DnPart) -> String {
        let total = Int(part.running + part.waiting + part.failed)
        var parts = [String(localized: "\(total) Titel")]
        if part.waiting > 0 { parts.append(String(localized: "\(Int(part.waiting)) wartet auf Freigabe")) }
        if part.failed > 0 { parts.append(String(localized: "\(Int(part.failed)) fehlgeschlagen")) }
        return parts.joined(separator: " · ")
    }

    static var active: Bool {
        let dropped = AppCore.shared.session.dropped
        return dropped.connected && dropped.part.running + dropped.part.waiting + dropped.part.failed > 0
    }
}
