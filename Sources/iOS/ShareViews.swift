// Compiled only with the switch (project.yml, `SWIFTLY_SHARE_FLAG`, Debug builds): a store build does not contain it.
#if SWIFTLY_SHARE
import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

// **"Verbundene Geräte" and "Gerät verbinden" on iPhone, iPad and Mac.** Another device of the supporter
// shows a code; typed here (or brought by the link of its QR code) and confirmed, that device has the support as well. States, checks and problem texts are the
// core's, held by `ShareRun`; here is only how it looks. No price, no link, no other way to buy.

// MARK: - Verbundene Geräte

struct ConnectedDevicesView: View {
    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide
    @State private var chosen: SwiftlyCore.SharedDevice?
    @State private var asks = false
    @State private var connecting = false
    @State private var problem: String?
    private var run: ShareRun { .shared }

    var body: some View {
        Subpage(title: ShareWords.devices, back: { back() }) {
            ZStack(alignment: .top) {
                Theme.reason.ignoresSafeArea()
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        switch run.devices {
                        case .loading:
                            SwiftlySpinner().frame(maxWidth: .infinity).padding(.top, SwiftlyTokens.Spacing.cardGap)
                        case let .failed(why):
                            SwiftlyStatusPage(.error, placement: .inline, symbol: "exclamationmark.circle", verbatimTitle: why.shown,
                                              verbatimText: nil,
                                              primary: (title: "Erneut versuchen", perform: { Task { await run.load() } }))
                        case let .list(devices, leaving):
                            list(devices, leaving)
                            connect
                        }
                    }
                    .padding(.bottom, SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg)
                    .frame(maxWidth: wide ? Theme.readWidth : .infinity, alignment: .leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .scrollIndicators(.hidden)
            }
        }
        .task { await run.load() }
        .navigationDestination(isPresented: $connecting) { ConnectDeviceView() }
        .overlay(alignment: .topTrailing) {
            SwiftlySheet(opened: $asks, title: chosen?.name ?? "", actions: [
                TitleAction(symbol: "trash", text: "Entfernen", cautionary: true) {
                    guard let chosen else { return }
                    Task { problem = await run.remove(chosen) }
                },
            ], note: "\(ShareWords.removal)")
        }
        .overlay {
            if let problem { SwiftlyToast(text: problem) { self.problem = nil } }
        }
    }

    @ViewBuilder private func list(_ devices: [SwiftlyCore.SharedDevice], _ leaving: String?) -> some View {
        if devices.isEmpty {
            SwiftlyStatusPage(.empty, placement: .inline, symbol: "laptopcomputer",
                              verbatimTitle: ShareWords.none, verbatimText: ShareWords.noneText)
        } else {
            SettingGroup {
                ForEach(Array(devices.enumerated()), id: \.element.rowKey) { index, device in
                    if index > 0 { SwiftlySheetLine() }
                    let goes = leaving == device.id
                    SwiftlyRow(.action, symbol: device.device.symbol, title: Text(verbatim: device.name),
                               under: Text(verbatim: ShareWords.since(device.since)),
                               value: goes ? String(localized: "Moment…") : nil,
                               trailingSymbol: goes ? nil : "ellipsis") {
                        // One at a time; the row that goes says so.
                        guard leaving == nil else { return }
                        chosen = device
                        asks = true
                    }
                }
            }
        }
    }

    private var connect: some View {
        SettingGroup {
            SwiftlyRow(.navigation, symbol: "plus", title: Text(verbatim: ShareWords.connect), action: { connecting = true })
        }
    }
}

// MARK: - Gerät verbinden

struct ConnectDeviceView: View {
    @Environment(\.dismiss) private var back
    /// The code of a scanned link: filled in once, as if typed.
    @State private var scanned: String?
    @State private var code = ""
    @State private var owner = 0
    private var run: ShareRun { .shared }

    init(scanned: String? = nil) { _scanned = State(initialValue: scanned) }

    var body: some View {
        Subpage(form: ShareWords.connect, back: { back() }) {
            Group {
                switch run.step {
                case .idle, .looking, .failed: entry
                case let .confirm(device, name, replaces): question(device, name, replaces)
                case let .connecting(device, name): question(device, name, nil)
                case let .done(device, name):
                    SwiftlyStatusPage(.empty, placement: .inline, symbol: device.symbol,
                                      verbatimTitle: String(localized: "Verbunden"),
                                      verbatimText: ShareWords.has(name))
                }
            }
            .padding(.top, SwiftlyTokens.Spacing.cardGap)
            .transition(.opacity)
            .animation(Theme.reveal, value: run.step)
        } dock: {
            switch run.step {
            case .confirm:
                Button { Task { await run.confirm() } } label: { Text("Verbinden") }.buttonStyle(.primary())
                quiet("Abbrechen") { again() }
            case .connecting:
                Button {} label: { Text("Verbinden") }.buttonStyle(.primary(loading: true)).disabled(true)
            case .done:
                Button { back() } label: { Text("Fertig") }.buttonStyle(.primary())
            case .failed(_, .sameCode) where code.count == ShareRun.codeLength:
                Button { Task { await run.look(code) } } label: { Text("Erneut versuchen") }.buttonStyle(.primary())
            default:
                EmptyView()
            }
        }
        .onChange(of: code) { _, new in
            let clean = run.edit(new)
            if clean != new { code = clean }
        }
        // A code that cannot be used any more makes room for the next one; what was wrong stays on screen.
        .onChange(of: run.step) { _, now in
            if case .failed(_, .newCode) = now { code = "" }
        }
        .task {
            guard let link = scanned else { return }
            scanned = nil
            code = link
        }
        .onAppear { owner = run.enter() }
        .onDisappear { run.leave(owner) }
    }

    private var entry: some View {
        VStack(spacing: SwiftlyTokens.Spacing.blockGap) {
            SwiftlyLoginTitle(title: nil, line: ShareWords.typeCode, look: .app)
            ShareCodeEntry(code: $code, busy: run.step == .looking)
            if case let .failed(why, _) = run.step {
                SwiftlyLoginText(why.shown, role: .error, look: .app)
            }
        }
    }

    private func question(_ device: SwiftlyCore.ShareDevice, _ name: String, _ replaces: Double?) -> some View {
        SwiftlyStatusPage(.empty, placement: .inline, symbol: device.symbol,
                          verbatimTitle: String(localized: "Dieses Gerät verbinden?"),
                          verbatimText: ShareWords.question(name, replaces))
    }

    private func quiet(_ title: LocalizedStringKey, action: @escaping () -> Void) -> some View {
        Button(action: action) { Text(title) }.buttonStyle(.quietLink(accent: false)).frame(maxWidth: .infinity)
    }

    private func again() {
        code = ""
        run.close()
    }
}

/// Eight cells over a hidden field, like the PIN of a Plex profile (`LoginPinEntry`). Which characters a code can have
/// is the core's to judge; the cells only show capitals.
private struct ShareCodeEntry: View {
    @Binding var code: String
    let busy: Bool
    @FocusState private var focused: Bool
    private static let length = ShareRun.codeLength

    var body: some View {
        SwiftlyCode(Array(code), slots: Self.length, split: Self.length / 2,
                    active: busy ? nil : min(code.count, Self.length - 1), dimmed: busy, look: .app)
            .overlay {
                TextField("", text: $code)
                    .keyboardType(.asciiCapable)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .focused($focused).opacity(0.011).disabled(busy)
                    .accessibilityIdentifier("share-code-input")
                    .accessibilityLabel(Text("Code"))
                    .accessibilityValue(Text(verbatim: code.map(String.init).joined(separator: " ")))
            }
            .contentShape(Rectangle())
            .onTapGesture { focused = true }
            .onAppear { focused = true }
            // Locked while it was looked up, the field lost the keyboard; after a problem the person types on.
            .onChange(of: busy) { _, now in if !now { focused = true } }
    }
}
#endif
