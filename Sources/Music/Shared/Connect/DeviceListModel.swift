import SwiftUI
import SwiftlyMusicCore

/// One device on the "Abspielen auf" list, in the words both platforms show: glyph name, title, an optional second line
/// and the state flags. `perform` is what a tap does (the same core calls on every platform).
struct DeviceEntry: Identifiable {
    let id: String
    let icon: String
    let title: String
    let sub: String?
    let subAccent: Bool
    let active: Bool
    let busy: Bool
    var tappable = true
    /// A Sonos group that carries the sound shows its volume under the name.
    var showsVolume = false
    let perform: () -> Void
}

/// **The device list's logic, once for the iOS sheet and the Mac popover:** which devices, in which order, with which
/// labels and state, what a tap does, the volume of the active Sonos group. The platforms only draw it (sheet chrome vs.
/// popover chrome) and name "this device" (`thisGlyph`, `thisTitle`).
///
/// The list is one enum (`Phase`), derived in one place from the core's parts and the network path: searching (nothing
/// for 400 ms, then a spinner row), ready, only this device, offline, unreachable, Navidrome (the server passes only the
/// queue on: no other devices to play on, just "Hier weiterhören" when one saved a queue).
@MainActor
@Observable
final class DeviceListModel {
    enum Phase: Equatable {
        case searching(spinner: Bool)
        case ready
        case onlyThisDevice
        case offline
        /// The server does not answer: the list is not known, so never "no other devices".
        case unreachable
        case sharedQueue(SavedQueueOffer?)
    }

    let connect: ConnectModel
    let session: MusicSession
    let thisGlyph: String
    let thisTitle: String
    private let close: () -> Void

    /// Searching shows nothing for 400 ms (a quick answer must not flash a spinner), then the spinner row; after
    /// 2.5 s without an answer the list says "nothing found".
    private var spinnerShown = false
    private var gaveUp = false

    init(connect: ConnectModel, session: MusicSession, thisGlyph: String, thisTitle: String, close: @escaping () -> Void) {
        self.connect = connect
        self.session = session
        self.thisGlyph = thisGlyph
        self.thisTitle = thisTitle
        self.close = close
    }

    // MARK: What is shown

    var phase: Phase {
        if !session.online { return .offline }
        if connect.devices.unreachable { return .unreachable }
        switch connect.devices.control {
        case .sharedQueue: return .sharedQueue(connect.devices.savedQueue)
        case .none: return .onlyThisDevice
        case .full: break
        }
        if connect.devices.devices.contains(where: { $0.role != .thisDevice }) { return .ready }
        if connect.listAnswers == 0 && !gaveUp { return .searching(spinner: spinnerShown) }
        return .onlyThisDevice
    }

    var rows: [DeviceRow] { connect.devices.devices }
    private var others: [DeviceRow] { rows.filter { $0.role != .thisDevice } }
    var sonosEntries: [DeviceEntry] { rows.filter { $0.role == .sonos }.map(entry(for:)) }
    /// The other players of the account (Sonos groups come after them).
    var swiftlyEntries: [DeviceEntry] { others.filter { $0.role != .sonos }.map(entry(for:)) }
    var elsewhereEntries: [DeviceEntry] { connect.devices.playingElsewhere.map(entry(for:)) }

    /// The one note under the rows, when there is one. Offline and unreachable offer "Nochmal versuchen".
    var note: LocalizedStringKey? {
        switch phase {
        case .onlyThisDevice: rows.contains { $0.role == .sonos } ? nil : "Keine anderen Geräte gefunden."
        case .offline: "Du bist offline."
        case .unreachable: "Der Server antwortet nicht."
        case .sharedQueue: rows.contains { $0.role == .sonos } ? nil : "Navidrome gibt nur die Warteschlange weiter."
        case .searching, .ready: nil
        }
    }

    var canRetry: Bool { phase == .offline || phase == .unreachable }

    var thisEntry: DeviceEntry {
        let busy = isTakingBack
        let active = rows.first { $0.role == .thisDevice }?.active ?? (connect.output.state == .thisDevice)
        return DeviceEntry(id: "this", icon: thisGlyph, title: thisTitle, sub: nil, subAccent: false,
                           active: active && !busy, busy: busy) { [self] in
            // Nothing to take back while no other device is listed: the row only closes the list.
            if active || others.isEmpty { close() } else { connect.playHere() }
        }
    }

    func entry(for device: DeviceRow) -> DeviceEntry {
        let busy = isSwitching(to: device)
        let playing = device.playing
        // A second line only while something plays there; a spinner or the waveform say the rest.
        let sub: String? = busy || !playing || device.role == .sonos ? nil
            : (device.song.map { String(localized: "Spielt gerade · \($0)") } ?? String(localized: "Spielt gerade"))
        return DeviceEntry(id: device.session, icon: Self.icon(of: device), title: device.label, sub: sub,
                           subAccent: playing && !busy, active: device.active && !busy, busy: busy,
                           showsVolume: device.role == .sonos && device.active && !busy) { [self] in
            if device.active { close() } else { connect.playOn(session: device.session) }
        }
    }

    /// Navidrome: the offer to carry on with the queue another client saved.
    func savedQueueEntry(_ offer: SavedQueueOffer) -> DeviceEntry {
        DeviceEntry(id: "saved", icon: "music.note.list", title: String(localized: "Hier weiterhören"),
                    sub: "\(offer.song) · " + String(localized: "\(offer.count) Lieder"), subAccent: false, active: false, busy: false) { [self] in
            connect.takeOverSavedQueue()
            close()
        }
    }

    /// Navidrome: another client of the account plays a song now. Information only, nothing to tap.
    private func entry(for other: ElsewherePlaying) -> DeviceEntry {
        DeviceEntry(id: "elsewhere-\(other.client)-\(other.song)", icon: "display",
                    title: other.client.isEmpty ? String(localized: "Ein anderes Gerät") : other.client,
                    sub: String(localized: "Spielt gerade · \(other.song)"), subAccent: true, active: false, busy: false,
                    tappable: false) {}
    }

    // MARK: Actions

    func retry() {
        if phase == .unreachable {
            connect.retryDevices()
        } else {
            connect.setSheetOpen(false)
            connect.setSheetOpen(true)
        }
    }

    /// The Sonos volume, 0...100, for the group that carries the sound.
    var volume: Double { Double(connect.output.volume ?? 0) }
    var volumeKnown: Bool { connect.output.volume != nil }
    func setVolume(_ value: Double) { connect.sonosVolume(Int(value.rounded())) }

    // MARK: State

    private var isTakingBack: Bool {
        if case .takingBack = connect.output.state { return true }
        return false
    }

    private func isSwitching(to device: DeviceRow) -> Bool {
        if case .switching(let name) = connect.output.state { return name == device.label }
        return false
    }

    /// Closes the list once a switch has landed (a calm beat after the row shows the new active device).
    func follow(from old: OutputState, to new: OutputState) {
        func moving(_ state: OutputState) -> Bool {
            switch state {
            case .switching, .takingBack: true
            default: false
            }
        }
        guard moving(old), !moving(new) else { return }
        Task { [close] in
            try? await Task.sleep(for: .milliseconds(450))
            close()
        }
    }

    func waitForAnswer() async {
        spinnerShown = false
        gaveUp = false
        try? await Task.sleep(for: .milliseconds(400))
        spinnerShown = true
        try? await Task.sleep(for: .milliseconds(2100))
        gaveUp = true
    }

    private static func icon(of device: DeviceRow) -> String {
        if device.role == .sonos { return "speaker.wave.2" }
        return switch device.kind {
        case .phone: "iphone"
        case .tablet: "ipad"
        case .tv: "tv"
        case .computer, .unknown: device.role == .swiftlyMusic ? "laptopcomputer" : "display"
        }
    }
}
