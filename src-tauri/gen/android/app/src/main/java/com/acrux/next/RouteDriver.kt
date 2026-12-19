package com.acrux.next

import android.os.Handler
import android.os.Looper
import android.view.View
import android.widget.Toast
import org.json.JSONObject

/** Manual exploration pad. Rust samples the screen and saves the terrain along the walk. */
class RouteDriver(private val service: TapService) {
    private val main = Handler(Looper.getMainLooper())
    private var pad: RecPad? = null
    private var jumpReady = false
    private var areas = DoubleArray(0)
    private var areaSession: Int? = null
    private var picking = false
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

    fun updateAreas(panel: View) {
        if (picking) return
        val token = Native.generation()
        val display = service.screen()
        if (display[0] <= 0 || display[1] <= 0) return
        val visible = listOfNotNull(panel, pad?.keyView, pad?.jumpView)
            .filter { it.isShown && it.width > 0 && it.height > 0 }
        val rects = DoubleArray(visible.size * 4)
        val origin = IntArray(2)
        visible.forEachIndexed { i, view ->
            view.getLocationOnScreen(origin)
            rects[i*4] = origin[0].toDouble() / display[0]
            rects[i*4+1] = origin[1].toDouble() / display[1]
            rects[i*4+2] = (origin[0] + view.width).toDouble() / display[0]
            rects[i*4+3] = (origin[1] + view.height).toDouble() / display[1]
        }
        if (areaSession == token && areas.contentEquals(rects)) return
        areaSession = token
        areas = rects
        Native.recordingAreas(token, rects)
    }

    fun pickingGoal(active: Boolean) {
        picking = active
        Native.pickingGoal(active)
        val input = pad ?: return
        if (active) {
            input.pause(true)
            Joy.pilot.cancel()
        }
        val visibility = if (active) View.INVISIBLE else View.VISIBLE
        input.keyView?.visibility = visibility
        input.jumpView?.visibility = visibility
        if (!active && Native.recordingState(Joy.generation) == 1) input.pause(false)
    }

    fun beginRecord() {
        if (pad != null || recorder?.isAlive == true) return
        configure()
        val input = RecPad(service)
        pad = input
        finishing = false
        val generation = Joy.generation
        input.show()
        recorder = Thread({
            try {
                var paused = false
                while (!Thread.currentThread().isInterrupted) {
                    if (finishing) {
                        Joy.pilot.cancel()
                        Joy.settle(500)
                        if (!finishing || !Native.inputCurrent(generation)) break
                        val error = Native.finishRoute(generation) ?: break
                        if (!Native.inputCurrent(generation)) break
                        finishing = false
                        paused = true
                        main.post {
                            if (pad === input) {
                                Toast.makeText(service, LogService.tr(service, error), Toast.LENGTH_LONG).show()
                            }
                        }
                        continue
                    }
                    val state = Native.recordingState(generation)
                    if (state == 0) break
                    if (paused != (state == 2)) {
                        paused = state == 2
                        val waitForTerrain = paused
                        if (paused) Joy.pilot.cancel()
                        main.post { if (pad === input && !picking) input.pause(waitForTerrain) }
                    }
                    if (paused || input.paused) {
                        Thread.sleep(16)
                        continue
                    }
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
                val worker = Thread.currentThread()
                if (Joy.generation == generation) {
                    Joy.pilot.cancel()
                    Joy.settle(500)
                }
                main.post {
                    if (pad === input) {
                        input.hide()
                        pad = null
                    }
                    if (recorder === worker) recorder = null
                }
            }
        }, "acrux-route-record").also { it.start() }
    }

    fun arrive() {
        if (finishing) return
        if (Native.recordingState(Joy.generation) != 1) {
            Toast.makeText(service, LogService.tr(service, "지형을 다시 찾은 뒤 도착을 누르세요."), Toast.LENGTH_SHORT).show()
            return
        }
        pad?.pause(true)
        finishing = true
        Joy.pilot.cancel()
    }
    fun stop() {
        picking = false
        finishing = false
        recorder?.interrupt()
        if (pad != null) {
            Joy.pilot.cancel()
            pad?.hide()
            pad = null
        }
    }
}
