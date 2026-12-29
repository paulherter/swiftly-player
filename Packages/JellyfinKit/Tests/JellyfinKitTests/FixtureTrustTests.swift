#if DEBUG && SWIFTLY_FIXTURE_TRUST
import Foundation
import Testing
@testable import JellyfinKit

/// Compiled only with the switch of the Mac test build (`OTHER_SWIFT_FLAGS`), like the code it tests.
@Suite("The Mac test app's one certificate")
struct FixtureTrustTests {
    @Test func onlyTheTestIdentityInAMemoryRunMayUseIt() {
        #expect(FixtureTrust.mayRun(bundle: "de.paulherter.swiftly.apple11ref", arguments: ["Swiftly", "-SwiftlyLiveMemory"]))
        #expect(!FixtureTrust.mayRun(bundle: "de.paulherter.swiftly.apple11ref", arguments: ["Swiftly"]))
        #expect(!FixtureTrust.mayRun(bundle: "de.paulherter.swiftly", arguments: ["Swiftly", "-SwiftlyLiveMemory"]))
        #expect(!FixtureTrust.mayRun(bundle: nil, arguments: ["Swiftly", "-SwiftlyLiveMemory"]))
    }

    @Test func everyOtherCertificateIsLeftToTheSystem() {
        let trust = NSURLAuthenticationMethodServerTrust
        #expect(!FixtureTrust.accepts(host: "127.0.0.1", method: trust, leaf: Data("another certificate".utf8)))
        #expect(!FixtureTrust.accepts(host: "127.0.0.1", method: trust, leaf: nil))
        #expect(FixtureTrust.certificate.count == 64)
    }

    /// The real file is no part of the repository: `SWIFTLY_FIXTURE_CERT` names it.
    @Test(.enabled(if: ProcessInfo.processInfo.environment["SWIFTLY_FIXTURE_CERT"] != nil))
    func theFixtureCertificateOnlyForThisMachine() throws {
        let pem = try String(contentsOfFile: #require(ProcessInfo.processInfo.environment["SWIFTLY_FIXTURE_CERT"]), encoding: .utf8)
        let leaf = try #require(Data(base64Encoded: pem.split(separator: "\n").filter { !$0.hasPrefix("-----") }.joined()))
        let trust = NSURLAuthenticationMethodServerTrust
        #expect(FixtureTrust.accepts(host: "127.0.0.1", method: trust, leaf: leaf))
        #expect(!FixtureTrust.accepts(host: "localhost", method: trust, leaf: leaf))
        #expect(!FixtureTrust.accepts(host: "127.0.0.1", method: NSURLAuthenticationMethodHTTPBasic, leaf: leaf))
    }
}
#endif
