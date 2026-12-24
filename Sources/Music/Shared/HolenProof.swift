#if DEBUG
import Foundation
import SwiftlyMusicCore

/// **SCRIPTED FAKE (DEBUG only).** `-MusicProofHolen <scene>` shows the Holen screens without a DroppedNeedle server
/// (the proof Mac cannot reach one, and the proof account is Navidrome, which the core never connects to DroppedNeedle).
/// It replaces the DroppedNeedle part with made-up items in every state and adds made-up outside hits, missing releases
/// and chart rows to the real pages. Nothing here exists in a Release build and no request is ever sent.
@MainActor
enum HolenProof {
    static var scene: String? { UserDefaults.standard.string(forKey: "MusicProofHolen") }

    private static func item(_ n: Int, _ title: String, _ artist: String, _ state: DnRequestState, _ kind: OutsideKind = .album) -> (OutsideItem, DnItemState) {
        let key = "album:proof-\(n)"
        return (OutsideItem(key: key, kind: kind, title: WorstCase.text(title, n), line: "\(kind == .album ? "Album" : "Single") · 2026", year: 2026, imageUrl: nil, inLibrary: false),
                DnItemState(key: key, state: state))
    }

    private static let items: [(OutsideItem, DnItemState)] = [
        item(1, "you seem pretty sad for a girl so in love", "Olivia Rodrigo", .notInLibrary),
        item(2, "take me home (4 christmas)", "Olivia Rodrigo", .downloading(percent: 62, etaSeconds: 120), .single),
        item(3, "expectations", "Olivia Rodrigo", .awaitingApproval, .single),
        item(4, "serena joy", "Olivia Rodrigo", .notInLibrary, .single),
        item(5, "the cure", "Olivia Rodrigo", .inLibrary(itemId: nil), .single),
        item(6, "drop dead", "Olivia Rodrigo", .failed(reason: .nothingFound), .single),
    ]

    static var outside: [OutsideItem] { Array(items.prefix(3).map(\.0)) }

    static var missing: [MissingRelease] {
        items.map { MissingRelease(key: $0.0.key, title: $0.0.title, year: 2026, kind: $0.0.kind == .album ? .album : .single, imageUrl: nil) }
    }

    static func install() {
        let dn = AppCore.shared.session.dropped
        let states = items.map(\.1).filter { $0.state != .notInLibrary }
        let rows = items.compactMap { pair -> DnDownloadRow? in
            let (it, st) = pair
            let line: String
            switch st.state {
            case .downloading(let p, _): line = "Wird geholt · \(p) %"
            case .awaitingApproval: line = "Wartet auf Freigabe"
            case .inLibrary: line = "In deiner Bibliothek"
            case .failed: line = "Nichts Passendes gefunden"
            default: return nil
            }
            return DnDownloadRow(key: it.key, kind: it.kind, title: it.title, artist: WorstCase.text("Olivia Rodrigo"), imageUrl: nil, state: st.state,
                                 line: line, etaLine: { if case .downloading = st.state { "Noch etwa 2 Min." } else { nil } }())
        }
        dn.debugAlbum = { key in
            OutsideAlbum(key: key, title: WorstCase.text("you seem pretty sad for a girl so in love"), artist: WorstCase.text("Olivia Rodrigo"), kindLabel: "Album", year: 2026, imageUrl: nil,
                         tracks: [("drop dead", "3:44"), ("stupid song", "3:29"), ("serena joy", "2:58"), ("the cure", "3:12")].enumerated().map {
                             OutsideTrack(key: "track:proof-\($0.offset)", index: UInt32($0.offset + 1), title: WorstCase.text($0.element.0, $0.offset), duration: $0.element.1)
                         }, inLibrary: false)
        }
        dn.debugScript(DnPart(
            connection: .connected, connected: true, server: "https://holen.invalid", imageAuth: nil,
            states: states + [DnItemState(key: "track:proof-2", state: .downloading(percent: 30, etaSeconds: 60))], downloads: rows,
            running: 1, waiting: 1, failed: 1, arrivals: [], notice: nil))
    }

    static func patched(_ hits: ResultsView) -> ResultsView {
        guard scene != nil else { return hits }
        var copy = hits
        copy.outside = outside
        copy.outsideTitle = "Nicht in deiner Bibliothek"
        return copy
    }

    static func patched(_ missing: [MissingRelease]) -> [MissingRelease] { scene != nil && missing.isEmpty ? Self.missing : missing }

    static func patched(_ rails: [Rail]) -> [Rail] {
        guard scene != nil, !rails.contains(where: { $0.kind == .charts }) else { return rails }
        let tiles = items.enumerated().map { i, pair in
            Tile(id: "outside:\(pair.0.key)", rowKey: "outside:\(pair.0.key)", target: .outside(key: pair.0.key), title: pair.0.title, line: "Olivia Rodrigo", images: nil, mosaic: [], badge: nil, tintKey: nil, trackCount: nil)
        } + [Tile(id: "outside:album:proof-7", rowKey: "outside:album:proof-7", target: .outside(key: "album:proof-7"), title: "APT.", line: "ROSÉ & Bruno Mars", images: nil, mosaic: [], badge: nil, tintKey: nil, trackCount: nil)]
        var copy = rails
        copy.insert(Rail(kind: .charts, title: "Charts", tiles: tiles), at: scene == "charts" ? 0 : min(2, copy.count))   // the real order is the core's (third); the proof puts it first so it is on screen
        return copy
    }
}
#endif
