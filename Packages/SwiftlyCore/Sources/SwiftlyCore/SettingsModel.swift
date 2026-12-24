import Observation

/// The `@MainActor @Observable` adapter of `SettingsVm`: sections and rows come ready (German keys
/// translated by the core), writes go through `setSwitch`/`setChoice` and are validated there.
@MainActor
@Observable
public final class SettingsModel {
    public private(set) var sections: SettingsSections
    public private(set) var status: SettingsStatus
    /// The libraries page (groups of switches); empty with fewer than two libraries.
    public private(set) var libraries: [SettingsLibrarySection]

    @ObservationIgnored private let vm: SettingsVm
    @ObservationIgnored private let seen: UInt64

    public init(vm: SettingsVm) {
        self.vm = vm
        self.seen = vm.version()
        self.sections = vm.sections()
        self.status = vm.status()
        self.libraries = vm.libraryToggles()
    }

    /// Throws when the row is unknown, hidden or dimmed.
    public func setSwitch(_ key: String, _ on: Bool) throws { try vm.send(intent: .setSwitch(key: key, on: on)) }
    /// Throws when the value is not one of the row's options.
    public func setChoice(_ key: String, _ value: String) throws { try vm.send(intent: .setChoice(key: key, value: value)) }
    /// Throws when it would leave no library on.
    public func setLibrary(_ id: String, _ on: Bool) throws { try vm.send(intent: .setLibrary(id: id, on: on)) }
    public func setLibraryGroup(_ kind: String, _ on: Bool) throws { try vm.send(intent: .setLibraryGroup(kind: kind, on: on)) }
    public func confirmDisableDownloads(delete: Bool) throws { try vm.send(intent: .confirmDisableDownloads(delete: delete)) }
    public func cancelConfirm() throws { try vm.send(intent: .cancelConfirm) }
    /// New host facts (server, capabilities, stored downloads ...).
    public func facts(_ facts: SettingsFacts) throws { try vm.send(intent: .facts(facts: facts)) }
    /// The store changed from outside.
    public func reload() throws { try vm.send(intent: .reload) }
    /// Work for the host (sync a key, switch the download manager, delete downloads).
    public func takeEffects() -> [SettingsEffectOut] { vm.takeEffects() }

    /// Counts every change of the view model: a page view reads it, so it draws again and asks `page` anew.
    public private(set) var revision: UInt64 = 0

    /// One page of the settings tree for these host inputs; `nil` where the shell draws it itself
    /// (`headers`, `downloadsList`, `looks`, `management`).
    public func page(_ id: PageId, input: SettingsTreeInput) -> SettingsPage? { _ = revision; return vm.page(id: id, input: input) }
    /// A row of kind `action` was tapped (a plain action, or the question first when the row has one).
    public func action(_ key: String) throws { try vm.send(intent: .action(key: key)) }
    /// The answer to the `checkServer` effect (the core words the result).
    public func serverChecked(reachable: Bool, name: String?, version: String?) throws {
        try vm.send(intent: .serverChecked(reachable: reachable, name: name, version: version))
    }
    /// The answer to a question the core asked (`ConfirmKind`).
    public func confirm(_ kind: ConfirmKind, yes: Bool) throws { try vm.send(intent: .confirm(kind: kind, yes: yes)) }
    /// Edit the Home rows or genres (shift, drop, add, remove).
    public func home(_ edit: SettingsHomeEdit) throws { try vm.send(intent: .home(edit: edit)) }
    /// The names of the libraries and collections chosen for Home (the store keeps only ids); a page asks again when they change.
    public func setStartLibraries(_ choice: [HomeLibraryChoice]) { vm.setStartLibraries(choice: choice) }
    public func checkServer() throws { try vm.send(intent: .checkServer) }
    public func moveRow(_ key: String, delta: Int32) throws { try vm.send(intent: .moveRow(key: key, delta: delta)) }

    public func observe() async {
        let sectionsBit = partSettingsSections()
        let statusBit = partSettingsStatus()
        let vm = vm
        await observeChanges(from: seen, changed: { try await vm.changed(seen: $0) }) { change in
            if change.parts & sectionsBit != 0 { sections = vm.sections(); libraries = vm.libraryToggles() }
            if change.parts & statusBit != 0 { status = vm.status() }
            revision &+= 1
        }
    }
}
