import Foundation
import Testing

@testable import SwiftlyCore

/// u2-13: the host tells the core WHY a transfer stopped. A refused file (404, 401, 403, a bad address, a disk that
/// cannot be written) fails the title at once (`transferRejected`); a network error or a server that is only
/// busy (408, 429, 5xx) is temporary (`transferFailed`: the core waits and tries again, about eight minutes).
@Suite struct U2_13HostRejectionsTests {
    private let parts = URLSessionDownloadHost.Parts(id: "a", generation: 3, file: "u1-a.mkv")

    private func isRejected(_ intent: DownloadsIntent) -> Bool {
        if case .transferRejected(let id, let generation, let file, _) = intent {
            return id == "a" && generation == 3 && file == "u1-a.mkv"
        }
        return false
    }

    private func isTemporary(_ intent: DownloadsIntent) -> Bool {
        if case .transferFailed(let id, let generation, let file, _, let resume) = intent {
            return id == "a" && generation == 3 && file == "u1-a.mkv" && resume == nil
        }
        return false
    }

    @Test(arguments: [400, 401, 403, 404, 410]) func aRefusedFileIsRejected(status: Int) {
        let intent = URLSessionDownloadHost.statusIntent(parts, status: status, reason: "status \(status)")
        #expect(isRejected(intent), "\(status) became \(intent)")
    }

    @Test(arguments: [408, 429, 500, 502, 503, 504]) func aBusyServerIsTemporary(status: Int) {
        let intent = URLSessionDownloadHost.statusIntent(parts, status: status, reason: "status \(status)")
        #expect(isTemporary(intent), "\(status) became \(intent)")
    }

    @Test(arguments: [
        URLError.notConnectedToInternet, .networkConnectionLost, .timedOut, .cannotConnectToHost, .cannotFindHost,
        .dnsLookupFailed,
    ]) func aNetworkErrorIsTemporary(code: URLError.Code) {
        let error = URLError(code) as NSError
        let intent = URLSessionDownloadHost.errorIntent(parts, error: error, reason: "net", resume: nil)
        #expect(isTemporary(intent), "\(code) became \(intent)")
    }

    @Test func aNetworkErrorKeepsItsResumeData() {
        let error = URLError(.networkConnectionLost) as NSError
        let intent = URLSessionDownloadHost.errorIntent(parts, error: error, reason: "net", resume: Data("teil".utf8))
        guard case .transferFailed(_, _, _, _, let resume) = intent else {
            Issue.record("expected transferFailed, got \(intent)")
            return
        }
        #expect(resume == Data("teil".utf8))
    }

    @Test(arguments: [NSFileWriteOutOfSpaceError, NSFileWriteNoPermissionError, NSFileWriteVolumeReadOnlyError])
    func aDiskThatCannotBeWrittenIsRejected(code: Int) {
        let error = NSError(domain: NSCocoaErrorDomain, code: code)
        let intent = URLSessionDownloadHost.errorIntent(parts, error: error, reason: "disk", resume: nil)
        #expect(isRejected(intent), "cocoa \(code) became \(intent)")
    }

    @Test(arguments: [URLError.badURL, .unsupportedURL])
    func anAddressThatIsNoAddressIsRejected(code: URLError.Code) {
        let error = URLError(code) as NSError
        let intent = URLSessionDownloadHost.errorIntent(parts, error: error, reason: "address", resume: nil)
        #expect(isRejected(intent), "\(code) became \(intent)")
    }
}
