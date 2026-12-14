import SwiftUI
import SwiftlyMusicCore

/// **The page of an album or single that is not in the library** (draft 9 `album-holen`, `single-wird-geholt`).
///
/// The same head as every album page (`PageHead`); "Album holen" stands where Abspielen does, a line says where it
/// goes, and every song has its own ring. There is no heart: the album is not in the library. Once it is there
/// the button becomes Abspielen and opens the library's own page. One `Phase` enum: loading, page, not found.
struct OutsideAlbumScreen: View {
    let key: String
    let bottomClearance: CGFloat
    let back: () -> Void

    private enum Phase { case loading, page(OutsideAlbum), missing }

    @Environment(\.musicPush) private var push
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var phase: Phase = .loading
    @State private var tint: CoverTint?
    @State private var scroll = DeepScroll()
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            ScrollView {
                content.musicReadColumn(wide: Theme.isWide(sizeClass)).padding(.bottom, bottomClearance)
                    .deepWash(scroll, fill: tint.map { Color(rgb: $0.headerTop) } ?? .clear) { AlbumWash(tint: tint) }
            }
            .pageBounce()
            .trackDeepScroll(scroll)
            .deepPageHeader(title: { if case .page(let album) = phase { album.title } else { nil } }(), scroll: scroll, back: back) {}
        }
        .toolbar(.hidden, for: .navigationBar)
        .background(MusicSwipeBack())
        .task(id: key) { await load() }
    }

    @ViewBuilder
    private var content: some View {
        switch phase {
        case .loading:
            AlbumPlaceholder()
        case .missing:
            PageMessage(title: String(localized: "Nichts Passendes gefunden"), button: String(localized: "Nochmal versuchen")) {
                Task { await load() }
            }
        case .page(let album):
            let kind: OutsideKind = album.kindLabel == nil || album.kindLabel == String(localized: "Album") ? .album : .single
            PageHead(title: album.title, subtitle: album.artist, facts: Self.facts(album), playLabel: nil, shuffleLabel: "",
                     dismissNotice: {}, play: {}, shuffle: {}) {
                DnCover(url: album.imageUrl, side: AlbumMetric.cover, corner: AlbumMetric.coverCorner, seen: { takeTint(from: $0, key: album.key) })
                    .pageCoverFinish()
            }
            HolenButton(key: album.key, kind: kind) { id in push(.album(id: id)) }
                .padding(.top, AlbumMetric.headGap)
            LazyVStack(spacing: 0) {
                ForEach(album.tracks, id: \.key) { track in
                    AlbumTrackLine(number: Int(track.index), title: track.title, duration: track.duration, trailingInset: 8) {   // token-lint: allow draft 9 ring box, right padding 8
                        HolenRing(key: track.key)
                    }
                    Rectangle()
                        .fill(Theme.line)
                        .frame(height: 1)   // token-lint: allow hairline of the row
                        .padding(.leading, Theme.edgeSpacing + AlbumMetric.numberWidth + AlbumMetric.rowGap)
                }
            }
            .padding(.top, 20)   // token-lint: allow draft 7 head to list
        }
    }

    /// The wash of the page: the cover's tint, computed once under the album's key like any other cover.
    private func takeTint(from picture: CGImage, key: String) {
        guard tint == nil, let thumbnail = CoverTintFeeder.thumbnail(of: picture) else { return }
        guard AppCore.shared.session.settings.part.coverTint else { return }
        tint = AppCore.shared.session.coverSeen(url: key, decoded: thumbnail)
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
