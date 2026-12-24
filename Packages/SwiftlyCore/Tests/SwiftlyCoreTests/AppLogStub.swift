/// The app's log (`Sources/Shared/AppLog.swift`) is not part of this package; the shared files linked into the
/// tests (`PlayExtras.swift`) only write lines, so the tests keep them in memory.
enum AppLog {
    nonisolated(unsafe) static var lines: [String] = []
    static func writeOut(_ text: String) { lines.append(text) }
}
