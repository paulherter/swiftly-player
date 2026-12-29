import Testing
@testable import SwiftlyDesign

@Suite("Support parts")
struct PartsSupportTests {
    @Test("The wheel lands on an icon, two further at most, never beyond the ends")
    func landing() {
        #expect(SwiftlyLookWheelState.landing(4.3, velocity: 0, last: 8) == 4)
        #expect(SwiftlyLookWheelState.landing(4.3, velocity: 40, last: 8) == 6)
        #expect(SwiftlyLookWheelState.landing(4.3, velocity: -40, last: 8) == 2)
        #expect(SwiftlyLookWheelState.landing(8.2, velocity: 9, last: 8) == 8)
        #expect(SwiftlyLookWheelState.landing(-0.3, velocity: -9, last: 8) == 0)
    }

    @Test("Beyond the ends the finger pulls against a band")
    func rubber() {
        #expect(SwiftlyLookWheelState.rubber(3.5, last: 8) == 3.5)
        #expect(SwiftlyLookWheelState.rubber(-1, last: 8) == -0.35)
        #expect(abs(SwiftlyLookWheelState.rubber(9, last: 8) - 8.35) < 0.0001)
    }

    @Test("The middle icon stands whole and straight, the sides mirror each other")
    func poses() {
        let middle = SwiftlyWheelPose(distance: 0, spread: 1)
        #expect(middle.x == 0 && middle.turn == 0 && middle.scale == 1 && middle.opacity == 1 && middle.light == 1)
        for d in [0.4, 1, 2.5] {
            let left = SwiftlyWheelPose(distance: -d, spread: 1), right = SwiftlyWheelPose(distance: d, spread: 1)
            #expect(left.x == -right.x && left.turn == -right.turn && left.scale == right.scale && left.opacity == right.opacity)
        }
        #expect(SwiftlyWheelPose(distance: 4, spread: 1).opacity == 0)
    }

    @Test("The ticket flies in from below, loses its stub, gets its sticker and rests on its front")
    func ticket() {
        let room = 582.0
        func pose(_ t: Double) -> SwiftlyTicketPose { SwiftlyTicketPose(at: t, room: room, sways: false) }
        #expect(pose(0).lift > room && !pose(0).showsFront)
        let whole = pose(1.4)
        #expect(whole.showsFront && whole.stubY == 0 && !whole.stubGone && whole.sticker == 0)
        #expect(pose(1.7).stubTurn < 0 && pose(1.7).sticker == 0)
        #expect(pose(2.9).stubGone && pose(2.9).sticker == 1)
        let end = pose(SwiftlyTicketTime.rest)
        #expect(abs(end.y) < 0.01 && abs(end.x) < 0.01 && abs(end.z + 3.5) < 0.01 && abs(end.scale - 1.12) < 0.001)
        #expect(abs(end.stickerTurn - 14) < 0.01 && abs(end.stickerScale - 1) < 0.01)
    }

    @Test("A turn shows the back in its middle and ends as it began", arguments: [1.0, -1])
    func ticketTurn(way: Double) {
        func pose(_ share: Double) -> SwiftlyTicketPose { SwiftlyTicketPose(at: 9, room: 582, turn: share, way: way, sways: false) }
        #expect(pose(0.1).showsFront && !pose(0.5).showsFront && pose(0.9).showsFront)
        #expect(abs(pose(1).y - way * 360) < 0.01)
    }

    @Test("At rest and straight the projection only scales about the middle")
    func ticketProjection() {
        var pose = SwiftlyTicketPose(at: 9, room: 582, sways: false)
        pose.x = 0; pose.y = 0; pose.z = 0; pose.lift = 0; pose.scale = 1.5
        let m = pose.projection(unit: 2, drawn: 3)
        // Corner (0, 0) of a ticket drawn at 3 and shown at 1.5 * 2: it stays where it is.
        #expect(abs(m.m11 - 1) < 1e-9 && abs(m.m22 - 1) < 1e-9 && abs(m.m31) < 1e-9 && abs(m.m32) < 1e-9 && abs(m.m33 - 1) < 1e-9)
    }

    @Test("A long name breaks into its two most even lines")
    func ticketName() {
        #expect(SwiftlyTicket.lines("Paul") == [["Paul"]])
        #expect(SwiftlyTicket.lines("Anna Maria von Hohenstein")[1] == ["Anna Maria", "von Hohenstein"])
    }

    @Test("The fan is mirrored and its middle stands straight in both places")
    func fan() {
        for place in [SwiftlyIconFanPlace.edge, .centred] {
            let poses = SwiftlyIconFanMetric.poses(place, dealt: true, open: false)
            #expect(poses.count == 5 && poses[2] == SwiftlyFanPose())
            #expect(poses[0].x == -poses[4].x && poses[1].turn == -poses[3].turn)
        }
    }

    @Test("The window needs its own room and a little around it")
    func window() {
        #expect(!SwiftlySupportPageMetric.isWindow(in: .init(width: 402, height: 874)))
        #expect(!SwiftlySupportPageMetric.isWindow(in: .init(width: 834, height: 1210)))
        #expect(SwiftlySupportPageMetric.isWindow(in: .init(width: 1210, height: 834)))
    }
}
