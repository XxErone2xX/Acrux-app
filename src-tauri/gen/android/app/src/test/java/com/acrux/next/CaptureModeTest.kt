package com.acrux.next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CaptureModeTest {
    @Test fun routeSamplingRequiresAVisibleGameAndAnActiveRequest() {
        assertEquals(CaptureMode.ROUTE, CaptureMode.select(true, true, false, route = true))
        assertFalse(CaptureMode.ROUTE.frames)
        assertEquals(CaptureMode.GUIDE, CaptureMode.select(true, true, false, route = true, guide = true))
        assertTrue(CaptureMode.GUIDE.frames)
        assertEquals(CaptureMode.WAITING, CaptureMode.select(false, true, false, true, true))
        assertEquals(CaptureMode.READY, CaptureMode.select(true, false, false, true, true))
    }

    @Test fun screenMustBeVisibleAndRequested() {
        for (visible in listOf(false, true)) for (running in listOf(false, true)) for (stick in listOf(false, true)) {
            val mode = CaptureMode.select(visible, running, stick)
            assertEquals(visible && (running || stick), mode.frames)
            assertEquals(running, mode.running)
        }
    }

    @Test fun leavingRobloxSuspendsFramesButKeepsStopAvailable() {
        val waiting = CaptureMode.select(false, true, false)
        assertEquals(CaptureMode.WAITING, waiting)
        assertTrue(waiting.running)
        assertFalse(waiting.frames)
        assertEquals(CaptureMode.ACTIVE, CaptureMode.select(true, true, false))
        assertEquals(CaptureMode.READY, CaptureMode.select(true, false, false))
    }

    @Test fun stickDetectionOnlyWakesTheReaderForItsOwnRequest() {
        assertEquals(CaptureMode.STICK, CaptureMode.select(true, false, true))
        assertEquals(CaptureMode.READY, CaptureMode.select(false, false, true))
        assertEquals(CaptureMode.ACTIVE, CaptureMode.select(true, true, true))
    }
}
