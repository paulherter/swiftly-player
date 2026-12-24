import Foundation
import Testing

@testable import SwiftlyCore

/// Walks every row the old Swift settings screens showed (`SettingsView`, `PlaybackSettingsView`,
/// `PresentationView`, written down below by section, order, title, second line and value text)
/// and compares it with what `SettingsModel` serves, on a fresh install and on a few states that
/// change the rows. The old screens read the same `UserDefaults` keys, so the values come from there.
@Suite(.serialized) final class SettingsRowsParityTests: Sendable {
    deinit { TestDefaults.remove(for: Self.self) }

    struct Old {
        let key: String
        let title: String
        var under: String? = nil
        /// The text on the right (choice / info / link rows); `nil` for switches.
        var value: String? = nil
        var enabled = true
    }

    @MainActor
    private func model(_ facts: SettingsFacts, _ prepare: (UserDefaults) -> Void = { _ in }) throws -> SettingsModel {
        let defaults = TestDefaults.make(for: Self.self)
        prepare(defaults)
        let store = UserDefaultsSettingsStore(defaults: defaults)
        let model = SettingsModel(vm: makeCore().settingsVmNative(store: store, locale: "de", facts: facts))
        store.flush()
        return model
    }

    private func value(_ row: SettingsRow) -> String? {
        switch row.control {
        case .choice(_, let shown, _): shown
        case .info(let value): value
        case .link(let value): value
        case .switch: nil
        }
    }

    @MainActor
    private func expect(_ model: SettingsModel, section: String, _ old: [Old]) {
        let rows = model.sections.sections.first { $0.titleKey == section }?.rows ?? []
        #expect(rows.map(\.key) == old.map(\.key), "\(section): order")
        for (row, was) in zip(rows, old) {
            #expect(row.title == was.title, "\(was.key) title")
            #expect(row.under == was.under, "\(was.key) under")
            #expect(value(row) == was.value, "\(was.key) value")
            #expect(row.enabled == was.enabled, "\(was.key) enabled")
        }
    }

    @Test @MainActor func freshInstallPlayback() throws {
        let m = try model(settingsFacts())
        expect(m, section: "Qualität", [
            Old(key: "immerDirectPlay", title: "Immer Direct Play"),
            // Direct Play is on by default, so the bitrate row is dimmed with its note.
            Old(key: "bitratenGrenze", title: "Höchste Bitrate", under: "Nicht nötig bei Direct Play",
                value: "Unbegrenzt", enabled: false),
            // Offered where the engine reads the level (Apple), 04d3e6e1e + 6ad19dfde.
            Old(key: "pufferstufe", title: "Puffer", value: "Normal"),
        ])
        expect(m, section: "Sprache", [
            Old(key: "tonSprache", title: "Ton", value: "Automatisch"),
            Old(key: "utSprache", title: "Untertitel", value: "Aus"),
            Old(key: "utAuto", title: "Untertitel automatisch"),
            Old(key: "utAussehen", title: "Untertitel-Stil", value: ""),
        ])
        expect(m, section: "Ablauf", [
            Old(key: "naechsteAuto", title: "Nächste Folge automatisch"),
            Old(key: "introAbspannAuto", title: "Intro und Abspann"),
            Old(key: "naechsteKnopfAus", title: "Nächste-Folge-Knopf ausblenden"),
        ])
        expect(m, section: "Im Player", [
            Old(key: "zurueckSek", title: "Zurückspulen", value: "10 s"),
            Old(key: "vorSek", title: "Vorspulen", value: "10 s"),
            Old(key: "querformatFest", title: "Querformat sperren"),
            Old(key: "technikschild", title: "Technische Daten"),
            Old(key: "endzeitImPlayer", title: "Endzeit im Player"),
        ])
    }

    @Test @MainActor func iPadHasNoLandscapeLockAndNoConvertingServerFixesDirectPlay() throws {
        var facts = settingsFacts()
        facts.landscapeLockPossible = false
        facts.canConvert = false
        let m = try model(facts) { $0.set(false, forKey: "immerDirectPlay") }
        let rows = m.sections.sections.flatMap(\.rows)
        #expect(!rows.contains { $0.key == "querformatFest" })
        let direct = try #require(rows.first { $0.key == "immerDirectPlay" })
        #expect(direct.enabled == false)
        if case .switch(let on) = direct.control { #expect(on) }
    }

    @Test @MainActor func bitrateLimitAndSeconds() throws {
        var facts = settingsFacts()
        facts.server = "http://a:8096"
        let m = try model(facts) {
            $0.set(false, forKey: "immerDirectPlay|http://a:8096")
            $0.set(8, forKey: "bitratenGrenze|http://a:8096")
            $0.set(15, forKey: "zurueckSek")
        }
        expect(m, section: "Qualität", [
            Old(key: "immerDirectPlay", title: "Immer Direct Play"),
            Old(key: "bitratenGrenze", title: "Höchste Bitrate", value: "8 Mbit/s"),
            Old(key: "pufferstufe", title: "Puffer", value: "Normal"),
        ])
        let rows = m.sections.sections.flatMap(\.rows)
        #expect(value(try #require(rows.first { $0.key == "zurueckSek" })) == "15 s")
    }

    @Test @MainActor func offlineGroup() async throws {
        var facts = settingsFacts()
        facts.storedDownloads = 3
        facts.storedBytes = 2_310_000_000
        // The Downloads switch lives on the page "Funktionen" since dac6b4306a; "Offline" keeps the rows that need it on.
        let off = try model(facts)
        #expect(off.sections.sections.first { $0.titleKey == "Offline" } == nil)
        let features = off.sections.sections.first { $0.titleKey == "Funktionen" }?.rows.first { $0.key == "downloadsAn" }
        #expect(features?.title == "Downloads")
        // Rows have no second line since the Catalyst build 61 reference (4fe6a1034).
        #expect(features?.under == nil)
        let on = try model(facts) { $0.set(true, forKey: "downloadsAn") }
        expect(on, section: "Offline", [
            Old(key: "nurUeberWLAN", title: "Nur über WLAN"),
            Old(key: "naechsteFolgeLaden", title: "Nächste Folge vorab laden"),
            Old(key: "downloadsSpeicher", title: "Speicher", under: "3 Titel auf diesem Gerät", value: "2,31 GB"),
        ])
        // Turning Downloads off while titles are stored asks first; nothing is written yet.
        let observing = Task { @MainActor in await on.observe() }
        try on.setSwitch("downloadsAn", false)
        #expect(await eventuallyOnMain { on.status.confirm == .disableDownloads })
        try on.cancelConfirm()
        #expect(await eventuallyOnMain { on.status.confirm == nil })
        observing.cancel()
        await observing.value
    }

    @Test @MainActor func serverAndSyncGroups() throws {
        var facts = settingsFacts()
        facts.ownHeaders = 2
        facts.seerrConnected = true
        let m = try model(facts)
        expect(m, section: "Server und Dienste", [
            // The page draws this row itself and reads the state and the answer of the check from it.
            Old(key: "verbindungPruefen", title: "Verbindung prüfen"),
            Old(key: "eigeneHeader", title: "Eigene Header", value: "2"),
            Old(key: "seerr", title: "Seerr", value: "Angemeldet"),
            // Added after the old screens: the core's switch that hides "Vom Server löschen" everywhere.
            Old(key: "loeschenSperren", title: "Löschen vom Server sperren"),
        ])
        expect(m, section: "Synchronisierung", [
            // No second line since 03e1379779 / 9fd2a8e931: the footer under the card says where it lives.
            Old(key: "einstellungenSync", title: "Auf allen Geräten gleich"),
        ])
        // A server without Seerr and without display preferences shows neither.
        facts.seerr = false
        facts.settingsSync = false
        let bare = try model(facts)
        #expect(bare.sections.sections.first { $0.titleKey == "Synchronisierung" } == nil)
        #expect(bare.sections.sections.flatMap(\.rows).contains { $0.key == "seerr" } == false)
    }

    @Test @MainActor func appearanceGroup() throws {
        let plain = try model(settingsFacts())
        expect(plain, section: "Filme und Serien", [
            Old(key: "fortschritt", title: "Fortschritt auf Kacheln"),
            Old(key: "merklisteAn", title: "Merkliste"),
            Old(key: "alphabetAn", title: "Alphabet in Listen"),
            Old(key: "titelAlsLogo", title: "Titel als Logo"),
            // Added after the old screens: a core switch read by every platform's lists.
            Old(key: "leereSerienAusblenden", title: "Leere Serien ausblenden"),
            // New in the core after the old screens, no second line: "Fehlende Folgen zeigen", "Folgenbild in Listen",
            // "Sammlungen im Querformat" (settings tree goldens).
            Old(key: "fehlendeFolgenAn", title: "Fehlende Folgen zeigen"),
            Old(key: "folgenbildInListen", title: "Folgenbild in Listen"),
            Old(key: "sammlungenQuer", title: "Sammlungen im Querformat"),
        ])
        var facts = settingsFacts()
        facts.watchersPlugin = true
        let withPlugin = try model(facts)
        let keys = withPlugin.sections.sections.first { $0.titleKey == "Filme und Serien" }?.rows.map(\.key)
        #expect(keys == ["fortschritt", "merklisteAn", "gesehenVonAn", "alphabetAn", "titelAlsLogo", "leereSerienAusblenden", "fehlendeFolgenAn", "folgenbildInListen", "sammlungenQuer"])
        let gesehen = withPlugin.sections.sections.flatMap(\.rows).first { $0.key == "gesehenVonAn" }
        #expect(gesehen?.title == "Gesehen von")
        #expect(gesehen?.under == nil)
        let start = plain.sections.sections.first { $0.titleKey == "Startseite" }?.rows
        // "Läuft gerade" (Live TV row) comes first since dac6b4306a; "Neuzugänge trennen" follows it.
        #expect(start?.first?.title == "Läuft gerade")
        #expect(start?.first?.under == nil)
        #expect(start?.dropFirst().first?.title == "Neuzugänge trennen")
        #expect(start?.dropFirst().first?.under == nil)
    }

    /// Old screen: choosing a subtitle language switches "automatic" on (it starts on; this is a user who turned it off).
    @Test @MainActor func subtitleLanguageSwitchesAutomaticOn() throws {
        let defaults = TestDefaults.make(for: Self.self)
        let store = UserDefaultsSettingsStore(defaults: defaults)
        let m = SettingsModel(vm: makeCore().settingsVmNative(store: store, locale: "de", facts: settingsFacts()))
        try m.setSwitch("utAuto", false)
        try m.setChoice("utSprache", "Deutsch")
        store.flush()
        #expect(defaults.string(forKey: "utSprache") == "Deutsch")
        #expect(defaults.object(forKey: "utAuto") as? Bool == true)
    }
}
