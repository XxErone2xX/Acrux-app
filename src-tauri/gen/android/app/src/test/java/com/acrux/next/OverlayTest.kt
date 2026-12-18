package com.acrux.next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OverlayTest {
    @Test fun panelAvoidsAllGesturePointsOrRefusesToTap() {
        val top = listOf(10 to 12, 310 to 8)
        assertEquals(232 to 112, Overlay.freeCorner(320, 180, 80, 60, 8, top))
        assertNull(Overlay.freeCorner(320, 180, 80, 60, 8, top + listOf(10 to 160, 300 to 160)))
        assertNull(Overlay.freeCorner(80, 40, 80, 60, 8, top))
    }
}
