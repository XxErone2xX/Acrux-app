package com.acrux.next

import org.junit.Assert.*
import org.junit.Test

class BiomeLogTest {
    private val a = "12-19 02:00:00.123 ! Joining game 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa' place 1"
    private val b = "12-19 02:00:05.456 ! Joining game 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb' place 1"
    private val rare = "12-19 02:00:03.456 [BloxstrapRPC] DREAMSPACE"
    private val left = "12-19 02:00:04.789 Client:Disconnect"

    @Test fun manualLaunchFiltersThePreviousGameWithoutLosingTheTailCursor() {
        val dump = BiomeLog("12-19 02:00:04.999")
        listOf(a, rare, left).forEach(dump::restore)
        assertTrue(dump.snapshot().isEmpty())
        assertFalse(dump.live(left))
        assertTrue(dump.live(b))
        val newSession = BiomeLog("12-19 02:00:04.999")
        listOf(a, rare, left, b).forEach(newSession::restore)
        assertEquals(listOf(b), newSession.snapshot())
    }

    @Test fun delayedDisconnectCannotStopALaterJoinOrReplayAnEmptySnapshot() {
        val launched = BiomeLog("12-19 02:00:04.999")
        assertFalse(launched.live(a))
        assertFalse(launched.live(left))
        assertTrue(launched.live(b))
        assertFalse(launched.live(left))
        assertTrue(launched.live("12-19 02:00:05.456 [BloxstrapRPC] AURORA"))
        assertTrue(launched.live("12-19 02:00:05.457 Client:Disconnect"))
        val restored = BiomeLog()
        restored.restore(b)
        assertFalse(restored.live(left))
        assertTrue(restored.live("12-19 02:00:05.457 Client:Disconnect"))
    }

    @Test fun launchesAtTheYearBoundaryAcceptOnlyTheNewSession() {
        val dump = BiomeLog("01-01 00:00:00.000")
        dump.restore(a)
        assertTrue(dump.snapshot().isEmpty())
        val newYear = BiomeLog("12-31 23:59:59.500")
        val next = b.replace("12-19", "01-01")
        newYear.restore(next)
        assertEquals(listOf(next), newYear.snapshot())
    }

    @Test fun lastJoinCannotInheritAnOlderServersBiome() {
        val dump = BiomeLog()
        listOf(a, rare, left, b).forEach(dump::restore)
        assertEquals(listOf(b), dump.snapshot())
        assertEquals("'12-19 02:00:05.456'", dump.start())
        assertFalse(dump.live(b))
        assertTrue(dump.live("12-19 02:00:05.457 [BloxstrapRPC] RAINY"))
    }

    @Test fun lateRpcCannotRestoreAnExitedSession() {
        val dump = BiomeLog()
        listOf(a, rare, left, "12-19 02:00:05.000 [BloxstrapRPC] WINDY").forEach(dump::restore)
        assertEquals(listOf(left), dump.snapshot())
    }

    @Test fun snapshotAndLiveStreamDoNotOverlap() {
        val dump = BiomeLog()
        listOf(a, rare).forEach(dump::restore)
        assertEquals(listOf(a, rare), dump.snapshot())
        assertFalse(dump.live("--------- beginning of main"))
        assertFalse(dump.live(rare))
        assertTrue(dump.live(left))
        assertTrue(dump.live(b))
    }
}
