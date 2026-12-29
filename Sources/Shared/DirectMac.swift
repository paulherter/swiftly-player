import Foundation
import SwiftlyCore
import SwiftlyDesign
import SwiftUI

/// **The Mac app that does not come from the App Store**: a second version of the same code, signed with the Developer ID and
/// without the sandbox (`Werkzeuge/mac-dmg.sh` builds it with `SWIFTLY_DIRECT_FLAG=SWIFTLY_DIRECT`).
///
/// What differs, and only here is it decided: Discord can be reached, the App Store sells nothing to it (Apple allows no
/// in-app purchase outside the store), and it asks GitHub for a newer version, because no store brings one.
enum DirectMac {
    #if SWIFTLY_DIRECT && targetEnvironment(macCatalyst)
    static let on = true
    #else
    static let on = false
    #endif
}

#if os(iOS)
/// The one check for a newer version, on a tap only, never at start (as on Windows and Linux).
@MainActor
@Observable
final class DirectUpdate {
    static let shared = DirectUpdate()

    enum State: Equatable {
        case idle, checking, current, failed
        case available(version: String, headline: String?)
    }

    private(set) var state = State.idle

    /// A tap on the row: the release's page when one was found, otherwise a new check. Returns the page to open.
    func tapped() -> URL? {
        switch state {
        case let .available(version, _): return URL(string: updateReleasePage(version: version))
        case .checking: return nil
        case .idle, .current, .failed:
            state = .checking
            Task { state = await Self.ask() }
            return nil
        }
    }

    private static func ask() async -> State {
        let info = Bundle.main.infoDictionary
        let version = info?["CFBundleShortVersionString"] as? String ?? ""
        let build = Int64(info?["CFBundleVersion"] as? String ?? "") ?? 0
        let ask = updateMacRequest(version: version)
        guard let url = URL(string: ask.url) else { return .failed }
        var request = URLRequest(url: url, timeoutInterval: Double(ask.timeoutMs ?? 20_000) / 1000)
        for header in ask.headers { request.setValue(header.value, forHTTPHeaderField: header.name) }
        // A session of its own: nothing of the media server's (cookies, own headers) goes to GitHub.
        let session = URLSession(configuration: .ephemeral)
        defer { session.finishTasksAndInvalidate() }
        guard let (body, answer) = try? await session.data(for: request) else { return .failed }
        return outcome(status: (answer as? HTTPURLResponse)?.statusCode ?? 0, body: body, version: version, build: build)
    }

    /// What an answer means; without the network, so it can be tested.
    nonisolated static func outcome(status: Int, body: Data, version: String, build: Int64) -> State {
        guard let status = UInt16(exactly: status),
              let found = try? updateMacParse(status: status, body: body, hereVersion: version, hereBuild: build) as UpdateRelease??
        else { return .failed }
        guard let release = found else { return .current }
        return .available(version: release.version, headline: release.headline)
    }
}

/// "Nach Updates suchen" on the help page, with the words of the Windows and Linux app.
struct DirectUpdateRow: View {
    @Environment(\.openURL) private var open
    private let update = DirectUpdate.shared

    var body: some View {
        SwiftlyRow(.navigation, symbol: "arrow.down.circle", title: title, under: under) {
            if let page = update.tapped() { open(page) }
        }
        .inWindow(.button(button))
    }

    private var title: Text {
        switch update.state {
        case .idle: Text("Nach Updates suchen")
        case .checking: Text("Wird gesucht …")
        case .current: Text("Swiftly ist aktuell")
        case .failed: Text("Hat nicht geklappt")
        case let .available(version, _): Text("Swiftly \(version) ist da")
        }
    }

    private var under: Text? {
        switch update.state {
        case .idle: Text("Swiftly fragt bei GitHub, ob es eine neuere Version gibt")
        case .checking, .current: nil
        case .failed: Text("GitHub antwortet nicht.")
        case let .available(_, headline): headline.map { Text(verbatim: $0) } ?? Text("Auf GitHub nachlesen")
        }
    }

    private var button: Text {
        if case .available = update.state { Text("Anzeigen") } else { Text("Suchen") }
    }
}
#endif
