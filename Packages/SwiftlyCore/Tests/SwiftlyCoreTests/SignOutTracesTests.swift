import Foundation
import JellyfinKit
import Testing

@testable import SwiftlyCore

/// What a sign-out clears on this device and what stays. Two people on one server, a third on another; the Keychain lives in memory.
@Suite("Sign-out traces", .serialized)
@MainActor
struct SignOutTracesTests {
    private let service = "swiftly.signout"
    private let home = URL(string: "https://home.signout.test")!
    private let away = URL(string: "https://away.signout.test")!
    private var anna: JellyfinKit.Session { session("Anna", home) }
    private var ben: JellyfinKit.Session { session("ben", home) }
    private var cleo: JellyfinKit.Session { session("cleo", away) }

    private func session(_ name: String, _ server: URL) -> JellyfinKit.Session {
        JellyfinKit.Session(accessToken: "made-up", userID: "id-\(name)", userName: name, serverURL: server)
    }

    private final class Jar: SeerrCookieJar, @unchecked Sendable {
        var forgotten: [String] = []
        func sessionCookie(address: String) -> String? { nil }
        func forget(address: String) { forgotten.append(address) }
    }

    /// The device: its stores filled for all three, and what the app hands in.
    private final class Device {
        let defaults: UserDefaults
        let gate = SecretGate(memoryOnly: true)
        let secrets: KeychainSecretStore
        let protected: ProtectedSettings
        let jar = Jar()
        var staying: SignOutTraces.Staying?
        var headersWritable = true
        static let wall = FileManager.default.temporaryDirectory.appendingPathComponent("swiftly-signout-wall.png")
        var pictures: [(URL, [URL])] = []
        let service: String

        init(_ service: String, _ all: [JellyfinKit.Session]) throws {
            self.service = service
            defaults = TestDefaults.make(for: SignOutTracesTests.self)
            secrets = KeychainSecretStore(service: service, dataProtection: false, gate: gate)
            protected = ProtectedSettings(defaults: defaults, service: service, dataProtection: false, gate: gate)
            staying = .init(accounts: all, refused: [])
            for one in all {
                let (server, user) = (one.serverIdentity, one.userName)
                let access = SeerrAccess(address: URL(string: "https://seerr-\(user.lowercased()).test")!, cookie: "connect.sid=made-up")
                try secrets.set(name: seerrSessionSlot(server: server, user: user), value: String(decoding: JSONEncoder().encode(access), as: UTF8.self))
                try secrets.set(name: seerrPasswordSlot(server: server, user: user), value: "made-up")
                defaults.set(1.0, forKey: seerrSessionTimeSlot(server: server, user: user))
                defaults.set(true, forKey: "seerrOwnAccount|\(server)|\(user.lowercased())")
                defaults.set("auto", forKey: "seerrModus" + one.serverSuffix)
                defaults.set(["a"], forKey: "startReihenfolge" + one.serverSuffix)
                protected.set(Data(#"{"address":"https://seerr.test"}"#.utf8), "seerrServer" + one.serverSuffix)
                OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "made-up")], for: one.serverURL)
            }
            try secrets.set(name: "konten", value: "the accounts")
        }

        @MainActor var start: StartPictures { StartPictures(defaults: defaults, wall: Self.wall) }

        /// A launch of the app: nothing but the stores is carried over.
        @MainActor func traces() -> SignOutTraces {
            SignOutTraces(
                defaults: defaults, secrets: secrets, names: KeychainSeerrNames(service: service, dataProtection: false, gate: gate),
                protected: protected, cookies: jar, start: start, staying: { self.staying },
                forgetHeaders: { server, others in
                    guard self.headersWritable else { return false }
                    OwnHeaders.forget(server, others: others)
                    return true
                },
                forgetPictures: { self.pictures.append(($0, $1)) })
        }

        /// Every name something is kept under.
        var left: Set<String> {
            var query = secrets.query("")
            query[kSecAttrAccount as String] = nil
            return Set((gate.names(query) ?? []) + defaults.dictionaryRepresentation().keys.filter { $0.contains("signout.test") })
        }
        func headers(_ server: URL) -> Bool { !OwnHeaders.registered(for: server).isEmpty }

        deinit {
            for server in ["https://home.signout.test", "https://away.signout.test"] { OwnHeaders.setDown([], for: URL(string: server)!) }
            TestDefaults.remove(for: SignOutTracesTests.self)
            try? FileManager.default.removeItem(at: Self.wall)
        }
    }

    private func slots(_ one: JellyfinKit.Session) -> Set<String> {
        [seerrSessionSlot(server: one.serverIdentity, user: one.userName), seerrPasswordSlot(server: one.serverIdentity, user: one.userName),
         seerrSessionTimeSlot(server: one.serverIdentity, user: one.userName),
         "seerrOwnAccount|\(one.serverIdentity)|\(one.userName.lowercased())"]
    }

    @Test func oneOfTwoTakesOnlyTheirOwnSession() throws {
        let device = try Device(service, [anna, ben, cleo])
        let before = device.left
        let traces = device.traces()
        traces.clearSeerr(LeavingAccount(anna), last: false)
        #expect(before.subtracting(device.left) == slots(anna))
        #expect(device.jar.forgotten == ["https://seerr-anna.test"])
        #expect(device.headers(home))
        #expect(device.pictures.isEmpty)
    }

    @Test func theLastOneTakesTheServerAndNoOtherOne() throws {
        let device = try Device(service, [anna, ben, cleo])
        // Ben is no account any more, and Ben's entries are there.
        device.staying = .init(accounts: [cleo], refused: [])
        let leaving = LeavingAccount(anna)
        // A copy put aside for a profile, and the address written another way.
        device.protected.set(Data("{}".utf8), "seerrServerParked|https://Home.signout.test/|somebody")
        try device.secrets.set(name: "seerr|" + anna.serverIdentity, value: "old")
        let before = device.left
        let traces = device.traces()
        traces.begin(leaving)
        traces.clearSeerr(leaving, last: true)
        #expect(device.headers(home), "the sign-out at the server still needs them")
        #expect(before.subtracting(device.left) == slots(anna).union(slots(ben)).union([
            "seerrModus" + anna.serverSuffix, "seerrServer" + anna.serverSuffix, "seerrServerParked|https://Home.signout.test/|somebody",
            "seerr|" + anna.serverIdentity,
        ]))
        traces.finish(leaving, headersSeen: OwnHeaders.changes)
        #expect(!device.headers(home))
        #expect(device.headers(away))
        #expect(device.pictures.map(\.0) == [home])
        #expect(device.pictures.first?.1 == [away])
        #expect(slots(cleo).isSubset(of: device.left))
        #expect(device.protected.data("seerrServer" + cleo.serverSuffix) != nil)
        #expect(device.left.contains("startReihenfolge" + anna.serverSuffix), "a setting is none of Seerr's")
        #expect(try device.secrets.get(name: "konten") == "the accounts")
        #expect(device.traces().unfinished.isEmpty)
    }

    /// Both sides have the same change time. Who lost the Seerr settings with the sign-out is noted, so the sync brings them back.
    @Test func whoLostTheSeerrSettingsIsNoted() throws {
        let device = try Device(service, [anna, ben, cleo])
        for one in [anna, ben, cleo] { device.defaults.set(5000.0, forKey: SignOutTraces.serverTimeKey(one.accountKey)) }
        func times() -> [Double] { [anna, ben, cleo].map { device.defaults.double(forKey: SignOutTraces.serverTimeKey($0.accountKey)) } }
        let traces = device.traces()
        traces.clearSeerr(LeavingAccount(ben), last: false)
        #expect(times() == [5000, 5000, 5000], "the server's settings are still here")
        device.protected.set(Data("{}".utf8), "seerrServerParked" + ben.serverSuffix + "|" + ben.accountKey)
        // The second time at the server's answer.
        for _ in 0..<2 { traces.clearSeerr(LeavingAccount(anna), last: true) }
        #expect(times() == [-5000, -5000, 5000])
    }

    @Test func anAppThatEndsBeforeTheAnswerFinishesAtTheNextLaunch() throws {
        let device = try Device(service, [anna, cleo])
        device.staying = .init(accounts: [cleo], refused: [])
        let leaving = LeavingAccount(anna)
        device.traces().begin(leaving)
        // What is noted until then holds no secret.
        let noted = String(decoding: try #require(device.defaults.data(forKey: SignOutTraces.unfinishedKey)), as: UTF8.self)
        #expect(!noted.contains("made-up"))

        // The accounts cannot be read yet, then the headers cannot be written: it stays noted.
        device.staying = nil
        device.traces().finishAll()
        #expect(device.headers(home))
        device.staying = .init(accounts: [cleo], refused: [])
        device.headersWritable = false
        device.traces().finishAll()
        #expect(device.traces().unfinished == [leaving.key: leaving])
        device.headersWritable = true
        device.traces().finishAll()
        #expect(!device.headers(home))
        #expect(device.headers(away))
        #expect(device.traces().unfinished.isEmpty)
    }

    /// Without a word from the server: `finish` comes later, or never.
    @Test func thePicturesOfStartGoAtOnce() throws {
        let device = try Device(service, [anna, ben])
        let picture = URL(string: "https://home.signout.test/Items/a/Images/Primary?tag=1&ApiKey=made-up")!
        device.start.keep([picture], of: anna)
        device.start.keepWall(Data("wall".utf8), seen: StartPictures.forgotten)
        // Ben goes: the pictures are Anna's, only the wall may show his.
        device.traces().clearStart(signedIn: [anna])
        #expect(device.start.owner == anna.accountKey)
        #expect(device.start.wall == nil)
        device.start.keepWall(Data("wall".utf8), seen: StartPictures.forgotten)
        device.traces().clearStart(signedIn: [ben])
        #expect(device.defaults.object(forKey: StartPictures.key) == nil)
        #expect(device.start.wall == nil)
    }

    @Test func whoSignsInMeanwhileKeepsEverything() throws {
        let device = try Device(service, [anna, cleo])
        let leaving = LeavingAccount(anna)
        // Signed in again before the answer came.
        device.traces().begin(leaving)
        device.staying = .init(accounts: [ben, cleo], refused: [])
        let before = device.left
        device.traces().finish(leaving, headersSeen: OwnHeaders.changes)
        #expect(device.headers(home))
        #expect(device.left == before)
        #expect(device.pictures.isEmpty)
        #expect(device.traces().unfinished.isEmpty)

        // Still typing: the headers are set, the account is not there yet.
        device.traces().begin(leaving)
        device.staying = .init(accounts: [cleo], refused: [])
        let seen = OwnHeaders.changes
        OwnHeaders.setDown([OwnHeader(name: "X-Gate", value: "new")], for: home)
        device.traces().finish(leaving, headersSeen: seen)
        #expect(device.headers(home))
        #expect(device.traces().unfinished == [leaving.key: leaving], "the next launch decides")
    }

    @Test func aRefusedAccountThereStillNeedsTheHeaders() throws {
        let device = try Device(service, [anna, cleo])
        for address in ["https://Home.signout.test/", ""] {
            device.traces().begin(LeavingAccount(anna))
            device.staying = .init(accounts: [cleo], refused: [address])
            device.traces().finish(LeavingAccount(anna), headersSeen: OwnHeaders.changes)
            #expect(device.headers(home), "refused at \(address)")
        }
    }
}
