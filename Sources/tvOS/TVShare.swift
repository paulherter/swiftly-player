// Compiled only with the switch (project.yml, `SWIFTLY_SHARE_FLAG`, Debug builds): a store build does not contain it.
#if SWIFTLY_SHARE
import SwiftUI
import SwiftlyDesign

// **"Verbundene Geräte" and "Gerät verbinden" on Apple TV.** The iPhone's two pages (`ShareViews`) for the remote: the list,
// and the code of the other device typed with the system keyboard. The Apple TV has no camera, so it only takes the code.

/// The hints use the TV size of the state page (`.inline` has only the phone's) at their own height, between title and buttons.
struct TVConnectedDevicesView: View {
    let close: () -> Void

    @State private var connecting = false
    @State private var code = ""
    @State private var chosen: ShareCore.Connected?
    @State private var problem: String?
    /// The id of the device that leaves for the new one. Nobody is chosen beforehand.
    @State private var leaves: String?
    @FocusState private var focus: Place?
    @FocusState private var field: Bool
    private var run: ShareRun { .shared }
    private enum Place: Hashable { case page, connect, confirm, done, device(String) }
    /// Eight cells of the TV stand in one line.
    private static let width: CGFloat = 1200
    private static let length = ShareRun.codeLength

    var body: some View {
        ZStack {
            Theme.reason.ignoresSafeArea()
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: connecting ? ShareWords.connect : ShareWords.devices)
                    .font(Theme.titleLarge)
                    .foregroundStyle(Theme.font)
                Group {
                    if connecting { connect } else { list }
                }
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            }
            .frame(width: Self.width, alignment: .leading)
        }
        .animation(Theme.reveal, value: run.step)
        .overlay(alignment: .top) {
            if let problem {
                SwiftlyToast(text: problem) { self.problem = nil }.padding(.top, Theme.edgeTop)
            }
        }
        .task { await run.load() }
        .onExitCommand { if connecting { leaveConnect() } else { close() } }
        .onDisappear { run.close() }
        .swiftlyDialogHost {
            $0.alert(chosen?.name ?? "", isPresented: Binding(get: { chosen != nil }, set: { if !$0 { chosen = nil } }), presenting: chosen) { device in
                Button("Abbrechen", role: .cancel) {}
                Button("Entfernen", role: .destructive) { Task { await remove(device) } }
            } message: { _ in
                Text(verbatim: ShareWords.removal)
            }
        }
    }

    // MARK: Verbundene Geräte

    @ViewBuilder private var list: some View {
        switch run.devices {
        case .loading:
            menuReachable
            SwiftlySpinner().frame(maxWidth: .infinity, minHeight: 240)
        case let .failed(why):
            SwiftlyStatusPage(.error, symbol: "exclamationmark.circle", verbatimTitle: why.shown, verbatimText: nil,
                              primary: (title: "Erneut versuchen", perform: { Task { await run.load() } }))
                .environment(\.swiftlyStatusTakesFocus, true)
                .environment(\.swiftlyPageOwnsErrorGlow, true)
                .fixedSize(horizontal: false, vertical: true)
        case let .list(devices, leaving):
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.lg) {
                if devices.isEmpty {
                    SwiftlyStatusPage(.empty, symbol: "laptopcomputer",
                                      verbatimTitle: ShareWords.none, verbatimText: ShareWords.noneText)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    SettingGroup {
                        ForEach(devices, id: \.rowKey) { device in
                            let goes = leaving == device.id
                            SwiftlyRow(.action, symbol: device.device.symbol, title: Text(verbatim: device.name),
                                       under: Text(verbatim: ShareWords.since(device.since)),
                                       value: goes ? String(localized: "Moment…") : nil,
                                       trailingSymbol: goes ? nil : "ellipsis") {
                                // One at a time; the row that goes says so and keeps the focus until it is gone.
                                if leaving == nil { chosen = device }
                            }
                            .focused($focus, equals: .device(device.id))
                        }
                    }
                }
                SettingGroup {
                    SwiftlyRow(.navigation, symbol: "plus", title: Text(verbatim: ShareWords.connect)) {
                        code = ""
                        connecting = true
                    }
                    .focused($focus, equals: .connect)
                }
            }
            .defaultFocus($focus, .connect)
            // The spinner's spot had the focus; it goes to the row that is always there.
            .onAppear { focus = .connect }
        }
    }

    /// No control on the page: a focusable spot keeps Back (`onExitCommand`) reachable, as on the sign-in pages.
    private var menuReachable: some View {
        Color.clear.frame(width: 1, height: 1).focusable().focused($focus, equals: .page).onAppear { focus = .page }
    }

    /// The row leaves with its focus; that goes on to its neighbour.
    private func remove(_ device: ShareCore.Connected) async {
        var next = Place.connect
        if case let .list(devices, _) = run.devices, let at = devices.firstIndex(where: { $0.id == device.id }) {
            let rest = devices.filter { $0.id != device.id }
            if !rest.isEmpty { next = .device(rest[min(at, rest.count - 1)].id) }
        }
        problem = await run.remove(device)
        if problem == nil, focus == nil || focus == .device(device.id) { focus = next }
    }

    // MARK: Gerät verbinden

    @ViewBuilder private var connect: some View {
        switch run.step {
        case .idle, .looking, .failed: entry
        case let .confirm(device, name, replaces):
            question(device, name, replaces: !replaces.isEmpty)
            if !replaces.isEmpty { choice(replaces) }
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Button("Verbinden") { Task { await run.confirm(replace: leaves) } }.buttonStyle(.tv()).focused($focus, equals: .confirm)
                    .disabled(!replaces.isEmpty && leaves == nil)
                Button("Abbrechen") { leaveConnect() }.buttonStyle(.tv())
            }
            .frame(maxWidth: .infinity)
            .padding(.top, SwiftlyTokens.TV.Spacing.xl)
            .onAppear {
                leaves = nil
                focus = replaces.first.map { .device($0.id) } ?? .confirm
            }
        case let .connecting(device, name):
            menuReachable
            question(device, name, replaces: false)
            SwiftlySpinner().frame(maxWidth: .infinity).padding(.top, SwiftlyTokens.TV.Spacing.xl)
        case let .done(device, name):
            SwiftlyStatusPage(.empty, symbol: device.symbol, verbatimTitle: String(localized: "Verbunden"),
                              verbatimText: ShareWords.has(name))
                .fixedSize(horizontal: false, vertical: true)
            Button("Fertig") { leaveConnect() }.buttonStyle(.tv()).focused($focus, equals: .done)
                .frame(maxWidth: .infinity)
                .padding(.top, SwiftlyTokens.TV.Spacing.xl)
                .onAppear { focus = .done }
        }
    }

    private var entry: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.lg) {
            Text(verbatim: ShareWords.typeCode)
                .font(Theme.body)
                .foregroundStyle(Theme.fontQuiet)
            SwiftlyCode(Array(code), slots: Self.length, split: Self.length / 2, dimmed: run.step == .looking, device: .tv, look: .app)
                // The gap in the middle takes any height it is offered; the cells keep theirs.
                .fixedSize(horizontal: false, vertical: true)
            // The field is locked while the code is looked up.
            if run.step == .looking { menuReachable }
            InputField(placeholder: "Code", text: $code, outer: $field)
                .disabled(run.step == .looking)
                .onAppear { field = true }
                .onChange(of: code) { _, new in
                    let clean = run.edit(new)
                    if clean != new { code = clean }
                }
                .onChange(of: run.step) { _, now in
                    guard case let .failed(_, again) = now else { return }
                    // A code that cannot be used any more makes room for the next one.
                    if again == .newCode { code = "" }
                    field = true
                }
            if case let .failed(why, again) = run.step {
                Text(verbatim: why.shown).font(Theme.small).foregroundStyle(Theme.error)
                if again == .sameCode, code.count == Self.length {
                    Button("Erneut versuchen") { Task { await run.look(code) } }.buttonStyle(.tv())
                }
            }
        }
    }

    private func question(_ device: ShareCore.Device, _ name: String, replaces: Bool) -> some View {
        SwiftlyStatusPage(.empty, symbol: device.symbol,
                          verbatimTitle: String(localized: "Dieses Gerät verbinden?"),
                          verbatimText: ShareWords.question(name, replaces: replaces))
            .fixedSize(horizontal: false, vertical: true)
    }

    private func choice(_ devices: [ShareCore.Connected]) -> some View {
        SettingGroup {
            ForEach(devices, id: \.rowKey) { device in
                SwiftlyRow(.action, symbol: device.device.symbol, title: Text(verbatim: device.name),
                           under: Text(verbatim: ShareWords.since(device.since)),
                           trailingSymbol: leaves == device.id ? "checkmark" : nil) {
                    leaves = device.id
                }
                .accessibilityAddTraits(leaves == device.id ? .isSelected : [])
                .focused($focus, equals: .device(device.id))
            }
        }
        .padding(.top, SwiftlyTokens.TV.Spacing.xl)
        // "Verbinden" can take the remote only once there is a choice.
        .onChange(of: leaves) { _, chosen in if chosen != nil { focus = .confirm } }
    }

    private func leaveConnect() {
        run.close()
        code = ""
        connecting = false
    }
}
#endif
