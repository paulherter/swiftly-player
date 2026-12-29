import Foundation
import Testing
@testable import JellyfinKit

@Suite("Single Jellyfin session socket")
struct RemoteSyncPlayTests {
    @Test("Unicast GroupJoined shares the control socket with Play and handoff, including after reconnect")
    func unicast() async throws {
        let base = try #require(URL(string: "https://example.invalid"))
        let remote = RemoteControl(base: base, token: "", devicesIdentifier: "one", credential: "")
        let events = await remote.syncPlayEvents()
        let (other, commands) = AsyncStream.makeStream(of: String.self)
        await remote.handoffHear { commands.yield($0) }
        await remote.playHear { commands.yield($0.itemID ?? "") }

        // Deliver once on the remote channel. No second socket or fixture broadcast.
        let joined = #"{"MessageType":"SyncPlayGroupUpdate","Data":{"Type":"GroupJoined","GroupId":"g1","Data":{"GroupId":"g1","GroupName":"Abend","Participants":["Anna","Paul"],"State":"Idle"}}}"#
        let play = #"{"MessageType":"SyncPlayCommand","Data":{"GroupId":"g1","Command":"Play","PositionTicks":0}}"#
        await remote.received(joined)
        await remote.received(#"{"MessageType":"Play","Data":{"ItemIds":["film"]}}"#)
        await remote.received(#"{"MessageType":"GeneralCommand","Data":{"Name":"DisplayMessage","Arguments":{"Header":"Swiftly-Uebernahme","Text":"TV"}}}"#)
        await remote.connectionLost()
        await remote.received(play)
        await remote.received(#"{"MessageType":"KeepAlive"}"#)
        await remote.finish()
        await remote.received(joined)
        commands.finish()

        var delivered = [RemoteControl.SyncPlayEvent]()
        for await event in events { delivered.append(event) }
        #expect(delivered == [.message(joined), .connectionLost, .connectionAgain, .message(play)])
        var orders = [String]()
        for await order in other { orders.append(order) }
        #expect(orders == ["film", "TV"])
    }

    @Test("Changes of the library and of the watched state reach their listener as sent, everything else does not")
    func libraryChanges() async throws {
        let base = try #require(URL(string: "https://example.invalid"))
        let remote = RemoteControl(base: base, token: "", devicesIdentifier: "one", credential: "")
        let (heard, wire) = AsyncStream.makeStream(of: String.self)
        await remote.libraryHear { wire.yield($0) }
        let watched = #"{"MessageType":"UserDataChanged","Data":{"UserId":"u1","UserDataList":[{"ItemId":"a","Played":false}]}}"#
        let added = #"{"MessageType":"LibraryChanged","Data":{"ItemsAdded":["b"],"ItemsUpdated":[],"ItemsRemoved":[]}}"#
        await remote.received(watched)
        await remote.received(#"{"MessageType":"KeepAlive"}"#)
        await remote.received(#"{"MessageType":"Play","Data":{"ItemIds":["film"]}}"#)
        await remote.received(added)
        wire.finish()
        var got = [String]()
        for await text in heard { got.append(text) }
        #expect(got == [watched, added])
    }

    @Test("A short drop asks for nothing, a long one asks once, sleep counts as an outage and a quiet connection does not")
    func missedChanges() async throws {
        let base = try #require(URL(string: "https://example.invalid"))
        let time = TestClocks()
        let remote = RemoteControl(base: base, token: "", devicesIdentifier: "one", credential: "") { time.now }
        let asked = TestCount()
        await remote.missedHear { asked.up() }
        let alive = #"{"MessageType":"KeepAlive"}"#
        // Without a start there is nothing to reconnect, so the loss returns at once.
        await remote.received(alive)
        await remote.connectionLost()
        time.pass(4.9)
        await remote.received(alive)
        #expect(asked.value == 0)
        await remote.connectionLost()
        time.pass(3)
        await remote.connectionLost()
        time.pass(2.1)
        await remote.received(alive)
        await remote.received(alive)
        #expect(asked.value == 1)
        // Asleep for an hour: only the wall clock went on, the loss is noticed after waking.
        time.pass(3600, asleep: true)
        await remote.connectionLost()
        time.pass(2)
        await remote.received(alive)
        #expect(asked.value == 2)
    }

    @Test("Our own keep-alives show that a quiet connection was alive, but not after a sleep")
    func quietLink() {
        var link = LinkAbsence()
        // Asked first, checked after: `#expect` cannot call what changes the value.
        let first = link.received(awake: 0, wall: 0, again: false)
        #expect(!first)
        for n in 1...20 { link.keptUp(wall: Double(n) * LinkAbsence.keepAlive) }
        link.lost(awake: 601)
        let quiet = link.received(awake: 603, wall: 603, again: true)
        #expect(!quiet)
        link.keptUp(wall: 4203)
        link.lost(awake: 604)
        let slept = link.received(awake: 606, wall: 4205, again: true)
        #expect(slept)
        var unknown = LinkAbsence()
        let never = unknown.received(awake: 0, wall: 0, again: true)
        #expect(never)
    }
}

private final class TestClocks: @unchecked Sendable {
    private let lock = NSLock()
    private var time = (awake: 100.0, wall: 1_000_000.0)
    var now: (awake: Double, wall: Double) { lock.withLock { time } }
    func pass(_ seconds: Double, asleep: Bool = false) {
        lock.withLock {
            time.wall += seconds
            if !asleep { time.awake += seconds }
        }
    }
}

private final class TestCount: @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0
    var value: Int { lock.withLock { count } }
    func up() { lock.withLock { count += 1 } }
}
