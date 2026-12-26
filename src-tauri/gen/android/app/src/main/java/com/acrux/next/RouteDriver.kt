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

    private var padGeneration: Int? = null

    fun isRecording(generation: Int): Boolean =
        padGeneration == generation && pad != null && recorder?.isAlive == true

    fun beginRecord(generation: Int): Boolean {
        if (isRecording(generation)) return true
        // A recently interrupted worker can still be releasing its gestures.
        // Leave the overlay unarmed so its next refresh retries this start.
        if (recorder?.isAlive == true) {
            stop()
            return false
        }
        pad?.hide()
        pad = null
        if (!Native.inputCurrent(generation) || Native.overlayPhase() != 3 || !service.gameVisible) return false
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
        input.show()
        pad = input
        padGeneration = generation
        finishing = false
        Native.platformLog("길 기록 패드가 열렸습니다.", 'd')
        recorder = Thread({
            try {
                while (!Thread.currentThread().isInterrupted && Native.inputCurrent(generation)) {
                    if (TapService.current !== service || !service.gameVisible) {
                        // An old worker must not cancel the next recording.
                        Native.inputRejected(generation, 5)
                        break
                    }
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
                        Native.inputRejected(generation, if (joy.obstructed) 1 else 2)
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
                        padGeneration = null
                    }
                    if (recorder === worker) recorder = null
                }
            }
        }, "acrux-route-record").also { it.start() }
        return true
    }

    fun arrive(generation: Int) {
        if (finishing || !isRecording(generation) || !Native.inputCurrent(generation)) return
        pad?.pause(true) ?: return
        finishing = true
    }

    fun stop() {
        finishing = false
        recorder?.interrupt()
        pad?.hide()
        pad = null
        padGeneration = null
    }
}
