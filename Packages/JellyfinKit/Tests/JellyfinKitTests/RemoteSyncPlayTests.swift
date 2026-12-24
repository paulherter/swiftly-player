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
}
