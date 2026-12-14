#if DEBUG
import Foundation
import SwiftlyMusicCore

/// DEBUG only: scripted simulator runs for the proof of the Start and album screens (a headless run has no
/// touch input). Launch arguments: `-MusicProofSignIn "<url>|<name>|<password>"` signs in,
/// `-MusicProofTab library|search` shows a place, `-MusicProofSearch <term>` types into Suche, `-MusicProofCapsule albums|artists|songs|playlists` picks a capsule, `-MusicProofSettings 1` opens Einstellungen, `-MusicProofAlbum 1` opens the first album tile of Start, `-MusicProofPlay all|shuffle` then plays it, `-MusicProofRoute artist|playlist|favourites|genre|mix|rail` opens that page.
@MainActor
enum MusicProof {
    static var play: String? { UserDefaults.standard.string(forKey: "MusicProofPlay") }

    static func run(select: @escaping (Region) -> Void, push: @escaping @MainActor (MusicRoute) -> Void) async {
        let defaults = UserDefaults.standard
        let session = AppCore.shared.session
        // `-MusicProofHolen search|artist|album|fetching|library|charts`: SCRIPTED FAKE DroppedNeedle (see `HolenProof`).
        if let scene = HolenProof.scene {
            HolenProof.install()
            if scene == "album" || scene == "fetching" {
                for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
                try? await Task.sleep(for: .seconds(3))
                push(scene == "album" ? .outsideAlbum(key: "album:proof-1") : .fetching)
                return
            }
        }
        // `-MusicProofAddress <url>`: only the first sign-in step (the credentials page with "Wer hört?" stays on screen).
        if !session.isSignedIn, let address = defaults.string(forKey: "MusicProofAddress") {
            session.signIn.submitAddress(address)
            return
        }
        if !session.isSignedIn, let login = defaults.string(forKey: "MusicProofSignIn") ?? ProcessInfo.processInfo.environment["MUSIC_PROOF_SIGNIN"].flatMap({ $0.isEmpty ? nil : $0 }) {
            let parts = login.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
            guard parts.count == 3 else { return }
            session.signIn.submitAddress(parts[0])
            for _ in 0 ..< 100 where session.signIn.view.step != .credentials {
                try? await Task.sleep(for: .milliseconds(200))
            }
            session.signIn.submitCredentials(name: parts[1], password: parts[2])
        }
        // `-MusicProofPlaylistUI 1`: the playlist editing proof (REAL calls on the signed-in account; make a test playlist,
        // add, rename, remove, delete; "[music-ui] proof SHOT <name>" lines tell the outside script when to take a picture).
        if defaults.string(forKey: "MusicProofPlaylistUI") != nil {
            await PlaylistUIProof.run(push: push)
            return
        }
        // `-MusicProofSwipeList 1`: a test playlist (4 songs) as a page; with `-MusicFake500 1` it shows 500 rows. The UI test
        // drives the swipes. The playlist is deleted after the hold time.
        if defaults.string(forKey: "MusicProofSwipeList") != nil {
            await SwipeListProof.run(push: push)
            return
        }
        // `-MusicProofSongsUI 1`: per-song queue and mix intents and the sleep timer on the real demo account (log lines only).
        if defaults.string(forKey: "MusicProofSongsUI") != nil {
            await SongsUIProof.run()
            return
        }
        // `-MusicProofConnect mirror|sheet|mirror-sheet`: a SCRIPTED FAKE second device (no real session exists in the
        // simulator): `mirror` shows a made-up "Jellyfin Web · PC" playing "Espresso" in the mini player and the
        // Wiedergabe; `sheet` opens "Abspielen auf" over the real state; `mirror-sheet` opens it over the fake one.
        if let mode = defaults.string(forKey: "MusicProofConnect"), let connect = session.connect {
            for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
            try? await Task.sleep(for: .seconds(3))
            // `sonos`, `sonos-sheet`, `sonos-idle-sheet`: two made-up Sonos groups ("Kitchen + 1" playing, "Living room");
            // `-idle-` leaves this iPhone as the output. The scripted state is frozen against the core's own answers.
            if mode.hasPrefix("sonos") {
                // With `-MusicProofPlay all` the first album of Start plays first, so the mini player has a song.
                if defaults.string(forKey: "MusicProofPlay") != nil {
                    for _ in 0 ..< 150 {
                        if let route = session.start.rails.rails.flatMap(\.tiles).compactMap(\.route).first {
                            push(route)
                            break
                        }
                        try? await Task.sleep(for: .milliseconds(200))
                    }
                    try? await Task.sleep(for: .seconds(8))
                }
                for _ in 0 ..< 150 where session.connect?.devices.devices.isEmpty ?? true { try? await Task.sleep(for: .milliseconds(200)) }
                connect.debugSonos(active: !mode.contains("idle"))
            }
            if mode.hasPrefix("mirror") {
                connect.debugMirror(
                    device: WorstCase.text("Jellyfin Web · PC"), kind: .computer,
                    song: RemoteSong(trackId: "debug-espresso", title: WorstCase.text("Espresso"), artist: WorstCase.text("Sabrina Carpenter"), album: "Short n' Sweet",
                                     duration: 175, cover: nil, favourite: false),
                    playing: true, position: 60)
            }
            if mode.hasSuffix("sheet") {
                try? await Task.sleep(for: .seconds(1))
                AppCore.shared.deviceSheet.open()
            }
            // The real list answers when the sheet opens; the scripted unreachable state comes after that answer.
            if mode.hasPrefix("unreachable") {
                try? await Task.sleep(for: .seconds(4))
                connect.debugUnreachable()
            }
            return
        }
        // `-MusicProofTab library|search` shows that place once an account is signed in.
        if let tab = defaults.string(forKey: "MusicProofTab") {
            for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
            try? await Task.sleep(for: .seconds(2))
            select(tab == "search" ? .search : .library)
            return
        }
        // `-MusicProofSettings 1` opens Einstellungen once an account is signed in.
        if defaults.string(forKey: "MusicProofSettings") != nil {
            for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
            // `-MusicProofSmart 5`: the Smart Downloads budget in GB (the real core plans and the real host loads).
            if let gb = defaults.string(forKey: "MusicProofSmart") {
                session.settings.setSmartBudget(gb == "5" ? .gb5 : gb == "10" ? .gb10 : gb == "25" ? .gb25 : gb == "50" ? .gb50 : gb == "100" ? .gb100 : .off)
                session.smartDownloads.refresh()
            }
            // `-MusicProofEq bass|custom` and `-MusicProofCrossfade 5`: set the klang rows before the page opens (the real core keeps them).
            if let eq = defaults.string(forKey: "MusicProofEq") {
                if eq == "custom" {
                    for (band, db) in [3, 2, 0, -2, -4, -3, 0, 3, 6, 8].enumerated() { session.settings.setEqBand(band, db: db) }
                } else {
                    session.settings.setEqPreset(eq == "bass" ? .bass : eq == "treble" ? .treble : eq == "vocal" ? .vocal : .off)
                }
            }
            if let secs = defaults.string(forKey: "MusicProofCrossfade").flatMap(UInt32.init) { session.settings.setCrossfade(secs) }
            try? await Task.sleep(for: .seconds(3))
            push(.settings)
            return
        }
        // `-MusicProofRoute artist|playlist|favourites|genre|mix|rail` opens that page (the first of its kind found).
        // `-MusicProofPick <n>`: the album tile or the artist after the first n (a colourful cover for the colour proofs).
        let pick = max(defaults.integer(forKey: "MusicProofPick"), 0)
        if let which = defaults.string(forKey: "MusicProofRoute") {
            for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
            if which == "artist" { session.libraryModel().toggle(.artists) }
            for _ in 0 ..< 150 {
                let tiles = session.start.rails.rails.flatMap(\.tiles)
                let route: MusicRoute? = switch which {
                case "favourites": .favourites
                case "downloaded": .downloaded
                case "rail": .rail(.added)
                case "audiobooks": .audiobooks
                case "playlist": tiles.compactMap(\.route).first { if case .playlist = $0 { true } else { false } }
                case "genre": tiles.compactMap(\.route).first { if case .genre = $0 { true } else { false } }
                case "mix": tiles.compactMap(\.route).first { if case .mix = $0 { true } else { false } }
                case "artist":
                    if case .loaded(let rows, _, _) = session.libraryModel().view.screen {
                        rows.filter { $0.kind == .artist }.dropFirst(pick).first?.route
                    } else { nil }
                default: nil
                }
                if let route {
                    try? await Task.sleep(for: .seconds(2))
                    push(route)
                    return
                }
                try? await Task.sleep(for: .milliseconds(200))
            }
            return
        }
        // `-MusicProofStart play2|single`: after sign-in, `play2` plays the first two albums of the rails (so the grid has
        // something to show), `single` taps the first single found in the grid or the rails (a tap that must not push a page).
        if let what = defaults.string(forKey: "MusicProofStart") {
            for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
            for _ in 0 ..< 150 where session.start.rails.rails.isEmpty { try? await Task.sleep(for: .milliseconds(200)) }
            try? await Task.sleep(for: .seconds(2))
            let tiles = session.start.rails.rails.flatMap(\.tiles)
            if what == "play2" {
                let ids = tiles.compactMap { $0.target.albumId }.reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }
                for id in ids.prefix(2) {
                    print("[music-ui] proof plays \(id)")
                    AlbumOpen.playNow(id: id, push: push)
                    try? await Task.sleep(for: .seconds(4))
                }
            } else {
                let counts = tiles.map(\.trackCount) + session.start.rails.grid.map(\.trackCount)
                print("[music-ui] proof track counts: \(counts.map { $0.map(String.init) ?? "nil" })")
                if let tile = tiles.first(where: { $0.trackCount == 1 && $0.target.albumId != nil }) {
                    tile.open(push: push)
                } else {
                    print("[music-ui] proof: no single in the rails")
                }
            }
            return
        }
        guard defaults.string(forKey: "MusicProofAlbum") != nil else { return }
        for _ in 0 ..< 150 {
            let route = session.start.rails.rails.flatMap(\.tiles).compactMap(\.route).dropFirst(pick).first
            if let route {
                try? await Task.sleep(for: .seconds(2))
                push(route)
                return
            }
            try? await Task.sleep(for: .milliseconds(200))
        }
    }
}

/// What the playlist proof asks the page that is open to show (read by `TrackListScreen`).
@MainActor
@Observable
final class ProofSteps {
    static let shared = ProofSteps()
    /// "", "menu", "edit", "swipe-right", "swipe-left"
    var step = ""
}

@MainActor
enum SongsUIProof {
    private static func say(_ text: String) { print("[music-ui] songs \(text)"); fflush(stdout) }

    private static func waitFor(_ what: String, _ ok: () -> Bool) async -> Bool {
        for _ in 0 ..< 100 where !ok() { try? await Task.sleep(for: .milliseconds(200)) }
        if !ok() { say("TIMEOUT \(what)") }
        return ok()
    }

    static func run() async {
        let session = AppCore.shared.session
        for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
        guard await waitFor("rails", { !session.start.rails.rails.isEmpty }),
              let albumId = session.start.rails.rails.flatMap(\.tiles).compactMap({ $0.target.albumId }).first,
              let player = session.player else { return }
        let album = session.albumModel(albumId: albumId)
        album.load()
        Task { await album.observe() }
        guard await waitFor("album", { if case .loaded = album.view.screen { true } else { false } }),
              case .loaded(_, let rows) = album.view.screen, rows.count >= 4 else { return }
        Task { await player.observe() }
        album.playAll()
        _ = await waitFor("playing", { player.now.trackId != nil && player.queue.rows.count >= 3 })
        func queue() -> String { player.queue.rows.map(\.title).joined(separator: " | ") }
        say("album rows: \(rows.map(\.title).joined(separator: " | "))")
        say("queue after play: \(queue()) current=\(player.queue.current.map(String.init) ?? "-")")
        let n = player.queue.rows.count
        album.songPlayNext(Int(rows[3].index))
        _ = await waitFor("next", { player.queue.rows.count == n + 1 })
        say("songPlayNext(\(rows[3].title)) -> queue \(n) -> \(player.queue.rows.count): \(queue())")
        album.songAddToQueue(Int(rows[2].index))
        _ = await waitFor("queue", { player.queue.rows.count == n + 2 })
        say("songAddToQueue(\(rows[2].title)) -> queue \(player.queue.rows.count), last=\(player.queue.rows.last?.title ?? "-")")
        album.songMix(Int(rows[1].index))
        _ = await waitFor("mix", { player.now.title == rows[1].title && player.queue.rows.count > n + 2 })
        try? await Task.sleep(for: .seconds(2))
        say("songMix(\(rows[1].title)) -> now=\(player.now.title) queue rows=\(player.queue.rows.count): \(queue())")
        player.setSleepTimer(.minutes(minutes: 15))
        _ = await waitFor("sleep", { player.sleep.choice != .off })
        let left = player.sleep.endsAt.map { $0 - player.monoNow() }
        say("sleep set -> choice=\(player.sleep.choice) secondsLeft=\(left.map { String(Int($0)) } ?? "nil") options=\(player.sleepMenu(locale: "de").options.map { ($0.selected ? "*" : "") + $0.label })")
        player.setSleepTimer(.off)
        _ = await waitFor("sleep off", { player.sleep.choice == .off })
        say("sleep off -> \(player.sleep.choice)")
        say("DONE")
    }
}

@MainActor
enum PlaylistUIProof {
    private static func say(_ text: String) { print("[music-ui] proof \(text)"); fflush(stdout) }

    private static func waitFor(_ what: String, _ ok: () -> Bool) async -> Bool {
        for _ in 0 ..< 100 where !ok() { try? await Task.sleep(for: .milliseconds(200)) }
        if !ok() { say("TIMEOUT \(what)") }
        return ok()
    }

    static func run(push: @escaping @MainActor (MusicRoute) -> Void) async {
        let session = AppCore.shared.session
        let edit = session.playlistEditModel()
        for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
        guard await waitFor("rails", { !session.start.rails.rails.isEmpty }) else { return }
        guard let albumId = session.start.rails.rails.flatMap(\.tiles).compactMap({ $0.target.albumId }).first else { say("no album"); return }
        let album = session.albumModel(albumId: albumId)
        album.load()
        Task { await album.observe() }
        guard await waitFor("album", { if case .loaded = album.view.screen { true } else { false } }), case .loaded(_, let rows) = album.view.screen, rows.count >= 2 else { return }
        say("songs \(rows[0].id) \(rows[1].id)")
        // 1. Zu Playlist hinzufügen on a whole album: the choice is open (picture), then closed.
        edit.openAdd(.album(id: albumId))
        _ = await waitFor("picker", { if case .picker = edit.view.screen { true } else { false } })
        try? await Task.sleep(for: .seconds(1.5))
        say("SHOT picker")
        try? await Task.sleep(for: .seconds(2))
        edit.close()
        try? await Task.sleep(for: .seconds(1))
        // 2. create (with one song), 3. add the second song
        let name = "Proof \(Int(Date().timeIntervalSince1970) % 100000)"
        edit.openAdd(.songs(ids: [rows[0].id]))
        _ = await waitFor("picker2", { if case .picker = edit.view.screen { true } else { false } })
        edit.create(name: name)
        // The host shows the core's words as a note and closes the sheet at once, so "done" is the note, not the screen.
        _ = await waitFor("create", { edit.toast != nil })
        say("create -> note=\(edit.toast?.message ?? "-")")
        edit.dismissToast()
        try? await Task.sleep(for: .seconds(1))
        edit.openAdd(.songs(ids: [rows[1].id]))
        _ = await waitFor("picker3", { if case .picker = edit.view.screen { true } else { false } })
        guard case .picker(_, _, let pickRows) = edit.view.screen, let mine = pickRows.first(where: { $0.name == name }) else { say("new playlist not in the picker"); return }
        edit.addTo(mine.id)
        _ = await waitFor("add", { edit.toast != nil })
        say("add -> note=\(edit.toast?.message ?? "-")")
        edit.dismissToast()
        // 4. the page: menu, edit mode, swipes
        push(.playlist(id: mine.id))
        let page = session.playlistModel(playlistId: mine.id)
        page.load()
        Task { await page.observe() }
        _ = await waitFor("page", { if case .loaded(_, let r) = page.view.screen { r.count >= 2 } else { false } })
        try? await Task.sleep(for: .seconds(2))
        say("SHOT page"); try? await Task.sleep(for: .seconds(6))
        ProofSteps.shared.step = "swipe-right"; try? await Task.sleep(for: .seconds(1.5)); say("SHOT swipe-right"); try? await Task.sleep(for: .seconds(6))
        ProofSteps.shared.step = "swipe-left"; try? await Task.sleep(for: .seconds(1.5)); say("SHOT swipe-left"); try? await Task.sleep(for: .seconds(6))
        ProofSteps.shared.step = "menu"; try? await Task.sleep(for: .seconds(1.5)); say("SHOT menu"); try? await Task.sleep(for: .seconds(6))
        ProofSteps.shared.step = "edit"; try? await Task.sleep(for: .seconds(1.5)); say("SHOT edit"); try? await Task.sleep(for: .seconds(6))
        ProofSteps.shared.step = ""
        // 5. rename, remove, delete through the same model the page uses
        page.renamePlaylist(name + " b")
        try? await Task.sleep(for: .seconds(4))
        _ = await waitFor("rename", { page.view.edit == .idle })
        say("rename -> edit=\(page.view.edit) notice=\(page.view.notice ?? "-")")
        page.removeSong(at: 0)
        try? await Task.sleep(for: .seconds(4))
        _ = await waitFor("remove", { page.view.edit == .idle })
        if case .loaded(_, let r) = page.view.screen { say("remove -> rows=\(r.count) edit=\(page.view.edit) notice=\(page.view.notice ?? "-")") }
        // The undo of the remove: the core puts the song back where it was (index 0), not at the end.
        func ids() -> String { if case .loaded(_, let r) = page.view.screen { r.map { $0.id == rows[0].id ? "A" : $0.id == rows[1].id ? "B" : "?" }.joined() } else { "-" } }
        say("before undo order=\(ids())")
        page.restoreSong(at: 0, trackId: rows[0].id)
        try? await Task.sleep(for: .seconds(2))
        _ = await waitFor("restore", { page.view.edit == .idle })
        say("undo -> order=\(ids()) edit=\(page.view.edit) notice=\(page.view.notice ?? "-")")
        page.deletePlaylist()
        try? await Task.sleep(for: .seconds(4))
        _ = await waitFor("delete", { page.view.edit == .deleted || page.view.edit == .failed })
        say("delete -> edit=\(page.view.edit) notice=\(page.view.notice ?? "-")")
        // The demo server is shared: take the test playlists of earlier proof runs away again, one by one.
        try? await Task.sleep(for: .seconds(2))
        for _ in 0 ..< 6 {
            edit.openAdd(.songs(ids: [rows[0].id]))
            _ = await waitFor("cleanup picker", { if case .picker = edit.view.screen { true } else { false } })
            guard case .picker(_, _, let all) = edit.view.screen, let stale = all.first(where: { $0.name.hasPrefix("Proof ") }) else { edit.close(); break }
            edit.close()
            try? await Task.sleep(for: .seconds(1))
            edit.askDelete(stale.id, name: stale.name)
            try? await Task.sleep(for: .seconds(1))
            edit.confirmDelete()
            try? await Task.sleep(for: .seconds(3))
            say("cleanup deleted \(stale.name) -> \(edit.toast?.message ?? "-")")
            edit.close()
        }
        say("DONE")
    }
}

/// DEBUG: a real playlist on the demo account as the page under test for the swipe row (UI test `SwipeListUITests`).
@MainActor
enum SwipeListProof {
    private static func say(_ text: String) { print("[music-ui] swipelist \(text)"); fflush(stdout) }

    static func run(push: @escaping @MainActor (MusicRoute) -> Void) async {
        let session = AppCore.shared.session
        let edit = session.playlistEditModel()
        for _ in 0 ..< 150 where !session.isSignedIn { try? await Task.sleep(for: .milliseconds(200)) }
        for _ in 0 ..< 100 where session.start.rails.rails.isEmpty { try? await Task.sleep(for: .milliseconds(200)) }
        guard let albumId = session.start.rails.rails.flatMap(\.tiles).compactMap({ $0.target.albumId }).first else { say("no album"); return }
        let album = session.albumModel(albumId: albumId)
        album.load()
        Task { await album.observe() }
        for _ in 0 ..< 100 { if case .loaded = album.view.screen { break }; try? await Task.sleep(for: .milliseconds(200)) }
        guard case .loaded(_, let rows) = album.view.screen, rows.count >= 2 else { say("no rows"); return }
        let name = "Proof \(Int(Date().timeIntervalSince1970) % 100000)"
        edit.openAdd(.songs(ids: rows.prefix(4).map(\.id)))
        for _ in 0 ..< 50 { if case .picker = edit.view.screen { break }; try? await Task.sleep(for: .milliseconds(200)) }
        edit.create(name: name)
        for _ in 0 ..< 50 where edit.toast == nil { try? await Task.sleep(for: .milliseconds(200)) }
        edit.dismissToast()
        try? await Task.sleep(for: .seconds(1))
        edit.openAdd(.songs(ids: [rows[0].id]))
        for _ in 0 ..< 50 { if case .picker = edit.view.screen { break }; try? await Task.sleep(for: .milliseconds(200)) }
        guard case .picker(_, _, let all) = edit.view.screen, let mine = all.first(where: { $0.name == name }) else { say("playlist missing"); edit.close(); return }
        edit.close()
        push(.playlist(id: mine.id))
        let page = session.playlistModel(playlistId: mine.id)
        page.load()
        Task { await page.observe() }
        say("READY \(name)")
        try? await Task.sleep(for: .seconds(600))
        page.deletePlaylist()
        try? await Task.sleep(for: .seconds(4))
        say("DONE")
    }
}
#endif
