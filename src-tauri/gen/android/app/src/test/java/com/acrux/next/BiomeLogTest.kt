package com.acrux.next

import org.junit.Assert.*
import org.junit.Test

class BiomeLogTest {
    private val a = "12-19 02:00:00.123 ! Joining game 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa' place 1"
    private val b = "12-19 02:00:05.456 ! Joining game 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb' place 1"
    private val rare = "12-19 02:00:03.456 [BloxstrapRPC] DREAMSPACE"
    private val left = "12-19 02:00:04.789 Client:Disconnect"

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
