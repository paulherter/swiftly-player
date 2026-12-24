package de.paulherter.swiftly

import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.FloatSpringSpec
import androidx.compose.animation.core.SpringSpec
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.shared.Motion
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The app's motion names point at the same roles as `Theme.*` and `Motion.*` on the iPhone, and nothing swings past its target. */
class MotionRolesTest {
    private fun role(role: SwiftlyMotion.Role): FiniteAnimationSpec<Float> = SwiftlyMotion.spec(role)

    @Test fun everyNameIsItsRole() {
        assertEquals(role(SwiftlyMotion.Role.Standard), Motion.reveal<Float>())
        assertEquals(role(SwiftlyMotion.Role.Standard), Motion.change<Float>())
        assertEquals(role(SwiftlyMotion.Role.Leap), Motion.leap<Float>())
        assertEquals(role(SwiftlyMotion.Role.Toggle), Motion.toggle<Float>())
        assertEquals(role(SwiftlyMotion.Role.Select), Motion.select<Float>())
        assertEquals(role(SwiftlyMotion.Role.Emphasized), Motion.sheet<Float>())
        assertEquals(role(SwiftlyMotion.Role.Press), Motion.release<Float>())
        assertEquals(SwiftlyMotion.reducedFade<Float>(), Motion.fadeReduced<Float>())
    }

    @Test fun nothingOvershoots() {
        listOf(Motion.reveal<Float>(), Motion.leap(), Motion.toggle(), Motion.select(), Motion.sheet(), Motion.change(), Motion.release(), Motion.sectionSwitch())
            .forEach { assertEquals(1f, (it as SpringSpec<Float>).dampingRatio, 0f) }
    }

    /** Half a percent of travel is less than a Compose spring's usual rest distance (0.01), so the switch carries its own. */
    @Test fun theSectionSwitchReallyMoves() {
        val spec = Motion.sectionSwitch() as SpringSpec<Float>
        assertTrue(1f - Motion.SectionMetric > 10 * (spec.visibilityThreshold ?: 1f))
        assertTrue(FloatSpringSpec(spec.dampingRatio, spec.stiffness, spec.visibilityThreshold ?: 1f)
            .getDurationNanos(Motion.SectionMetric, 1f, 0f) > 100_000_000L)
    }
}
