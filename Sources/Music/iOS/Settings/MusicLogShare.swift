import JellyfinKit
import SwiftUI
import SwiftlyMusicCore
import UIKit

/// **"Protokoll teilen": the last hour as a text file**, worded by the core (`logShareText`: version line, system
/// line, `Stand <UTC time>`, an empty line, the lines with credentials blacked out). The lines are the ones `LogRing`
/// keeps; `AppCore` feeds the core's log into it. The server address stays, because without it a network error cannot
/// be read.
struct MusicLogFile: Identifiable {
    let url: URL
    var id: String { url.path }

    static var fileName: String { SwiftlyMusicCore.logShareFileName() }

    @MainActor
    static func write(now: Date = Date()) -> MusicLogFile? {
        let text = text(excerpt: LogRing.shared.excerpt(seconds: 3600, now: now), now: now)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(fileName)
        do {
            try Data(text.utf8).write(to: url, options: .atomic)
        } catch {
            print("[music-log] could not write the log file: \(error.localizedDescription)")
            return nil
        }
        print("[music-log] share file written: \(url.lastPathComponent), \(text.split(separator: "\n", omittingEmptySubsequences: false).count) lines")
        return MusicLogFile(url: url)
    }

    @MainActor
    static func text(excerpt: [String], now: Date) -> String {
        let info = Bundle.main.infoDictionary
        let version = "\(info?["CFBundleShortVersionString"] as? String ?? "?") (\(MusicBuild.label(info)))"
        let v = ProcessInfo.processInfo.operatingSystemVersion
        let system = SwiftlyMusicCore.logShareSystemIos(
            major: Int64(v.majorVersion), minor: Int64(v.minorVersion), patch: Int64(v.patchVersion),
            model: UIDevice.current.model)
        return SwiftlyMusicCore.logShareText(
            version: version, system: system, nowUnixSeconds: now.timeIntervalSince1970, lines: excerpt)
    }
}

/// The system share sheet for a file.
struct MusicShareSheet: UIViewControllerRepresentable {
    let file: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [file], applicationActivities: nil)
    }

    func updateUIViewController(_ sheet: UIActivityViewController, context: Context) {}
}
