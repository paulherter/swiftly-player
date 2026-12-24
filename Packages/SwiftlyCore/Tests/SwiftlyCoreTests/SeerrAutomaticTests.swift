import Testing

@testable import SwiftlyCore

/// The same cases as the core's `a_password_goes_by_itself_to_https_or_where_http_was_chosen`.
@Suite("Seerr signs in by itself")
struct SeerrAutomaticTests {
    private let http = "http://tv.example.de:5055"
    private let secure = "https://tv.example.de"
    private func config(_ source: String?) -> String {
        let tail = source.map { #","source":"\#($0)""# } ?? ""
        return #"{"address":"\#(http)","headers":[]\#(tail)}"#
    }

    @Test func httpsAlwaysMay() {
        #expect(SeerrAutomatic.mayUsePassword(mediaAddress: secure, config: nil, address: "https://seerr.example.de"))
    }

    @Test func httpNeedsAnHttpServerOrATypedAddress() {
        #expect(SeerrAutomatic.mayUsePassword(mediaAddress: "http://192.168.1.5:8096", config: config("found")))
        #expect(SeerrAutomatic.mayUsePassword(mediaAddress: secure, config: config("typed"), address: http + "/"))
        #expect(!SeerrAutomatic.mayUsePassword(mediaAddress: secure, config: config("found")))
        #expect(!SeerrAutomatic.mayUsePassword(mediaAddress: secure, config: config(nil)))
        #expect(!SeerrAutomatic.mayUsePassword(mediaAddress: secure, config: nil, address: http))
        #expect(!SeerrAutomatic.mayUsePassword(mediaAddress: nil, config: config("found")))
        #expect(!SeerrAutomatic.mayUsePassword(
            mediaAddress: secure, config: config("typed"), address: "http://other.example.de"))
    }

    /// The same cases as the core's `only_a_found_http_session_next_to_an_https_server_is_dropped`.
    @Test func onlyAFoundHttpSessionNextToAnHttpsServerIsLeftOver() {
        #expect(SeerrAutomatic.isLeftoverOfSearch(mediaAddress: secure, config: config("found"), address: http + "/"))
        // Another device moved to https first, and the sync brought its address.
        let ahead = #"{"address":"https://tv.example.de:5055","source":"found"}"#
        #expect(SeerrAutomatic.isLeftoverOfSearch(mediaAddress: secure, config: ahead, address: http))
        #expect(!SeerrAutomatic.isLeftoverOfSearch(mediaAddress: secure, config: config("typed"), address: http))
        #expect(!SeerrAutomatic.isLeftoverOfSearch(mediaAddress: secure, config: config(nil), address: http))
        #expect(!SeerrAutomatic.isLeftoverOfSearch(mediaAddress: secure, config: nil, address: http))
        #expect(!SeerrAutomatic.isLeftoverOfSearch(mediaAddress: nil, config: config("found"), address: http))
        #expect(!SeerrAutomatic.isLeftoverOfSearch(
            mediaAddress: "http://tv.example.de", config: config("found"), address: http))
        #expect(!SeerrAutomatic.isLeftoverOfSearch(
            mediaAddress: secure, config: config("found"), address: "http://other.example.de"))
    }
}
