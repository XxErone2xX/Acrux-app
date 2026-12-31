package com.acrux.next

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OverlayTest {
    @Test fun guidesAndFailuresLeadToTheMatchingSettings() {
        assertEquals(0, Overlay.guideCategory("calibrated", "", ""))
        assertEquals(1, Overlay.guideCategory("movement", "stick_edge", ""))
        assertEquals(1, Overlay.guideCategory("movement", "jump_btn", ""))
        assertEquals(2, Overlay.guideCategory("movement", "reset_btn", ""))
        assertEquals(3, Overlay.guideCategory("movement", "", "sell"))
        assertEquals(4, Overlay.guideCategory("movement", "talk_btn", ""))
        assertEquals(4, Overlay.guideCategory("movement", "", ""))
        assertNull(Overlay.guideCategory("quiet", "", ""))
        assertEquals(0, Overlay.recoveryCategory("낚시 자동 보정을 먼저 실행하세요."))
        assertEquals(1, Overlay.recoveryCategory("조이스틱 가운데를 먼저 지정하세요."))
        assertEquals(2, Overlay.recoveryCategory("스폰 재설정용 메뉴 · 재설정 · 확인 위치를 지정하세요."))
        assertEquals(3, Overlay.recoveryCategory("물고기 판매 장소의 길을 먼저 기록하세요."))
        assertEquals(4, Overlay.recoveryCategory("판매 메뉴에서 판매 위치 6개를 먼저 지정하세요."))
        assertNull(Overlay.recoveryCategory("화면 캡처 꺼짐 · 앱에서 시작"))
    }

    @Test fun foldingKeepsRecordingAndSetupControlsAvailable() {
        for (folded in listOf(false, true)) {
            assertEquals(Overlay.PanelMode.RECORDING, Overlay.panelMode(folded, 3, true, true))
            assertEquals(Overlay.PanelMode.MENU, Overlay.panelMode(folded, 0, true, true))
            assertEquals(Overlay.PanelMode.GUIDE, Overlay.panelMode(folded, 0, false, true))
        }
        for (phase in 0..2) {
            assertEquals(Overlay.PanelMode.COMPACT, Overlay.panelMode(true, phase, false, false))
            assertEquals(Overlay.PanelMode.FULL, Overlay.panelMode(false, phase, false, false))
        }
    }

    @Test fun expandingOrDraggingNearAnEdgeKeepsThePanelReachable() {
        assertEquals(52, Overlay.clampPosition(214, 268, 320))
        assertEquals(12, Overlay.clampPosition(12, 200, 320))
        assertEquals(0, Overlay.clampPosition(-8, 200, 320))
        assertEquals(0, Overlay.clampPosition(100, 290, 240))
    }

    @Test fun panelAvoidsAllGesturePointsOrRefusesToTap() {
        val top = listOf(10 to 12, 310 to 8)
        assertEquals(232 to 112, Overlay.freeCorner(320, 180, 80, 60, 8, top))
        assertNull(Overlay.freeCorner(320, 180, 80, 60, 8, top + listOf(10 to 160, 300 to 160)))
        assertNull(Overlay.freeCorner(80, 40, 80, 60, 8, top))
    }
}
