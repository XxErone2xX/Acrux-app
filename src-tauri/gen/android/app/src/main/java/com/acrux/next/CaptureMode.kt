package com.acrux.next

/** Keep permission for the session, but only attach a frame sink when needed. */
internal enum class CaptureMode(val frames: Boolean, val running: Boolean, val message: String) {
    READY(false, false, "화면 캡처 대기 중"),
    WAITING(false, true, "Roblox 화면 대기 중"),
    ACTIVE(true, true, "Roblox 화면 캡처 중"),
    STICK(true, false, "조이스틱 위치 확인 중");

    companion object {
        fun select(gameVisible: Boolean, running: Boolean, stick: Boolean): CaptureMode = when {
            !gameVisible -> if (running) WAITING else READY
            running -> ACTIVE
            stick -> STICK
            else -> READY
        }
    }
}
