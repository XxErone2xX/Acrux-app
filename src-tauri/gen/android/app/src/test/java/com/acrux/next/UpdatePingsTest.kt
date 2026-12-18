package com.acrux.next

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdatePingsTest {
    private val sha = "a".repeat(40)

    @Test fun oldAndInvalidMarkersAreIgnored() {
        val pings = UpdatePings(42)
        for (marker in listOf("", "41 $sha", "42 $sha", "99 abc", "99 $sha extra", "9999999999 $sha")) {
            assertFalse(pings.accept(marker))
        }
        assertFalse(pings.pending)
        assertTrue(pings.accept("43 $sha\n"))
    }

    @Test fun noticeSurvivesUntilRobloxIsVisibleAndIsDeliveredOnlyOnce() {
        val pings = UpdatePings(42)
        assertTrue(pings.accept("43 $sha"))
        assertFalse(pings.accept("43 $sha"))
        assertTrue(pings.pending)
        pings.shown()
        assertFalse(pings.accept("43 $sha"))
        assertFalse(pings.pending)
        assertTrue(pings.accept("44 $sha"))
        assertTrue(pings.pending)
    }
}
