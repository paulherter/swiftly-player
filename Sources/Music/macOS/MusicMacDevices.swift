import AVKit
import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **"Abspielen auf" on the Mac:** a devices button (bar and full player) opens a popover with the same devices as the phone's
/// sheet: this Mac, the Swiftly clients of the account (the core's Connect), the Sonos groups (Bonjour, `SonosDiscovery`) and
/// the system's AirPlay route picker. Choosing a row plays there through the same core calls (`playOn`, `playHere`).
/// The list is one enum (`Phase`), derived in one place, like the sheet's.
struct MusicMacDevicesButton: View {
    let connect: ConnectModel
    let session: MusicSession
    @State private var open = false

    var body: some View {
        let remote = connect.remote?.song != nil || connect.sonosName != nil
        Button { open.toggle() } label: {
            Image(icon: remote ? "airplayvideo" : "laptopcomputer", size: 16)
                .foregroundStyle(remote ? Theme.accent : Theme.fontQuiet)
                .frame(width: 28, height: 28)   // token-lint: allow bar button hit area
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Abspielen auf"))
        .accessibilityIdentifier("music-devices")
        .popover(isPresented: $open, arrowEdge: .top) {
            MusicMacDevicesList(connect: connect, session: session, close: { open = false })
        }
        .onChange(of: open) { _, now in connect.setSheetOpen(now) }
    }
}

/// The popover's chrome; which devices, their order, labels, state and taps come from the shared `DeviceListModel`.
private struct MusicMacDevicesList: View {
    let session: MusicSession
    @State private var model: DeviceListModel

    init(connect: ConnectModel, session: MusicSession, close: @escaping () -> Void) {
        self.session = session
        _model = State(initialValue: DeviceListModel(
            connect: connect, session: session, thisGlyph: "laptopcomputer", thisTitle: String(localized: "Dieser Mac"), close: close))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {   // token-lint: allow popover row gap
            Text("Abspielen auf")
                .font(.swiftly(SwiftlyTokens.TypeScale.labelPrimary))
                .foregroundStyle(Theme.font)
                .padding(.horizontal, 8)   // token-lint: allow popover heading inset
                .padding(.bottom, 2)       // token-lint: allow popover heading air
            row(model.thisEntry)
            switch model.phase {
            case .ready:
                if !model.swiftlyEntries.isEmpty {
                    heading("Swiftly-Geräte")
                    ForEach(model.swiftlyEntries) { row($0) }
                }
                sonosSection
            case .searching(let spinner):
                if spinner { searching }
            case .onlyThisDevice:
                sonosSection
            case .offline, .unreachable:
                EmptyView()
            case .sharedQueue(let offer):
                ForEach(model.elsewhereEntries) { row($0) }
                if let offer { row(model.savedQueueEntry(offer)) }
                sonosSection
            }
            if let text = model.note { note(text) }
                        Divider().padding(.vertical, 2)   // token-lint: allow popover divider air
            airPlay
        }
        .padding(10)   // token-lint: allow popover inset
        .frame(width: 300)   // token-lint: allow popover width
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: model.phase)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: model.rows)
        .task(id: session.online) { await model.waitForAnswer() }
        .onChange(of: model.connect.output.state) { old, new in model.follow(from: old, to: new) }
    }

    // MARK: Rows

    @ViewBuilder private var sonosSection: some View {
        if !model.sonosEntries.isEmpty {
            heading("Sonos")
            ForEach(model.sonosEntries) { row($0) }
        }
    }

    private func heading(_ text: String) -> some View {
        Text(verbatim: text)
            .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
            .foregroundStyle(Theme.fontQuiet)
            .padding(.horizontal, 8)   // token-lint: allow popover heading inset
            .padding(.top, 6)          // token-lint: allow popover heading air
            .accessibilityAddTraits(.isHeader)
    }

    private func row(_ entry: DeviceEntry) -> some View {
        VStack(spacing: 0) {
            DeviceRowButton(icon: entry.icon, title: entry.title, sub: entry.sub, subAccent: entry.subAccent,
                            active: entry.active, busy: entry.busy, tappable: entry.tappable, action: entry.perform)
            if entry.showsVolume {
                HStack(spacing: 6) {   // token-lint: allow glyph to slider
                    Image(icon: "speaker.fill", size: 10).foregroundStyle(Theme.fontQuiet)
                    Slider(value: Binding(get: { model.volume }, set: { model.setVolume($0) }), in: 0...100)
                        .controlSize(.mini)
                        .disabled(!model.volumeKnown)
                        .accessibilityLabel(Text("Lautstärke"))
                }
                .padding(.horizontal, 36)   // token-lint: allow slider under the name
                .padding(.bottom, 6)        // token-lint: allow slider air
            }
        }
    }

    private var searching: some View {
        HStack(spacing: 10) {   // token-lint: allow device row gap
            ProgressView().controlSize(.small).frame(width: 20, height: 20)   // token-lint: allow spinner box
            Text("Sucht weitere Geräte …").font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.fontQuiet)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 8)   // token-lint: allow popover row inset
        .frame(height: 36)         // token-lint: allow device row height
        .transition(.opacity)
    }

    private func note(_ text: LocalizedStringKey) -> some View {
        VStack(alignment: .leading, spacing: 6) {   // token-lint: allow note gap
            Text(text).font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
            if model.canRetry {
                Button("Nochmal versuchen") { model.retry() }
                .buttonStyle(.plain)
                .foregroundStyle(Theme.accent)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 8)   // token-lint: allow popover row inset
        .padding(.vertical, 4)     // token-lint: allow note air
        .transition(.opacity)
    }

    /// "AirPlay und Bluetooth": the system's route picker sits on the right of its row and lists speakers and Apple TVs.
    private var airPlay: some View {
        HStack(spacing: 10) {   // token-lint: allow device row gap
            Image(icon: "airplayvideo", size: 18).foregroundStyle(Theme.font).frame(width: 22, height: 22)   // token-lint: allow device glyph box
            Text("AirPlay und Bluetooth").font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.font)
            Spacer(minLength: 0)
            MacAirPlayPicker().frame(width: 28, height: 28)   // token-lint: allow picker hit area
        }
        .padding(.horizontal, 8)   // token-lint: allow popover row inset
        .frame(height: 36)         // token-lint: allow device row height
    }

}

/// One device row: glyph, name, a second line only while something plays there; the active one in accent with the waveform,
/// a spinner while the queue is on its way.
private struct DeviceRowButton: View {
    let icon: String
    let title: String
    let sub: String?
    let subAccent: Bool
    let active: Bool
    let busy: Bool
    var tappable = true
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {   // token-lint: allow device row gap
                Image(icon: icon, size: 18)
                    .foregroundStyle(active ? Theme.accent : Theme.font)
                    .frame(width: 22, height: 22)   // token-lint: allow device glyph box
                VStack(alignment: .leading, spacing: 1) {   // token-lint: allow device row text gap
                    Text(verbatim: title).font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                        .foregroundStyle(active ? Theme.accent : Theme.font).lineLimit(1)
                    if let sub {
                        Text(verbatim: sub).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
                            .foregroundStyle(subAccent ? Theme.accent : Theme.fontQuiet).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                if busy { ProgressView().controlSize(.small).frame(width: 16, height: 16) }   // token-lint: allow spinner box
                else if active { Image(icon: "waveform", size: 16).foregroundStyle(Theme.accent) }
            }
            .padding(.horizontal, 8)   // token-lint: allow popover row inset
            .frame(height: sub == nil ? 36 : 44)   // token-lint: allow device row heights
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
        .disabled(!tappable)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

/// The system's AirPlay route picker (`AVRoutePickerView`) as a plain button.
private struct MacAirPlayPicker: NSViewRepresentable {
    func makeNSView(context: Context) -> AVRoutePickerView {
        let picker = AVRoutePickerView()
        picker.isRoutePickerButtonBordered = false
        picker.setRoutePickerButtonColor(.secondaryLabelColor, for: .normal)
        picker.setRoutePickerButtonColor(.controlAccentColor, for: .active)
        picker.setAccessibilityLabel(String(localized: "AirPlay"))
        return picker
    }

    func updateNSView(_ picker: AVRoutePickerView, context: Context) {}
}

/// **Always attached to the window:** starts the Sonos search, tells the core when the app is in front, and shows the line
/// above the bar: "Spielt auf „Name“" while another device or a Sonos group plays, or a notice (a device did not react,
/// gone, ...) that goes by itself after 5 s or on a tap.
struct MusicMacConnectHost: View {
    let connect: ConnectModel
    @State private var discovery = SonosDiscoveryBox()

    var body: some View {
        VStack(spacing: 6) {   // token-lint: allow notice gap
            if let notice = connect.notice {
                line(Self.words(notice)) { connect.dismissNotice() }
                    .task(id: notice) {
                        try? await Task.sleep(for: .seconds(5))
                        if !Task.isCancelled { connect.dismissNotice() }
                    }
                    .transition(.opacity)
            } else if let name = playingOn {
                line(String(localized: "Spielt auf „\(name)“")) { connect.playHere() }
                    .transition(.opacity)
            }
        }
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: connect.notice)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: playingOn)
        .task(id: ObjectIdentifier(connect)) { discovery.value.start(connect) }
    }

    private var playingOn: String? {
        if let song = connect.remote?.song, !song.title.isEmpty, case .remote(_, let name, _) = connect.output.state { return name }
        return connect.sonosName
    }

    private func line(_ text: String, tap: @escaping () -> Void) -> some View {
        Button(action: tap) {
            Text(verbatim: text)
                .font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault))
                .foregroundStyle(Theme.font)
                .padding(.horizontal, 14)   // token-lint: allow notice capsule inset
                .padding(.vertical, 6)      // token-lint: allow notice capsule inset
                .background(Theme.raised, in: Capsule())
                .overlay { Capsule().strokeBorder(Theme.line, lineWidth: 1) }
        }
        .buttonStyle(.plain)
    }

    private static func words(_ notice: ConnectNotice) -> String {
        switch notice {
        case .notResponding(let device): String(localized: "\(device) antwortet nicht.")
        case .goneQueueReady(let device): String(localized: "\(device) ist weg. Die Musik wartet hier.")
        case .queueNotLoaded(let device): String(localized: "Die Warteschlange von \(device) ging nicht auf.")
        case .takenOver(let device): String(localized: "Auf \(device) läuft jetzt etwas anderes. Deine Musik wartet hier.")
        case .serverNotReachable(let device): String(localized: "\(device) kommt nicht an deinen Server.")
        case .nothingToPlay(let device): String(localized: "Spiel zuerst etwas, dann geht es auf \(device) weiter.")
        case .sonosNotPossible(let device): String(localized: "Mit dieser Anmeldung geht \(device) nicht.")
        }
    }
}

@MainActor
private final class SonosDiscoveryBox {
    let value = SonosDiscovery()
}
