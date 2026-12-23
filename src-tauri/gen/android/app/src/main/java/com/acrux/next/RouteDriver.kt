package com.acrux.next

import android.os.Handler
import android.os.Looper
import android.widget.Toast
import org.json.JSONObject

/** One hand per recording. A late callback cannot append to a later route. */
class RouteDriver(private val service: TapService) {
    private val main = Handler(Looper.getMainLooper())
    private var pad: RecPad? = null
    @Volatile private var recorder: Thread? = null
    @Volatile private var finishing = false

    fun beginRecord() {
        if (pad != null || recorder?.isAlive == true) return
        val generation = Native.generation()
        val points = JSONObject(Native.navigation()).getJSONObject("positions")
        val center = points.getJSONArray("stick_center")
        val edge = points.getJSONArray("stick_edge")
        val screen = service.screen()
        fun pixel(point: org.json.JSONArray, axis: Int) = StickRange.pixel(point.getDouble(axis), screen[axis])
        val jump = points.optJSONArray("jump_btn")
        val joy = Joy.H(service, generation, screen, pixel(center, 0), pixel(center, 1),
            pixel(edge, 0), pixel(edge, 1), jump?.let { pixel(it, 0) } ?: -1,
            jump?.let { pixel(it, 1) } ?: -1)
        val hand = RecordedHand(joy, { Joy.lastDownAt }) { x, y, pressed, us ->
            Native.recordPad(generation, x, y, pressed, us)
        }
        val pilot = Pilot(hand)
        val input = RecPad(service)
        pad = input
        finishing = false
        input.show()
        recorder = Thread({
            try {
                while (!Thread.currentThread().isInterrupted && Native.inputCurrent(generation)) {
                    if (finishing) {
                        pilot.cancel()
                        if (!pilot.idle()) pilot.step()
                        hand.forget()
                        if (!finishing || !Native.inputCurrent(generation)) break
                        val error = Native.finishRoute(generation)
                        if (error == null) {
                            main.post {
                                if (TapService.current === service && !Native.active()) {
                                    val message = LogService.tr(service, "스폰 타일 경로를 저장했습니다.")
                                    Toast.makeText(service, message, Toast.LENGTH_SHORT).show()
                                }
                            }
                            break
                        }
                        if (!Native.inputCurrent(generation)) break
                        finishing = false
                        main.post {
                            if (pad === input) {
                                input.pause(false)
                                Toast.makeText(service, LogService.tr(service, error), Toast.LENGTH_LONG).show()
                            }
                        }
                        continue
                    }
                    if (input.paused) {
                        Thread.sleep(8)
                        continue
                    }
                    pilot.set(input.stick())
                    var event = input.pollJump()
                    while (event != 0) {
                        if (jump != null) pilot.jump(event > 0)
                        event = input.pollJump()
                    }
                    if (!pilot.step()) Thread.sleep(8)
                    if (hand.refused >= 3) {
                        Native.inputRejected(generation, 2)
                        break
                    }
                }
            } catch (_: InterruptedException) {
                // Stop requested by the overlay.
            } catch (_: RuntimeException) {
                Native.inputRejected(generation, 3)
            } finally {
                val worker = Thread.currentThread()
                pilot.cancel()
                runCatching { hand.forget() }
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
        pad?.pause(true) ?: return
        finishing = true
    }

    fun stop() {
        finishing = false
        recorder?.interrupt()
        pad?.hide()
        pad = null
    }
}
