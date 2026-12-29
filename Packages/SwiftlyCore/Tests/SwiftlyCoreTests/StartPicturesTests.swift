import Foundation
import JellyfinKit
import Testing

@testable import SwiftlyCore

/// What the launch picker keeps of the Start page: no sign-in in it, and none to a server it does not belong to.
@Suite("Start pictures", .serialized)
@MainActor
struct StartPicturesTests {
    private let home = URL(string: "https://home.start.test/jf")!
    private let wall = FileManager.default.temporaryDirectory.appendingPathComponent("swiftly-start-wall.png")

    private func session(_ name: String = "anna") -> JellyfinKit.Session {
        JellyfinKit.Session(accessToken: "made-up", userID: "id-\(name)", userName: name, serverURL: home)
    }

    /// Runs `body` on empty stores and leaves nothing behind.
    private func onDevice(_ body: (UserDefaults, StartPictures) throws -> Void) rethrows {
        let defaults = TestDefaults.make(for: StartPicturesTests.self)
        defer {
            TestDefaults.remove(for: StartPicturesTests.self)
            try? FileManager.default.removeItem(at: wall)
        }
        try body(defaults, StartPictures(defaults: defaults, wall: wall))
    }

    private func written(_ defaults: UserDefaults) -> String { String(describing: defaults.object(forKey: StartPictures.key)) }

    @Test(arguments: [
        (JellyfinKit.ServerKind.jellyfin, "ApiKey"), (JellyfinKit.ServerKind.emby, "api_key"),
        (JellyfinKit.ServerKind.plex, "X-Plex-Token"),
    ])
    func theSignInIsAddedOnlyForLoading(_ kind: JellyfinKit.ServerKind, _ name: String) throws {
        try onDevice { defaults, start in
            let shown = try #require(URL(string: "https://home.start.test/jf/Items/a/Images/Primary?tag=1&maxHeight=600&\(name)=made-up"))
            start.keep([shown], of: session())
            #expect(!written(defaults).contains("made-up"))
            #expect(!written(defaults).contains(name))
            #expect(start.owner == session().accountKey)
            // Under the name the picture memory has it, so what is on the device is found.
            #expect(start.addresses.map(\.absoluteString) == [ImageKey.of(shown)])
            #expect(start.loadAddresses(on: home, token: "made-up", kind: kind) == [shown])
        }
    }

    @Test(arguments: [
        "https://other.test/jf/Items/a/Images/Primary?tag=1", "http://home.start.test/jf/Items/a/Images/Primary?tag=1",
        "https://home.start.test:8443/jf/Items/a/Images/Primary?tag=1", "https://home.start.test/else/Items/a/Images/Primary?tag=1",
        "https://home.start.test.other.test/jf/a?tag=1", "https://home.start.test/JF/a?tag=1", "https://[fd00::1]/jf/a?tag=1",
    ])
    func noOtherServerGetsIt(_ address: String) throws {
        try onDevice { _, start in
            start.keep([try #require(URL(string: address))], of: session())
            #expect(start.loadAddresses(on: home, token: "made-up", kind: .jellyfin).map(\.absoluteString) == [address])
        }
    }

    /// Two machines, two ports, and the way over http.
    @Test(arguments: ["http://[fd00::2]:8096/a?tag=1", "http://[fd00::1]:8097/a?tag=1", "http://[fd00::1]/a?tag=1", "https://[fd00::1]:8096/a?tag=1"])
    func noOtherAddressOfTheSixthVersionGetsIt(_ address: String) throws {
        try onDevice { _, start in
            let server = try #require(URL(string: "http://[fd00::1]:8096"))
            start.keep([try #require(URL(string: address))], of: session())
            #expect(start.loadAddresses(on: server, token: "made-up", kind: .jellyfin).map(\.absoluteString) == [address])
        }
    }

    /// Upper and lower case of the scheme and the name mean nothing, those of the path do (`noOtherServerGetsIt`).
    @Test(arguments: [
        ("https://home.start.test/jf", "https://HOME.Start.test/jf/a?tag=1"), ("https://Home.Start.Test/jf", "https://home.start.test/jf/a?tag=1"),
        ("http://[fd00::1]:8096", "http://[fd00::1]:8096/a?tag=1"), ("http://[FD00::1]:8096", "http://[fd00::1]:8096/a?tag=1"),
    ])
    func theOwnServerGetsItHoweverItIsWritten(_ server: String, _ address: String) throws {
        try onDevice { _, start in
            start.keep([try #require(URL(string: address))], of: session())
            let load = start.loadAddresses(on: try #require(URL(string: server)), token: "made-up", kind: .jellyfin)
            #expect(load.map(\.absoluteString) == [address + "&ApiKey=made-up"])
        }
    }

    @Test func aNameAndPasswordInTheAddressStayOut() throws {
        try onDevice { defaults, start in
            let server = try #require(URL(string: "https://me:made-up@home.start.test"))
            let shown = try #require(URL(string: "https://me:made-up@home.start.test/a?tag=1&ApiKey=key-made-up"))
            start.keep([shown], of: session())
            #expect(!written(defaults).contains("made-up"))
            #expect(start.loadAddresses(on: server, token: "key-made-up", kind: .jellyfin) == [shown])
        }
    }

    @Test func aSignInUnderAnotherNameIsNotKept() throws {
        try onDevice { defaults, start in
            start.keep([try #require(URL(string: "https://home.start.test/jf/a?tag=1&X-Emby-Token=made-up"))], of: session())
            #expect(defaults.object(forKey: StartPictures.key) == nil)
        }
    }

    @Test func nobodySignedInKeepsNothing() throws {
        try onDevice { defaults, start in
            start.keep([try #require(URL(string: "https://home.start.test/jf/a?tag=1"))], of: nil)
            #expect(defaults.object(forKey: StartPictures.key) == nil)
        }
    }

    @Test func theListOfAnEarlierVersionGoesAndTheNewOneStays() throws {
        try onDevice { defaults, start in
            defaults.set(["https://home.start.test/jf/a?tag=1&ApiKey=made-up"], forKey: StartPictures.key)
            start.keepWall(Data("wall".utf8), seen: StartPictures.forgotten)
            #expect(start.addresses.isEmpty)
            start.removeOld()
            #expect(defaults.object(forKey: StartPictures.key) == nil)
            #expect(start.wall == nil, "it may be of an account that signed out under that version")

            start.keep([try #require(URL(string: "https://home.start.test/jf/a?tag=1"))], of: session())
            start.keepWall(Data("wall".utf8), seen: StartPictures.forgotten)
            start.removeOld()
            #expect(start.addresses.count == 1)
            #expect(start.wall != nil)
        }
    }

    @Test func aWallBegunBeforeTheSignOutIsNotStored() {
        onDevice { _, start in
            let seen = StartPictures.forgotten
            start.forget(signedIn: [])
            start.keepWall(Data("wall".utf8), seen: seen)
            #expect(start.wall == nil)
        }
    }
}
