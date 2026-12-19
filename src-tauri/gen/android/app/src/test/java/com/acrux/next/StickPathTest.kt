package com.acrux.next

import org.junit.Assert.*
import org.junit.Test

class StickPathTest {
    @Test fun allFourDirectionsHoldFor800msWithinTheCalibratedRange() {
        for ((x, y) in listOf(100 to 0, 0 to 100, 100 to 200, 200 to 100)) {
            val legs = stickPath(100, 100, x, y, 800, false)
            assertEquals(StickLeg(x, y, 90), legs.first())
            assertEquals(800L, legs.sumOf { it.ms })
            for ((a, b) in legs.zipWithNext()) {
                assertTrue(a.x != b.x || a.y != b.y)
                assertTrue(b.x in 0..200 && b.y in 0..200 && b.ms in 1L..120L)
                assertTrue(kotlin.math.abs(b.x - x) + kotlin.math.abs(b.y - y) == 0 ||
                    kotlin.math.abs(b.x - x) + kotlin.math.abs(b.y - y) == 1)
            }
        }
    }

    @Test fun jumpAndShortStepsStopAtTheirOwnDuration() {
        val jump = stickPath(40, 60, 40, 4, 600, true)
        assertEquals(150L, jump.first().ms)
        assertEquals(600L, jump.sumOf { it.ms })
        assertEquals(listOf(StickLeg(32, 0, 80)), stickPath(32, 50, 32, 0, 80, false))
        assertTrue(stickPath(0, 0, 0, 0, 500, false).isEmpty())
        assertTrue(stickPath(50, 0, -1, 0, 500, false).isEmpty())
    }
}
