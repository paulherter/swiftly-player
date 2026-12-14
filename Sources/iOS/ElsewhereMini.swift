import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **Playing on another device: the mini player above the tab bar**, the same part as Swiftly Music's. It replaces the device badge in the header
/// on the phone: cover, title, the device it plays on, and play/pause for that device. A tap on the capsule opens the player
/// in the state "läuft auf …" (`RemotePlayerScreen`); continuing here is the second choice there.
struct ElsewhereMini: View {
    let session: RemoteSession
    let takeover: TakeoverModel
    /// A tap on the capsule: the host opens the remote player out of it (system zoom, like Swiftly Music's).
    var open: () -> Void = {}
    /// The state just asked for, until the next poll of the sessions says it (the command takes a moment to arrive).
    @State private var asked: Bool?

    private var paused: Bool { asked ?? (session.state?.halted ?? false) }

    var body: some View {
        SwiftlyMiniPlayer(
            app: .player, device: .phone, state: paused ? .paused : .playing,
            title: session.running.map { $0.seriesName?.isEmpty == false ? ($0.seriesName ?? $0.name) : $0.name } ?? session.titleLine,
            subtitle: session.deviceName ?? "",
            deviceGlyph: Image(icon: session.devicesCharacter, size: 13),
            // The player in the state "läuft auf …" (steer the other device), not playback here.
            open: open,
            toggle: toggle
        ) {
            NetworkImage(url: cover)
        }
        .environment(\.swiftlyTextScales, true)
        .environment(\.swiftlyMiniOpenIdentifier, "elsewhere-mini")
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .onChange(of: session.state?.halted) { _, _ in asked = nil }
    }

    private var cover: URL? {
        guard let item = session.running else { return nil }
        return takeover.owner?.imageURL(for: item, maxHeight: 120)
    }

    private func toggle() {
        let pause = !paused
        asked = pause
        let id = session.id
        Task {
            do { try await takeover.owner?.remoteServer?.foreignCommand(pause ? .halt : .proceed, an: id) }
            catch { asked = nil }
        }
    }
}

