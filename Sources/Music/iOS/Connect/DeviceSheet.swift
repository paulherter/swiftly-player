import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// Whether the "Abspielen auf" sheet stands. One flag the device buttons (mini player, Wiedergabe) set and the
/// root's sheet host reads; the host tells the core (`sheetOpen`), which polls the device list while it is open.
@MainActor
@Observable
final class DeviceSheetState {
    var isOpen = false
    func open() { isOpen = true }
}

/// **The "Abspielen auf" sheet, laid out as the old Music app did** (`Geraeteblatt.swift` there): the app's own bottom sheet
/// (`SheetModifier`), every device on a card of its own (52 pt row, 28 pt glyph, 16 pt name, 13 pt second line), the active
/// device in accent with the waveform, a quiet heading before the "Swiftly-Geräte" and the "Sonos" part (each only when there
/// is something in it), the active Sonos group carries its volume slider inside its card, and at the bottom a line and the
/// system route picker row ("AirPlay und Bluetooth").
///
/// What it shows is one enum (`Phase`), derived in one place from the core's parts and the network path:
/// searching (nothing for 400 ms, then a spinner row), ready, only this device, offline, Navidrome (the server
/// passes only the queue on: no other devices to play on, just "Hier weiterhören" when one saved a queue).
struct DeviceSheetHost: View {
    @Bindable var state: DeviceSheetState
    let connect: ConnectModel
    let session: MusicSession

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: $state.isOpen) {
                DeviceSheetContent(connect: connect, session: session, close: { state.isOpen = false })
            }
            .onChange(of: state.isOpen) { _, open in connect.setSheetOpen(open) }
    }
}

private struct DeviceSheetContent: View {
    let connect: ConnectModel
    let session: MusicSession
    let close: () -> Void
    /// The list's logic is shared with the Mac popover (`DeviceListModel`); this view only lays it out as the sheet.
    @State private var model: DeviceListModel

    private static let titleFont = Font.app(size: 17)                       // token-lint: allow draft 9 device row title
    private static let rowInset: CGFloat = 20                               // token-lint: allow draft 9 sheet row padding
    private static let cardInset: CGFloat = 12                              // token-lint: allow draft 9 card column inset

    init(connect: ConnectModel, session: MusicSession, close: @escaping () -> Void) {
        self.connect = connect
        self.session = session
        self.close = close
        let pad = UIDevice.current.userInterfaceIdiom == .pad
        _model = State(initialValue: DeviceListModel(
            connect: connect, session: session, thisGlyph: pad ? "ipad" : "iphone",
            thisTitle: pad ? String(localized: "Dieses iPad") : String(localized: "Dieses iPhone"), close: close))
    }

    var body: some View {
        VStack(spacing: 0) {
            SwiftlySheetTitle(text: Text("Abspielen auf"))
            ScrollView {
                VStack(spacing: 8) {   // token-lint: allow draft 9 card gap
                    deviceRow(model.thisEntry)
                    switch model.phase {
                    case .ready:
                        // Other players of the account first, the Sonos groups after them.
                        if !model.swiftlyEntries.isEmpty {
                            heading("Swiftly-Geräte")
                            ForEach(model.swiftlyEntries) { deviceRow($0) }
                        }
                        sonosSection
                    case .searching(let spinner):
                        if spinner { searchingRow }
                    case .onlyThisDevice:
                        sonosSection
                    case .offline, .unreachable:
                        EmptyView()
                    case .sharedQueue(let offer):
                        ForEach(model.elsewhereEntries) { deviceRow($0) }
                        if let offer { deviceRow(model.savedQueueEntry(offer)) }
                        // Sonos does not depend on the server's device list: its speakers show in every mode.
                        sonosSection
                    }
                    if let text = model.note { note(text) }
                }
                .padding(.horizontal, Self.cardInset)
                .padding(.bottom, Self.cardInset)
            }
            .frame(maxHeight: 480)   // token-lint: allow draft 9 list height, as the old sheet
            .fixedSize(horizontal: false, vertical: true)
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
            SwiftlySheetLine()
            airPlayRow
            SwiftlySheetLine()
            SwiftlySheetCancel(text: String(localized: "Schließen"), perform: close)
        }
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: model.phase)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: connect.output.state)
        .animation(Theme.motionReduced ? nil : .easeOut(duration: 0.22), value: model.rows)
        .task(id: session.online) { await model.waitForAnswer() }
        .onChange(of: connect.output.state) { old, new in model.follow(from: old, to: new) }
    }

    @ViewBuilder
    private var sonosSection: some View {
        if !model.sonosEntries.isEmpty {
            heading("Sonos")
            ForEach(model.sonosEntries) { deviceRow($0) }
        }
    }

    /// A quiet heading before a part, on the sheet's edge (the cards are inset by `cardInset`).
    private func heading(_ text: String) -> some View {
        Text(verbatim: text)
            .growing(Theme.bodyStep)
            .foregroundStyle(Theme.fontQuiet)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Self.rowInset - Self.cardInset)
            .padding(.top, 10)   // token-lint: allow draft 9 heading air
            .accessibilityAddTraits(.isHeader)
    }

    // MARK: Rows

    private func deviceRow(_ entry: DeviceEntry) -> some View {
        DeviceRowView(
            icon: entry.icon, title: entry.title, sub: entry.sub, subAccent: entry.subAccent,
            active: entry.active, busy: entry.busy, tappable: entry.tappable,
            volume: entry.showsVolume ? connect : nil, action: entry.perform)
    }

    private var searchingRow: some View {
        HStack(spacing: 14) {   // token-lint: allow draft 9 device row gap
            LoadingSpinner().frame(width: 28, height: 28)
            Text("Sucht weitere Geräte …")
                .font(Self.titleFont)
                .foregroundStyle(Theme.fontQuiet)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)   // token-lint: allow draft 9 card row padding
        .frame(height: 60)   // token-lint: allow draft 9 device row height
        .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
        .transition(.opacity)
    }

    private func note(_ text: LocalizedStringKey) -> some View {
        VStack(alignment: .leading, spacing: 10) {   // token-lint: allow draft 9 note spacing
            Text(text)
                .growing(Theme.bodyStep)
                .foregroundStyle(Theme.fontQuiet)
                .fixedSize(horizontal: false, vertical: true)
            if model.canRetry {
                Button("Nochmal versuchen") { model.retry() }
                .growing(Theme.bodyStep)
                .foregroundStyle(Theme.accent)
                .buttonStyle(Theme.PressButton())
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Self.rowInset - Self.cardInset)
        .padding(.vertical, 10)   // token-lint: allow draft 9 note spacing
        // The device rows around it keep a fixed size, so the note must not outgrow their titles.
        .dynamicTypeSize(...DynamicTypeSize.large)
        .transition(.opacity)
    }

    /// "AirPlay und Bluetooth": the system's own route picker lies invisibly over the row, so a tap opens the
    /// system list of speakers, headphones and Apple TVs (the sheet itself cannot list them).
    private var airPlayRow: some View {
        HStack(spacing: 14) {   // token-lint: allow draft 9 device row gap
            Image(icon: "airplayvideo", size: 22)
                .dynamicTypeSize(...DynamicTypeSize.large)
                .foregroundStyle(Theme.font)
                .frame(width: 28, height: 28)
            Text("AirPlay und Bluetooth")
                .font(Self.titleFont)
                .foregroundStyle(Theme.font)
            Spacer(minLength: 0)
            Image(icon: "chevron.right", size: 13)
                .foregroundStyle(Theme.fontVeryQuiet)
                .dynamicTypeSize(...DynamicTypeSize.large)
        }
        .padding(.horizontal, Self.rowInset)
        .frame(height: 56)   // token-lint: allow draft 9 system row height
        .overlay { AirPlayRoutePicker(tint: .clear, activeTint: .clear) }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }

}

/// One device on its own card, as the old sheet drew it: glyph, name, a second line only while something plays there, and on
/// the right the waveform of the active device or a spinner while the queue is on its way. The active one is in accent
/// (no change of weight: choosing must not move the list). A Sonos group that carries the sound shows its volume slider
/// under the name, inside the same card. Pressed rows dim (`PressRow`).
private struct DeviceRowView: View {
    let icon: String
    let title: String
    let sub: String?
    let subAccent: Bool
    let active: Bool
    let busy: Bool
    var tappable = true
    /// Set for the Sonos group that plays: its slider sits under the row.
    var volume: ConnectModel?
    let action: () -> Void

    /// One line of text needs less room than two.
    static func height(withSub: Bool) -> CGFloat { withSub ? 60 : 52 }   // token-lint: allow draft 9 device row heights

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: action) {
                HStack(spacing: 12) {   // token-lint: allow draft 9 device row gap
                    Image(icon: icon, size: 22)
                        .dynamicTypeSize(...DynamicTypeSize.large)   // a symbol follows the text size; the 28 box must not outgrow
                        .foregroundStyle(active ? Theme.accent : Theme.font)
                        .frame(width: 28, height: 28)
                    VStack(alignment: .leading, spacing: 1) {   // token-lint: allow draft 9 device row text gap
                        Text(verbatim: title)
                            .growing(17)   // token-lint: allow draft 9 device row title
                            .foregroundStyle(active ? Theme.accent : Theme.font)
                            .lineLimit(2)
                        if let sub {
                            Text(verbatim: sub)
                                .growing(13)   // token-lint: allow draft 9 device row second line
                                .foregroundStyle(subAccent ? Theme.accent : Theme.fontQuiet)
                                .lineLimit(2)
                        }
                    }
                    Spacer(minLength: 0)
                    if busy {
                        LoadingSpinner().transition(.opacity)
                    } else if active {
                        Image(icon: "waveform", size: 20)
                            .dynamicTypeSize(...DynamicTypeSize.large)
                            .foregroundStyle(Theme.accent)
                            .transition(.opacity)
                    }
                }
                .padding(.horizontal, 12)   // token-lint: allow draft 9 card row padding
                .frame(height: Self.height(withSub: sub != nil))
                .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
            .disabled(!tappable)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(active ? .isSelected : [])

            if let volume {
                SonosVolumeSlider(connect: volume, height: 24)   // token-lint: allow draft 9 slider in a card
                    // Under the name: glyph (28) and gap (12) in; the card's own edge on the right.
                    .padding(.leading, 52)
                    .padding(.trailing, 14)
                    .padding(.bottom, 8)
                    .transition(.opacity)
            }
        }
        .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
    }
}
