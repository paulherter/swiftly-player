import SwiftUI
import SwiftlyMusicCore

/// **The short "ist da" hint** (draft 9 `holen-zustaende`, the player's ArrivalBanner): a wish arrived in the library.
/// It floats over the mini player for 4 s with "Abspielen"; a tap on the cross or the time running out closes it
/// (the core remembers it was seen). Nothing here without DroppedNeedle.
struct ArrivalBanner: View {
    private let dropped = AppCore.shared.session.dropped

    var body: some View {
        let arrival = dropped.connected ? dropped.part.arrivals.first : nil
        Group {
            if let arrival {
                HStack(spacing: 10) {   // token-lint: allow draft 9 banner gap
                    DnCover(url: dropped.part.downloads.first { $0.key == arrival.key }?.imageUrl, side: 36)   // token-lint: allow draft 9 banner cover
                    VStack(alignment: .leading, spacing: 1) {   // token-lint: allow draft 9 banner lines
                        Text(verbatim: String(localized: "„\(arrival.title)“ ist da"))
                            .font(Theme.listTitle)
                            .foregroundStyle(Theme.font)
                            .lineLimit(1)
                        Text("Jetzt in deiner Bibliothek")
                            .growing(Theme.captionDefaultStep)
                            .foregroundStyle(Theme.fontQuiet)
                            .lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Button { play(arrival) } label: {
                        HStack(spacing: 5) {   // token-lint: allow draft 9 pill glyph gap
                            Image(icon: "play.fill", size: 11).font(Theme.glyphBadge)
                            Text("Abspielen").font(Theme.labelPill)
                        }
                        .foregroundStyle(Theme.font)
                        .padding(.horizontal, 12)   // token-lint: allow draft 9 pill inset
                        .frame(height: 32)          // token-lint: allow draft 9 pill height
                        .background(Color.white.opacity(0.12), in: Capsule())   // token-lint: allow onTint/fill
                        .padding(.vertical, 6)      // token-lint: allow hit target grows 32 to 44
                        .contentShape(Rectangle())
                        .padding(.vertical, -6)     // token-lint: allow layout stays at 32
                    }
                    .buttonStyle(Theme.PressButton())
                    Button { dropped.dismissArrival(arrival.key) } label: {
                        Image(icon: "xmark", size: 13)
                            .font(Theme.glyphInline)
                            .foregroundStyle(Theme.fontQuiet)
                            .frame(width: 44, height: 44)   // token-lint: allow hit target
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(Theme.PressButton())
                    .accessibilityLabel(Text("Schließen"))
                }
                .padding(.leading, 10)    // token-lint: allow draft 9 banner inset
                .padding(.trailing, 4)    // token-lint: allow draft 9 banner inset
                .padding(.vertical, 6)    // token-lint: allow draft 9 banner inset
                .background(Theme.raised, in: RoundedRectangle(cornerRadius: 22, style: .continuous))   // token-lint: allow draft 9 banner corner
                .overlay { RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(Theme.margin, lineWidth: 1) }   // token-lint: allow draft 9 banner corner
                .padding(.horizontal, Theme.edgeSpacing)
                .transition(Motion.notice)
                .task(id: arrival.key) {
                    try? await Task.sleep(for: .seconds(4))
                    if !Task.isCancelled { dropped.dismissArrival(arrival.key) }
                }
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
