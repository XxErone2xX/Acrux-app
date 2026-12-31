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

    private val stickRequest = java.util.concurrent.atomic.AtomicLong()

    fun findStick(): String? {
        if (!gameVisible || !Native.captureReady() || Native.active()) {
            return "Roblox에서 화면 캡처를 켜고 실행 중인 작업을 멈춰 주세요."
        }
        val request = android.os.SystemClock.uptimeMillis() + 350
        if (!stickRequest.compareAndSet(0, request)) return "조이스틱 찾는 중"
        CaptureService.refresh()
        main.postDelayed({
            if (stickRequest.compareAndSet(request, 0)) {
                CaptureService.refresh()
                showStickResult("게임 화면을 받지 못했습니다. 다시 시도하세요.")
            }
        }, 12000)
        return null
    }

    fun waitingForStick(): Boolean = stickRequest.get() > 0

    fun stickRequested(): Boolean {
        val request = stickRequest.get()
        return request > 0 && android.os.SystemClock.uptimeMillis() >= request
    }

    fun locateStick(image: android.media.Image) {
        val request = stickRequest.get()
        if (request <= 0 || !stickRequest.compareAndSet(request, -request)) return
        val result = try {
            // Bound allocations on tablets and retain the same normalized game coordinates.
            val scale = maxOf(1, (maxOf(image.width, image.height) + 1279) / 1280)
            val sample = com.acrux.mobile.core.Img(image.width / scale, image.height / scale)
            val plane = image.planes[0]
            val pixels = plane.buffer
            for (y in 0 until sample.h) {
                var offset = y * scale * plane.rowStride
                for (x in 0 until sample.w) {
                    val index = y * sample.w + x
                    sample.r[index] = pixels.get(offset).toInt() and 255
                    sample.g[index] = pixels.get(offset + 1).toInt() and 255
                    sample.b[index] = pixels.get(offset + 2).toInt() and 255
                    offset += scale * plane.pixelStride
                }
            }
            com.acrux.mobile.core.Stick.find(sample, 20.0)?.let {
                doubleArrayOf(it.cx * scale / image.width, it.cy * scale / image.height,
                    (it.cx + it.r) * scale / image.width)
            }
        } catch (error: RuntimeException) { null }
        val width = image.width
        val height = image.height
        main.post {
            if (!stickRequest.compareAndSet(-request, 0)) return@post
            CaptureService.refresh()
            if (current !== this || !gameVisible || !Native.captureReady() || Native.active()) return@post
            val size = screen()
            if (size[0] != width || size[1] != height) {
                showStickResult("화면 크기가 바뀌었습니다. 다시 시도하세요.")
            } else if (result == null) {
                showStickResult("조이스틱을 못 찾았습니다. 클래식 조이스틱이 보일 때 다시 시도하세요.")
            } else {
                showStickResult(Native.saveStick(result[0], result[1], result[2]) ?: "조이스틱 찾음")
            }
        }
    }

    private fun showStickResult(text: String) {
        Native.platformLog(text, 'd')
        android.widget.Toast.makeText(this, text, android.widget.Toast.LENGTH_SHORT).show()
    }

    private var requestedMenu = ""
    fun requestMenu(menu: String) {
        requestedMenu = menu
        getSharedPreferences("overlay", MODE_PRIVATE).edit().putBoolean("visible", true).apply()
        serverMenuUntil = android.os.SystemClock.elapsedRealtime() + 15000L
        updateWindow()
    }
    @Volatile private var generation = 0
    // One clock for standalone recording, walking, and the non-visual leg
    // of a longer automation. It also works without MediaProjection.
    private val routeScheduled = java.util.concurrent.atomic.AtomicBoolean()
    fun scheduleRoute() {
        if (routeScheduled.compareAndSet(false, true)) main.post(routeClock)
    }

    private val routeClock = object : Runnable {
        override fun run() {
            if (current !== this@TapService || !gameVisible || !Native.routeOnly()) {
                routeScheduled.set(false)
                CaptureService.refresh()
                return
            }
            if (!gesturePending) {
                val size = screen()
                Native.routeTick(size[0], size[1])?.let { input(it) }
            }
            CaptureService.refresh()
            main.postDelayed(this, if (gesturePending) 40L else 16L)
        }
    }

    private val update = object : Runnable {
        override fun run() {
            // A detached display no longer supplies ticks for missing-target timeouts.
            var active = Native.active()
            if (active && !gameVisible) {
                Native.noTarget()
                active = Native.active()
            }
            if (active && !Quiet.granted(this@TapService)) {
                Native.control(0)
                Native.platformLog(Quiet.NEED, 'y')
                active = false
            }
            if (active) Quiet.on(this@TapService)
            else { routes.stop(); Quiet.off(this@TapService) }
            if (active && gameVisible && Native.routeOnly()) scheduleRoute()
            CaptureService.refresh(active)
            overlay.refresh()
            main.postDelayed(this, if (active || gameVisible || foregroundPackage == packageName) 500L else 1500L)
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        current?.detach()
        routes = RouteDriver(this)
        overlay = Overlay(this)
        current = this
        AlphaUpdates.watch(this)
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
        if (!::overlay.isInitialized || current !== this) return
        // Accessibility overlay windows can be active without replacing the game.
        val apps = windows.filter { it.type == android.view.accessibility.AccessibilityWindowInfo.TYPE_APPLICATION }
        val focusedApp = apps.firstOrNull { it.isFocused } ?: apps.firstOrNull { it.isActive }
        val root = focusedApp?.root ?: rootInActiveWindow
        val foreground = try { root?.packageName?.toString() } finally { root?.recycle() }
        foregroundPackage = foreground
        gameVisible = foreground == GAME_PACKAGE
        Native.gameVisible(gameVisible)
        if (!gameVisible) { stickRequest.set(0); Native.noTarget() }
        CaptureService.refresh()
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
                if (!BugReport.on || BugReport.epoch != epoch || !gameVisible || current !== this || (!Native.active() && !BugReport.stillRequested)) {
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

    fun input(packet: IntArray, retry: Boolean = false) {
        if (!retry) gesturePending = true
        main.post {
            val token = packet.last()
            if (retry && (generation != token || !gesturePending)) return@post
            if (current !== this || !Native.inputCurrent(token)) {
                Native.gestureAck(token, false)
                gesturePending = false
                return@post
            }
            generation = token
            if (!Quiet.granted(this)) {
                gesturePending=false;Native.control(0); Native.platformLog(Quiet.NEED,'y'); return@post
            }
            Quiet.on(this)
            updateWindow()
            if (!gameVisible || current !== this) {
                gesturePending = false
                Native.noTarget()
                return@post
            }
            if (packet[0] == 6) {
                walk(packet, token)
                return@post
            }
            if (packet[0] == 5) {
                val value = String(CharArray(packet.size - 3) { packet[it + 2].toChar() })
                writeGameField(value, packet[1] != 0, generation, android.os.SystemClock.uptimeMillis() + 1200)
                return@post
            }
            val coordinatesEnd = packet.lastIndex
            if ((2 until coordinatesEnd step 2).any { packet[it] >= 0 && overlay.contains(packet[it].toFloat(), packet[it + 1].toFloat()) }) {
                if (!retry && overlay.makeRoom(packet, coordinatesEnd)) {
                    main.postDelayed({ input(packet, retry = true) }, 90)
                    return@post
                }
                rejected(OVERLAP)
                return@post
            }
            val ms = packet[1].toLong()
            val x = packet[2].toFloat()
            val y = packet[3].toFloat()
            when (packet[0]) {
                0 -> send(listOf(stroke(x, y, x, y, ms)), ::finished)
                3 -> stick(packet, ms)
                else -> rejected()
            }
        }
    }

    private fun currentInput(token: Int) =
        current === this && gameVisible && token == generation && Native.inputCurrent(token)

    @Suppress("DEPRECATION")
    private fun writeGameField(value: String, submit: Boolean, token: Int, deadline: Long) {
        if (token != generation || !gesturePending) return
        if (!currentInput(token)) { rejected(); return }
        val node = findFocus(android.view.accessibility.AccessibilityNodeInfo.FOCUS_INPUT)
        var changed = false
        var entered = false
        if (node != null) try {
            if (node.packageName?.toString() == GAME_PACKAGE && node.isEditable) {
                val args = android.os.Bundle().apply {
                    putCharSequence(android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, value)
                }
                changed = node.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_SET_TEXT, args)
                if (changed && submit && android.os.Build.VERSION.SDK_INT >= 30) {
                    entered = node.performAction(android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.id)
                }
            }
        } finally { node.recycle() }
        if (changed && (!submit || entered)) { finished(); return }
        if (!changed && android.os.SystemClock.uptimeMillis() < deadline) {
            main.postDelayed({ writeGameField(value, submit, token, deadline) }, 100)
            return
        }
        if (!Adb.connected) {
            // Android 8–10 can fill the field but has no accessibility IME Enter action.
            if (changed) { Native.platformLog("입력값을 설정했습니다. 다음 화면에서 확인합니다.", 'd'); finished() }
            else rejected()
            return
        }
        // Roblox item names and quantities. Only form fixed input commands for this foreground game.
        if (!changed && !value.matches(Regex("[A-Za-z0-9 ._-]{1,80}"))) { rejected(); return }
        Thread({
            val ok = try {
                fun input(command: String) {
                    check(currentInput(token))
                    Adb.shell(this, command, 2500) {}
                }
                if (!changed) {
                    input("input keyevent 123")
                    input("input keyevent " + List(80) { "67" }.joinToString(" "))
                    input("input text '" + value.replace(" ", "%s") + "'")
                }
                if (submit) input("input keyevent 66")
                true
            } catch (error: Exception) { false }
            main.post {
                if (token == generation && gesturePending) {
                    if (ok && currentInput(token)) finished() else rejected()
                }
            }
        }, "acrux-item-input").start()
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

    private fun walk(packet: IntArray, token: Int) {
        val display = screen()
        if (packet.size < TileWalk.HEADER + 5 || display[0] != packet[1] || display[1] != packet[2]) {
            rejected(INVALID)
            return
        }
        val hand = Joy.H(this, token, display, packet[3], packet[4], packet[5], packet[6],
            packet[7], packet[8])
        Thread({
            val ok = runCatching {
                TileWalk.play(hand, packet, {
                    currentInput(token) && gesturePending && screen().contentEquals(display)
                }, { Native.routeStep(token, it, System.nanoTime()) }, { Native.routeAdjust(token, it) })
            }.getOrDefault(false)
            main.post {
                if (current === this && generation == token && gesturePending) {
                    if (ok) finished() else rejected()
                }
            }
        }, "acrux-tile-walk").start()
    }

    private fun stick(packet: IntArray, ms: Long) {
        val token = generation
        val jumping = packet[6] >= 0
        val legs = stickPath(packet[2], packet[3], packet[4], packet[5], ms, jumping)
        if (legs.isEmpty()) { rejected(INVALID); return }

        fun advance(i: Int, previous: GestureDescription.StrokeDescription?) {
            if (token != generation || !gesturePending || current !== this) return
            val keep = currentInput(token)
            if (!keep && previous == null) { rejected(); return }
            val leg = legs[i]
            val sx = if (i == 0) packet[2] else legs[i-1].x
            val sy = if (i == 0) packet[3] else legs[i-1].y
            val more = keep && i + 1 < legs.size
            try {
                val movement = path(sx.toFloat(), sy.toFloat(), leg.x.toFloat(), leg.y.toFloat())
                val drag = previous?.continueStroke(movement, 0L, if (keep) leg.ms else 1L, more)
                    ?: GestureDescription.StrokeDescription(movement, 0L, leg.ms, more)
                val strokes = mutableListOf(drag)
                if (i == 0 && jumping) {
                    val jx = packet[6].toFloat()
                    val jy = packet[7].toFloat()
                    val delay = minOf(30L, leg.ms / 3)
                    strokes.add(GestureDescription.StrokeDescription(path(jx, jy, jx, jy), delay, leg.ms - delay))
                }
                send(strokes) {
                    if (!keep) rejected()
                    else if (more) advance(i + 1, drag)
                    else finished()
                }
            } catch (_: IllegalArgumentException) {
                rejected(INVALID)
            } catch (_: IllegalStateException) {
                rejected(INVALID)
            }
        }
        advance(0, null)
    }

    private fun send(strokes: List<GestureDescription.StrokeDescription>, done: () -> Unit) {
        val token = generation
        fun pending() = current === this && gesturePending && token == generation
        try {
            val builder = GestureDescription.Builder()
            strokes.forEach(builder::addStroke)
            if (!dispatchGesture(builder.build(), object : GestureResultCallback() {
                override fun onCompleted(description: GestureDescription) {
                    if (pending()) done()
                }
                override fun onCancelled(description: GestureDescription) {
                    if (pending()) rejected(CANCELLED)
                }
            }, main)) rejected(REFUSED)
        } catch (_: RuntimeException) {
            rejected(INVALID)
        }
    }

    private fun finished() {
        Native.gestureAck(generation, true)
        gesturePending = false
    }

    private fun rejected(reason: Int = CANCELLED) {
        val token = generation
        if (current === this) {
            Native.gestureAck(token, false)
            Native.inputRejected(token, reason)
        }
        gesturePending = false
    }

    override fun onInterrupt() {
        if (current !== this) return
        Native.control(0)
        if (::routes.isInitialized) routes.stop()
    }

    private fun detach() {
        if (current !== this) return
        current = null
        main.removeCallbacksAndMessages(null)
        Native.gameVisible(false)
        Native.accessibility(false)
        CaptureService.refresh()
        Quiet.off(this)
        gesturePending = false
        gameVisible = false
        stickRequest.set(0)
        if (::routes.isInitialized) routes.stop()
        if (::overlay.isInitialized) {
            overlay.dismissUpdate()
            overlay.remove()
        }
    }

    override fun onUnbind(intent: android.content.Intent?): Boolean {
        detach()
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        detach()
        super.onDestroy()
    }

    companion object {
        private val reportFrames = java.util.concurrent.Executors.newSingleThreadExecutor()
        private const val GAME_PACKAGE = "com.roblox.client"
        // Also used by Joy for route recording. Keep in sync with Native.inputRejected.
        internal const val CANCELLED = 0
        internal const val OVERLAP = 1
        internal const val REFUSED = 2
        internal const val INVALID = 3
        internal const val TIMED_OUT = 6
        internal const val DISCONNECTED = 7
        @Volatile var current: TapService? = null
            private set

        fun refresh(reset: Boolean = false) {
            current?.let { service -> service.main.post { service.updateWindow(reset) } }
        }
    }
}
