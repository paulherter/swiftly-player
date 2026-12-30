package de.paulherter.swiftly.design.parts

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rules of the support parts that can be counted: the wheel under the finger, the arc of the thank-you, the fan. */
class SupportPartsTest {
    @Test fun aFingerPullsAgainstABandBeyondTheEnds() {
        assertEquals(2f, SwiftlyLookWheelState.rubber(2f, 5), 0f)
        assertEquals(-0.35f, SwiftlyLookWheelState.rubber(-1f, 5), 0.001f)
        assertEquals(5.35f, SwiftlyLookWheelState.rubber(6f, 5), 0.001f)
    }

    @Test fun aThrowGoesTwoIconsAtMostAndStaysOnTheWheel() {
        assertEquals(1, SwiftlyLookWheelState.landing(1.3f, 0f, 5))
        assertEquals(3, SwiftlyLookWheelState.landing(1f, 100f, 5))
        assertEquals(5, SwiftlyLookWheelState.landing(4.6f, 100f, 5))
        assertEquals(0, SwiftlyLookWheelState.landing(-0.3f, -100f, 5))
    }

    // The ticket of the thank-you page: the design's moments, as `PartsSupportTests` reads them on Apple.
    @Test fun theTicketComesFromBelowWithItsBackAndEndsFacingUs() {
        val start = SwiftlyTicketPose(0.0, 500.0)
        assertTrue(start.lift > 500)
        assertTrue(!start.showsFront)
        val end = SwiftlyTicketPose(SwiftlyTicketTime.rest, 500.0, sways = false)
        assertTrue(end.showsFront)
        assertEquals(0.0, end.y, 0.01)
        assertEquals(-3.5, end.z, 0.01)
    }

    @Test fun theStubHangsUntilItIsTornAndIsGoneAfterASecond() {
        assertEquals(0.0, SwiftlyTicketPose(1.4, 500.0).stubY, 0.0)
        assertTrue(SwiftlyTicketPose(1.75, 500.0).stubTurn < 0)
        assertTrue(!SwiftlyTicketPose(2.7, 500.0).stubGone)
        assertTrue(SwiftlyTicketPose(2.9, 500.0).stubGone)
        assertEquals(0.0, SwiftlyTicketPose(2.2, 500.0).sticker, 0.0)
        assertEquals(1.0, SwiftlyTicketPose(2.5, 500.0).sticker, 0.0)
    }

    @Test fun theColourChangesWhileTheTicketStandsOnItsEdge() {
        val rest = SwiftlyTicketTime.rest
        assertTrue(SwiftlyTicketPose(rest, 500.0, turn = 0.2, sways = false).showsFront)
        assertTrue(!SwiftlyTicketPose(rest, 500.0, turn = 0.5, sways = false).showsFront)
        assertTrue(SwiftlyTicketPose(rest, 500.0, turn = 0.8, sways = false).showsFront)
    }

    @Test fun oneTurnAfterTheOtherAndNoneBeforeItStands() {
        val state = SwiftlyTicketState(2)
        state.step(1.0); state.turn(1.0)
        assertEquals(2, state.look)
        state.step(3.0); state.ready = true
        state.turn(1.0); state.turn(1.0)
        assertEquals(3, state.look)
        assertEquals(2, state.shownLook)
        state.step(4.0)
        assertEquals(3, state.shownLook)
        state.turn(-1.0)
        assertEquals(4, state.look)
    }

    @Test fun aLongNameStandsInTwoEvenLines() {
        assertEquals(null, SwiftlyTicket.halves("Mara"))
        assertEquals("Anna Maria" to "Schmidt", SwiftlyTicket.halves("Anna Maria Schmidt"))
        // Two cuts just as even: the first one, as on Apple devices.
        assertEquals("Maximilian" to "von Hohenstein", SwiftlyTicket.halves("Maximilian von Hohenstein"))
    }

    @Test fun theOutlinesAreComplete() {
        for (data in listOf(SwiftlyTicketOutlines.play, SwiftlyTicketOutlines.player, SwiftlyTicketOutlines.music)) {
            val parts = swiftlyOutlineParts(data)
            assertEquals(parts.count { it.first == 'M' }, parts.count { it.first == 'Z' })
            for ((command, n) in parts) assertEquals(mapOf('M' to 2, 'L' to 2, 'Q' to 4, 'C' to 6, 'Z' to 0)[command], n.size)
        }
    }

    @Test fun theFanIsAMirrorAroundTheAppIcon() {
        for (place in SwiftlyIconFanPlace.entries) for (dealt in listOf(false, true)) {
            val poses = SwiftlyIconFanMetric.poses(place, dealt)
            assertEquals(5, poses.size)
            for (i in 0..1) {
                assertEquals(poses[i].x, -poses[4 - i].x, 0f)
                assertEquals(poses[i].turn, -poses[4 - i].turn, 0f)
            }
            assertEquals(0f, poses[2].turn, 0f)
        }
    }

    @Test fun onATelevisionThreePlansFillTheColumnAndTheFanIsAMirror() {
        with(SwiftlySupportTvMetric) {
            assertEquals(width, 3 * planWidth(3) + 2 * gap, 0f)
            assertEquals(width, 2 * planWidth(2) + gap, 0f)
            assertTrue(left + width <= 1920f - 80f)
            for (i in 1..2) assertEquals(fan(i).copy(second = -fan(i).second), fan(-i))
            assertEquals(0f, fan(0).second, 0f)
        }
    }

    @Test fun anUprightTabletShowsThePhonesPageAsASheetOfItsOwnSize() {
        with(SwiftlySupportPageMetric) {
            assertEquals(null, framed(412f, 915f))
            assertEquals(sheet, framed(800f, 1280f))
            assertEquals(window, framed(1280f, 800f))
            // Too narrow or too low for it: the full sheet from below.
            assertEquals(null, framed(600f, 960f))
            assertEquals(null, framed(850f, 560f))
        }
    }

    @Test fun theUprightSheetGrowsByWhatDoesNotFitAndStopsBeforeTheScreensEdge() {
        with(SwiftlySupportPageMetric) {
            assertEquals(788f, sheetHeight(0f, 0f, 1280f), 0f)
            assertEquals(838f, sheetHeight(0f, 50f, 1280f), 0f)
            // Fits now: it stays, and grows on from there.
            assertEquals(838f, sheetHeight(838f, 0f, 1280f), 0f)
            assertEquals(850f, sheetHeight(838f, 12f, 1280f), 0f)
            assertEquals(1200f, sheetHeight(838f, 900f, 1280f), 0f)
            // The lowest room for the sheet leaves nothing to grow into.
            assertEquals(788f, sheetHeight(0f, 50f, 868f), 0f)
        }
    }

    @Test fun aSheetIsNotToBeSeenBeforeItRises() {
        assertEquals(0f, SwiftlySheetPhysics.alpha(risen = false, reduce = false, fade = 1f), 0f)
        assertEquals(1f, SwiftlySheetPhysics.alpha(risen = true, reduce = false, fade = 1f), 0f)
        // Reduce Motion has no travel: its own fade shows and hides the card.
        assertEquals(0.4f, SwiftlySheetPhysics.alpha(risen = false, reduce = true, fade = 0.4f), 0f)
    }
}
