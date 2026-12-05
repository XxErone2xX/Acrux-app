package com.acrux.next

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.graphics.Path
import android.os.Handler
import android.os.Looper
import android.view.accessibility.AccessibilityEvent

class TapService : AccessibilityService() {
    @Volatile var gameVisible = false
        private set
    @Volatile var foregroundPackage: String? = null
        private set
    @Volatile var gesturePending = false
        private set
    private val main = Handler(Looper.getMainLooper())
    private lateinit var overlay: Overlay
    lateinit var routes: RouteDriver
        private set
    private var serverMenuUntil = 0L

    private var requestedMenu = ""
    fun requestMenu(menu: String) {
        requestedMenu = menu
        getSharedPreferences("overlay", MODE_PRIVATE).edit().putBoolean("visible", true).apply()
        serverMenuUntil = android.os.SystemClock.elapsedRealtime() + 15000L
        updateWindow()
    }
    private var generation = 0
    private val update = object : Runnable {
        override fun run() {
            if (!Native.active()) { routes.stop(); Quiet.off(this@TapService) }
            else if (!Quiet.granted(this@TapService)) { Native.control(0); Native.platformLog(Quiet.NEED, 'y') }
            else Quiet.on(this@TapService)
            overlay.refresh()
            main.postDelayed(this, 500)
        }
    }

    override fun onServiceConnected() {
        routes = RouteDriver(this)
        overlay = Overlay(this)
        current = this
        Native.accessibility(true)
        updateWindow()
        main.post(update)
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) {
        if (event.eventType == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED
            || event.eventType == AccessibilityEvent.TYPE_WINDOWS_CHANGED) updateWindow()
    }

    @Suppress("DEPRECATION")
    private fun updateWindow(reset: Boolean = false) {
        if (!::overlay.isInitialized) return
        // Accessibility overlay windows can be active without replacing the game.
        val focusedApp = windows.firstOrNull {
            it.type == android.view.accessibility.AccessibilityWindowInfo.TYPE_APPLICATION && (it.isActive || it.isFocused)
        }
        val root = focusedApp?.root ?: rootInActiveWindow
        val foreground = try { root?.packageName?.toString() } finally { root?.recycle() }
        foregroundPackage = foreground
        gameVisible = foreground == GAME_PACKAGE
        Native.gameVisible(gameVisible)
        if (!gameVisible) Native.noTarget()
        overlay.update(gameVisible, foreground == packageName, reset)
        if (gameVisible && serverMenuUntil > android.os.SystemClock.elapsedRealtime()) {
            serverMenuUntil = 0L
            overlay.showRequestedMenu(requestedMenu)
        }
    }

    @android.annotation.TargetApi(34)
    @Suppress("DEPRECATION")
    fun sampleReportWindow(epoch: Long) {
        main.post {
            try {
                if (!BugReport.on || !gameVisible || current !== this || !Native.active()) {
                    BugReport.receive(null, epoch)
                    return@post
                }
                val target = windows.firstOrNull { w ->
                    if (w.type != android.view.accessibility.AccessibilityWindowInfo.TYPE_APPLICATION || !w.isActive) return@firstOrNull false
                    val root = w.root ?: return@firstOrNull false
                    try { root.packageName?.toString() == GAME_PACKAGE } finally { root.recycle() }
                }
                if (target == null) { BugReport.receive(null, epoch); return@post }
                takeScreenshotOfWindow(target.id, reportFrames, object : TakeScreenshotCallback {
                    override fun onSuccess(result: ScreenshotResult) {
                        val buffer = result.hardwareBuffer
                        try {
                            if (!BugReport.on || !gameVisible || BugReport.epoch != epoch) { BugReport.receive(null, epoch); return }
                            val hardware = android.graphics.Bitmap.wrapHardwareBuffer(buffer, result.colorSpace)
                            val copy = try { hardware?.copy(android.graphics.Bitmap.Config.ARGB_8888, false) } finally { hardware?.recycle() }
                            BugReport.receive(copy, epoch)
                        } catch (error: RuntimeException) { BugReport.receive(null, epoch) }
                        finally { buffer.close() }
                    }
                    override fun onFailure(errorCode: Int) { BugReport.receive(null, epoch) }
                })
            } catch (error: RuntimeException) { BugReport.receive(null, epoch) }
        }
    }

    fun input(packet: IntArray) {
        gesturePending = true
        main.post {
            if (!Quiet.granted(this)) {
                gesturePending=false;Native.control(0); Native.platformLog(Quiet.NEED,'y'); return@post
            }
            Quiet.on(this)
            generation = packet.last()
            if (!Native.inputCurrent(generation)) {
                finished()
                return@post
            }
            updateWindow()
            if (!gameVisible || current !== this) {
                gesturePending = false
                Native.noTarget()
                return@post
            }
            if (packet[0] == 5) {
                val value = String(CharArray(packet.size - 3) { packet[it + 2].toChar() })
                if (writeGameField(value, packet[1] != 0)) finished() else rejected()
                return@post
            }
            val coordinatesEnd = if (packet[0] == 4) 8 else packet.lastIndex
            if ((2 until coordinatesEnd step 2).any { packet[it] >= 0 && overlay.contains(packet[it].toFloat(), packet[it + 1].toFloat()) }) {
                rejected()
                return@post
            }
            val ms = packet[1].toLong()
            val x = packet[2].toFloat()
            val y = packet[3].toFloat()
            when (packet[0]) {
                0 -> send(listOf(stroke(x, y, x, y, ms)), ::finished)
                1 -> send(listOf(stroke(x, y, packet[4].toFloat(), packet[5].toFloat(), ms)), ::finished)
                2 -> send(listOf(
                    stroke(x, y, packet[4].toFloat(), packet[5].toFloat(), ms),
                    stroke(packet[6].toFloat(), packet[7].toFloat(), packet[8].toFloat(), packet[9].toFloat(), ms),
                ), ::finished)
                3 -> stick(packet, ms)
                4 -> routes.play(packet) { success -> if (success) finished() else rejected() }
                else -> rejected()
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun writeGameField(value: String, submit: Boolean): Boolean {
        val node = findFocus(android.view.accessibility.AccessibilityNodeInfo.FOCUS_INPUT) ?: return false
        try {
            if (!node.isEditable || node.packageName?.toString() != GAME_PACKAGE || !gameVisible) return false
            val args = android.os.Bundle().apply {
                putCharSequence(android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, value)
            }
            if (!node.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_SET_TEXT, args)) return false
            return !submit || android.os.Build.VERSION.SDK_INT >= 30
                && node.performAction(android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.id)
        } finally { node.recycle() }
    }

    fun debugVisible() = ::overlay.isInitialized && overlay.debugVisible()

    fun safePoint(x: Float, y: Float) = !overlay.contains(x, y)
    @Suppress("DEPRECATION")
    fun screen(): IntArray {
        val metrics = android.util.DisplayMetrics()
        getSystemService(android.view.WindowManager::class.java).defaultDisplay.getRealMetrics(metrics)
        return intArrayOf(metrics.widthPixels, metrics.heightPixels)
    }
    fun addPad(view: android.view.View, params: android.view.WindowManager.LayoutParams) = getSystemService(android.view.WindowManager::class.java).addView(view, params)
    fun removePad(view: android.view.View) {
        if (view.isAttachedToWindow) getSystemService(android.view.WindowManager::class.java).removeView(view)
    }

    private fun path(x: Float, y: Float, nextX: Float, nextY: Float) = Path().apply {
        moveTo(x, y)
        if (x != nextX || y != nextY) lineTo(nextX, nextY)
    }

    private fun stroke(x: Float, y: Float, nextX: Float, nextY: Float, duration: Long, hold: Boolean = false) =
        GestureDescription.StrokeDescription(path(x, y, nextX, nextY), 0L, duration, hold)

    private fun stick(packet: IntArray, ms: Long) {
        val x = packet[4].toFloat()
        val y = packet[5].toFloat()
        val jumping = packet[6] >= 0
        val first = minOf(ms, if (jumping) 150L else 90L)
        val start = stroke(packet[2].toFloat(), packet[3].toFloat(), x, y, first, first < ms)
        val strokes = if (jumping) {
            val jx = packet[6].toFloat()
            val jy = packet[7].toFloat()
            listOf(start, stroke(jx, jy, jx, jy, first))
        } else listOf(start)
        send(strokes) {
            if (first == ms) finished()
            else holdStick(start, x, y, ms - first)
        }
    }

    private fun holdStick(previous: GestureDescription.StrokeDescription, x: Float, y: Float, left: Long) {
        val keep = gameVisible && Native.inputCurrent(generation) && current === this
        val ms = if (keep) minOf(left, 120L) else 1L
        val next = previous.continueStroke(path(x, y, x, y), 0L, ms, keep && ms < left)
        send(listOf(next)) {
            if (!keep || left <= ms) finished()
            else holdStick(next, x, y, left - ms)
        }
    }

    private fun send(strokes: List<GestureDescription.StrokeDescription>, done: () -> Unit) {
        try {
            val builder = GestureDescription.Builder()
            strokes.forEach(builder::addStroke)
            if (!dispatchGesture(builder.build(), object : GestureResultCallback() {
                override fun onCompleted(description: GestureDescription) = done()
                override fun onCancelled(description: GestureDescription) = rejected()
            }, main)) rejected()
        } catch (error: RuntimeException) {
            rejected()
        }
    }

    private fun finished() {
        Native.gestureAck(generation, true)
        gesturePending = false
    }

    private fun rejected() {
        Native.gestureAck(generation, false)
        gesturePending = false
        if (Native.inputCurrent(generation)) Native.inputRejected()
    }

    override fun onInterrupt() {
        Native.control(0)
        routes.stop()
    }

    override fun onDestroy() {
        if (current === this) {
            current = null
            Native.gameVisible(false)
            Native.accessibility(false)
        }
        if (::routes.isInitialized) routes.stop()
        Quiet.off(this)
        main.removeCallbacks(update)
        if (::overlay.isInitialized) overlay.remove()
        super.onDestroy()
    }

    companion object {
        private val reportFrames = java.util.concurrent.Executors.newSingleThreadExecutor()
        private const val GAME_PACKAGE = "com.roblox.client"
        @Volatile var current: TapService? = null
            private set

        fun refresh(reset: Boolean = false) {
            current?.let { service -> service.main.post { service.updateWindow(reset) } }
        }
    }
}
