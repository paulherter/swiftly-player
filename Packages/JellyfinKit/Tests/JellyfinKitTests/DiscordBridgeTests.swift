#if os(macOS)
import Darwin
import Foundation
@testable import JellyfinKit
import XCTest

/// The wire to Discord against a socket of our own in a folder of our own: never the Discord that runs on this Mac.
final class DiscordBridgeTests: XCTestCase {
    private var folder = ""
    private var before: String?

    override func setUpWithError() throws {
        // Short on purpose: a socket path has to stay under 104 bytes.
        folder = "/tmp/swdc-\(getpid())-\(Int.random(in: 0...99_999))"
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: false)
        before = ProcessInfo.processInfo.environment["TMPDIR"]
        setenv("TMPDIR", folder, 1)
    }

    override func tearDown() {
        if let before { setenv("TMPDIR", before, 1) } else { unsetenv("TMPDIR") }
        unlink("\(folder)/discord-ipc-0")
        rmdir(folder)
    }

    /// Discord quits while a film runs: the next report fails quietly, the app goes on, and a Discord opened again gets the film.
    func testDiscordQuitsAndComesBack() async throws {
        let bridge = DiscordBridge(hostApp: "1")
        let film = DiscordDisplay(title: "Film", subline: "S1:E1", from: Date(), until: Date().addingTimeInterval(60))

        let first = try FakeDiscord(folder)
        await bridge.showItem(film)
        let wire = first.take()
        XCTAssertEqual(try FakeDiscord.frame(wire).0, 0, "the handshake comes first")
        let (kind, body) = try FakeDiscord.frame(wire)
        XCTAssertEqual(kind, 1)
        XCTAssertEqual(body["cmd"] as? String, "SET_ACTIVITY")
        let activity = (body["args"] as? [String: Any])?["activity"] as? [String: Any]
        XCTAssertEqual(activity?["details"] as? String, "Film")
        XCTAssertNotNil(activity?["timestamps"])
        close(wire); first.quit()

        // Without SO_NOSIGPIPE the test process ends here.
        await bridge.showItem(film)
        await bridge.showItem(nil)

        let second = try FakeDiscord(folder)
        await bridge.showItem(film)
        let again = second.take()
        XCTAssertEqual(try FakeDiscord.frame(again).0, 0)
        XCTAssertEqual(try FakeDiscord.frame(again).0, 1)
        close(again); second.quit()
    }

    /// Everyone sees the profile: only a picture TMDB shows to everybody goes out, never an address of the user's server.
    func testOnlyPublicCoversGoOut() throws {
        let tmdb = "https://image.tmdb.org/t/p/w500/aB3-_x.jpg"
        func image(_ cover: String?) throws -> String? {
            let sent = DiscordDisplay(title: "Film", cover: cover).asWordsBook
            let text = String(decoding: try JSONSerialization.data(withJSONObject: sent), as: UTF8.self)
            XCTAssertFalse(text.contains("secret") || text.contains("jelly"), text)
            return (sent["assets"] as? [String: Any])?["large_image"] as? String
        }
        XCTAssertEqual(try image("https://image.tmdb.org/t/p/original/aB3-_x.jpg"), tmdb)
        XCTAssertEqual(try image(tmdb), tmdb)
        XCTAssertEqual(try image(nil), DiscordDisplay.symbolText)
        for hidden in [
            "https://jelly.example.de/Items/1/Images/Primary?api_key=secret",
            "http://image.tmdb.org/t/p/original/a.jpg",
            "https://image.tmdb.org/t/p/original/a.jpg?api_key=secret",
            "https://image.tmdb.org/t/p/original/a.jpg#secret",
            "https://image.tmdb.org@jelly.example.de/t/p/original/a.jpg",
            "https://user:secret@image.tmdb.org/t/p/original/a.jpg",
            "https://image.tmdb.org.example.de/t/p/original/a.jpg",
            "https://image.tmdb.org:8096/t/p/original/a.jpg",
            "https://jelly.example.de/https://image.tmdb.org/t/p/original/a.jpg",
            "https://image.tmdb.org/t/p/original/../a.jpg", "file:///tmp/a.jpg", "",
        ] {
            XCTAssertNil(DiscordDisplay.publicCover(hidden), hidden)
            XCTAssertEqual(try image(hidden), DiscordDisplay.symbolText, hidden)
        }
    }

    func testTitlePictureAndButtonLeadToTheWebsiteAndLinesFit() {
        let sent = DiscordDisplay(title: "M", subline: String(repeating: "b", count: 300)).asWordsBook
        XCTAssertEqual(sent["details_url"] as? String, DiscordDisplay.website)
        XCTAssertEqual((sent["assets"] as? [String: Any])?["large_url"] as? String, DiscordDisplay.website)
        XCTAssertEqual((sent["buttons"] as? [[String: String]])?.first?["url"], DiscordDisplay.website)
        XCTAssertEqual(sent["details"] as? String, "M\u{200B}")
        XCTAssertEqual((sent["state"] as? String)?.utf16.count, 128)
        XCTAssertEqual(DiscordDisplay.line(String(repeating: "a", count: 128)).count, 128)
        XCTAssertNotEqual(DiscordDisplay(title: "F"), DiscordDisplay(title: "F", cover: "x"), "a cover that comes later is sent")
    }
}

private struct FakeDiscord {
    private let door: Int32
    private let path: String

    init(_ folder: String) throws {
        path = "\(folder)/discord-ipc-0"
        door = socket(AF_UNIX, SOCK_STREAM, 0)
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: Array(path.utf8)) }
        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(door, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        guard bound == 0, listen(door, 1) == 0 else { throw POSIXError(.EADDRINUSE) }
    }

    func take() -> Int32 { accept(door, nil, nil) }

    func quit() { close(door); unlink(path) }

    static func frame(_ wire: Int32) throws -> (UInt32, [String: Any]) {
        let head = try read(wire, 8)
        let number = { (at: Int) in (0..<4).reduce(UInt32(0)) { $0 | UInt32(head[at + $1]) << (8 * UInt32($1)) } }
        let body = try read(wire, Int(number(4)))
        return (number(0), try JSONSerialization.jsonObject(with: Data(body)) as? [String: Any] ?? [:])
    }

    private static func read(_ wire: Int32, _ count: Int) throws -> [UInt8] {
        var all: [UInt8] = []
        while all.count < count {
            var part = [UInt8](repeating: 0, count: count - all.count)
            let n = Darwin.read(wire, &part, part.count)
            guard n > 0 else { throw POSIXError(.ECONNRESET) }
            all += part[..<n]
        }
        return all
    }
}
#endif
