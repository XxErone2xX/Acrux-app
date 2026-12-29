package com.acrux.next

/** Keep permission for the session, but only attach a frame sink when needed. */
internal enum class CaptureMode(val frames: Boolean, val running: Boolean, val message: String) {
    READY(false, false, "화면 캡처 대기 중"),
    WAITING(false, true, "Roblox 화면 대기 중"),
    ROUTE(false, true, "스폰 기준 타일 이동 · 화면 캡처 대기"),
    GUIDE(true, true, "스폰 기준 타일 이동 · 화면 보정"),
    ACTIVE(true, true, "Roblox 화면 캡처 중"),
    STICK(true, false, "조이스틱 위치 확인 중");

    companion object {
        fun select(gameVisible: Boolean, running: Boolean, stick: Boolean, route: Boolean = false,
                   guide: Boolean = false): CaptureMode = when {
            !gameVisible -> if (running) WAITING else READY
            running && route && guide -> GUIDE
            running && route -> ROUTE
            running -> ACTIVE
            stick -> STICK
            else -> READY
        }
    }
}
