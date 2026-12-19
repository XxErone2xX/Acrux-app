package com.acrux.next

import android.os.Handler
import android.os.Looper
import org.json.JSONObject

/** Manual exploration pad. Rust samples the screen and saves the terrain along the walk. */
class RouteDriver(private val service: TapService) {
    private val main = Handler(Looper.getMainLooper())
    private var pad: RecPad? = null
    private var jumpReady = false
    @Volatile private var recorder: Thread? = null
    @Volatile private var finishing = false

    private fun configure() {
        val points = JSONObject(Native.navigation()).getJSONObject("positions")
        val center = points.getJSONArray("stick_center")
        val edge = points.getJSONArray("stick_edge")
        val screen = service.screen()
        val cx = center.getDouble(0) * screen[0]
        val cy = center.getDouble(1) * screen[1]
        Joy.at(cx, cy, Math.hypot(edge.getDouble(0) * screen[0] - cx, edge.getDouble(1) * screen[1] - cy))
        jumpReady = points.has("jump_btn")
        Joy.jx = -1f
        Joy.jy = -1f
        points.optJSONArray("jump_btn")?.let { jump ->
            Joy.jx = (jump.getDouble(0) * screen[0]).toFloat()
            Joy.jy = (jump.getDouble(1) * screen[1]).toFloat()
        }
        Joy.generation = Native.generation()
        Joy.start()
    }

    fun beginRecord() {
        if (pad != null || recorder?.isAlive == true) return
        configure()
        val input = RecPad()
        pad = input
        finishing = false
        val generation = Joy.generation
        input.show()
        recorder = Thread({
            try {
                while (Native.inputCurrent(generation) && !Thread.currentThread().isInterrupted && !finishing) {
                    Joy.pilot.set(input.stick())
                    var jump = input.pollJump()
                    while (jump != 0) {
                        if (jumpReady) {
                            if (jump > 0) Native.recordJump(generation)
                            Joy.pilot.jump(jump > 0)
                        }
                        jump = input.pollJump()
                    }
                    Thread.sleep(8)
                }
            } catch (_: InterruptedException) {
            } finally {
                Joy.pilot.set(null)
                Joy.pilot.jump(false)
                Joy.settle(500)
                if (finishing && Native.inputCurrent(generation)) {
                    val error = Native.finishRoute(generation)
                    if (error != null) { Native.platformLog(error, 'r'); Native.control(0) }
                }
                main.post { input.hide(); if (pad === input) pad = null; recorder = null }
            }
        }, "acrux-route-record").also { it.start() }
    }

    fun arrive() { finishing = true }
    fun stop() {
        recorder?.interrupt()
        Joy.pilot.set(null)
        Joy.pilot.jump(false)
        Joy.userDownAt = 0
        pad?.hide()
        pad = null
    }
}
