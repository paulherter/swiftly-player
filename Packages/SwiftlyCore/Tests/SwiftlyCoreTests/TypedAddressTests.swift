import Foundation
import Testing

@testable import SwiftlyCore

/// **The typed-address cases of the old Swift rule, now asked of the core** (u7-2b).
///
/// `AppModelURLNormalizer.normalize/reversed/isHomeNetwork` and `Seerr.address/addresses` are gone from
/// JellyfinKit: the core alone decides the scheme of a typed address. These are their tests, moved here
/// unchanged in what they expect (from `AuthRequestTests`, `LiveServerTests` and `SeerrTests`) and pointed at
/// what the app calls now: `typedServerAddresses(raw:)` and `typedSeerrAddresses(raw:)`. The one case the old
/// rule got wrong, a public IP, is the last suite. Each case also has a Rust test; the table is in
/// `Notizen/u7-2b-apple-test-mapping.md`.
@Suite("Serveradresse") struct TypedAddressTests {

    private func first(_ raw: String) throws -> URL {
        let text = try #require(typedServerAddresses(raw: raw).first, "\(raw)")
        return try #require(URL(string: text), "\(raw)")
    }

    @Test("IP-Adressen bekommen http, nicht https")
    func ipGetsHTTP() throws {
        let url = try first("192.168.1.5:8096")
        #expect(url.scheme == "http")
        #expect(url.host() == "192.168.1.5")
        #expect(url.port == 8096)
    }

    @Test("Namen im Heimnetz bekommen http")
    func localGetsHTTP() throws {
        #expect(try first("kiste.local:8096").scheme == "http")
    }

    @Test("Oeffentliche Namen bekommen https")
    func publicGetsHTTPS() throws {
        #expect(try first("jellyfin.example.com").scheme == "https")
    }

    @Test("Ein angegebenes Schema wird nicht angetastet")
    func schemaStays() throws {
        #expect(typedServerAddresses(raw: "http://tv.example.de") == ["http://tv.example.de"])
        #expect(typedServerAddresses(raw: "https://192.168.1.5") == ["https://192.168.1.5"])
    }

    @Test("Ausweichadresse fuer den zweiten Versuch")
    func alternate() throws {
        #expect(typedServerAddresses(raw: "tv.example.de") == ["https://tv.example.de", "http://tv.example.de"])
        // Whoever is already on http needs no fallback address.
        #expect(typedServerAddresses(raw: "192.168.1.5") == ["http://192.168.1.5"])
    }

    @Test("IPv6-Adressen im Heimnetz bekommen Klammern und http")
    func ipv6() throws {
        #expect(try first("[fd00::5]:8096").scheme == "http")
        #expect(try first("fe80::1%en0").scheme == "http")
        #expect(try first("jellyfin.example.com:8096").scheme == "https")
        let bare = try first("fd00::5")
        #expect(bare.scheme == "http")
        let withPort = try first("[fd00::5]:8096")
        #expect(withPort.scheme == "http")
        #expect(withPort.port == 8096)
    }

    /// **Tailscale assigns addresses from 100.64.0.0/10, the CGNAT range.** It counts as the local network.
    @Test func tailscaleAddressGoesOverHTTP() throws {
        let url = try first("100.110.192.87:8096")
        #expect(url.scheme == "http")
        #expect(url.port == 8096)
    }

    @Test("Ergänzt https und entfernt Schrägstriche", arguments: [
        ("jellyfin.example.com",            "https://jellyfin.example.com"),
        ("https://jellyfin.example.com/",   "https://jellyfin.example.com"),
        ("http://192.168.1.5:8096",     "http://192.168.1.5:8096"),
        ("  jellyfin.example.com  ",        "https://jellyfin.example.com"),
    ])
    func normalize(input: String, expected: String) {
        #expect(typedServerAddresses(raw: input).first == expected)
    }

    @Test("Weist Unsinn zurück")
    func rejectsGarbage() {
        #expect(typedServerAddresses(raw: "").isEmpty)
        #expect(typedServerAddresses(raw: "   ").isEmpty)
    }
}

@Suite("Seerr-Adresse") struct TypedSeerrAddressTests {

    @Test("Die Adresse wird aufgeräumt, egal wie sie getippt wurde")
    func addressCleanUp() throws {
        for typedInput in ["seerr.example.de", "https://seerr.example.de/",
                           "https://seerr.example.de/api/v1", "  seerr.example.de/api/  "] {
            #expect(typedSeerrAddresses(raw: typedInput).first == "https://seerr.example.de", "\(typedInput)")
        }
    }

    @Test("Eine IP im Heimnetz bekommt http, ein Name https")
    func homeNetworkGetsHttp() throws {
        #expect(typedSeerrAddresses(raw: "192.168.1.9:5055").first?.hasPrefix("http://") == true)
        #expect(typedSeerrAddresses(raw: "10.0.0.4").first?.hasPrefix("http://") == true)
        #expect(typedSeerrAddresses(raw: "seerr.local:5055").first?.hasPrefix("http://") == true)
        #expect(typedSeerrAddresses(raw: "seerr.example.de").first?.hasPrefix("https://") == true)
    }

    @Test("http bleibt http, wenn es dasteht")
    func httpStays() throws {
        #expect(typedSeerrAddresses(raw: "http://192.168.1.9:5055").first == "http://192.168.1.9:5055")
    }

    @Test("Leer ist keine Adresse")
    func emptyIsNot() {
        #expect(typedSeerrAddresses(raw: "   ").isEmpty)
    }

    @Test("Ohne Schema wird geraten — und der zweite Versuch steht daneben")
    func secondAttempt() {
        #expect(typedSeerrAddresses(raw: "seerr.beispiel.de") == ["https://seerr.beispiel.de", "http://seerr.beispiel.de"])
        // An address on the home network guesses the other way round and falls back upward.
        #expect(typedSeerrAddresses(raw: "192.168.1.9:5055") == ["http://192.168.1.9:5055", "https://192.168.1.9:5055"])
    }

    @Test("Der Anhang faellt weg, das Schema bleibt")
    func attachment() {
        #expect(typedSeerrAddresses(raw: "https://seerr.beispiel.de/api/v1") == ["https://seerr.beispiel.de"])
    }

    @Test("Leere Eingabe ergibt nichts")
    func empty() {
        #expect(typedSeerrAddresses(raw: "   ").isEmpty)
    }

    @Test("Wer das Schema selbst tippt, bekommt keinen zweiten Versuch")
    func tapItSchemaApplies() {
        #expect(typedSeerrAddresses(raw: "https://seerr.beispiel.de").count == 1)
        #expect(typedSeerrAddresses(raw: "http://192.168.1.9:5055").count == 1)
    }
}

/// u7-2b: what the old Swift rule got wrong. A public IP typed without a scheme starts on https; plain http
/// is only ever the second address, and the core asks (`InsecureServer`) before it is tried.
@Suite("Oeffentliche IP") struct TypedPublicAddressTests {

    @Test("Eine oeffentliche IP ohne Schema beginnt mit https", arguments: [
        "203.0.113.7:8096", "8.8.8.8", "134744072", "[2001:db8::7]:8096",
    ])
    func publicIPStartsOnHTTPS(raw: String) {
        #expect(typedServerAddresses(raw: raw).first?.hasPrefix("https://") == true, "\(raw)")
        #expect(typedSeerrAddresses(raw: raw).first?.hasPrefix("https://") == true, "\(raw)")
    }
}
