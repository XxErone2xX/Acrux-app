package com.acrux.next

import kotlin.math.abs
import kotlin.math.sign

/** Use exactly the same physical pixel centres as the native walk packet.
 * Reduce overtravel near an edge along the ray, never one axis at a time. */
internal object StickRange {
    fun pixel(normalized: Double, size: Int) = (normalized * size).toInt().coerceIn(0, size - 1)

    @JvmStatic
    fun goal(display: IntArray, cx: Double, cy: Double, r: Double, dir: DoubleArray, frac: Double): DoubleArray? {
        if (display.size != 2 || r <= 0 || frac !in 0.0..1.0) return null
        val length = Math.hypot(dir[0], dir[1])
        if (length <= 0 || !length.isFinite()) return null
        val x = dir[0] / length
        val y = dir[1] / length
        // Leave room for the one-pixel continuation strokes.
        fun limit(c: Double, d: Double, size: Int): Double = when {
            d == 0.0 -> Double.POSITIVE_INFINITY
            d < 0 -> (c - 1) / abs(d)
            else -> (size - 2 - c) / d
        }
        val radius = minOf(r * 1.35 * frac, limit(cx, x, display[0]), limit(cy, y, display[1]))
        if (radius < r * frac) return null
        return doubleArrayOf(cx + x * radius, cy + y * radius)
    }
}

/** Only the game-facing hand changes the recorded position. A toggled pad
 * button is an intention, not proof that Android accepted a gesture. */
internal class RecordedHand(
    private val hand: Pilot.Hand,
    private val touch: () -> Long,
    private val emit: (Int, Int, Boolean, Long) -> Unit,
) : Pilot.Hand by hand {
    private val origin = hand.nanos()
    private var last = origin
    private var x = 0
    private var y = 0
    private var jumping = false
    var refused = 0
        private set

    private fun edge(dx: Int, dy: Int, jump: Boolean, whenNs: Long) {
        if (dx == x && dy == y && jump == jumping) return
        last = maxOf(last, whenNs)
        x = dx
        y = dy
        jumping = jump
        emit(x, y, jumping, (last - origin) / 1000)
    }

    private fun liftTime(start: Long, until: Long): Long =
        touch().takeIf { it != 0L && it in start..until } ?: until

    private fun released(until: Long = hand.nanos()) {
        edge(0, 0, false, liftTime(last, until))
    }

    private fun cancelled(start: Long): Boolean {
        // Tapping the control pad itself interrupts a continued stroke.
        // Don't credit a refused fresh gesture or the time spent retrying it.
        val down = touch()
        val interrupted = down != 0L && down in start..hand.nanos()
        if (!interrupted && hand.userDown() == 0L) refused++
        // A refused continuation must not extend the previous direction
        // through the callback wait. A physical interruption has its own time.
        released(if (interrupted) down else start)
        return false
    }

    override fun fresh(dir: DoubleArray?, frac: Double, jump: Boolean, ms: Long, keep: Boolean): Boolean {
        val start = hand.nanos()
        if (!hand.fresh(dir, frac, jump, ms, keep)) return cancelled(start)
        refused = 0
        edge(dir?.get(0)?.sign?.toInt() ?: 0, dir?.get(1)?.sign?.toInt() ?: 0, jump, start)
        if (!keep) released(minOf(hand.nanos(), start + ms * 1_000_000L))
        return true
    }

    override fun cont(dir: DoubleArray?, ms: Long, liftStick: Boolean, liftJump: Boolean): Boolean {
        val start = hand.nanos()
        if (!hand.cont(dir, ms, liftStick, liftJump)) return cancelled(start)
        refused = 0
        if (dir != null) edge(dir[0].sign.toInt(), dir[1].sign.toInt(), jumping, start)
        if (liftStick || liftJump) {
            val now = hand.nanos()
            // A completed lift occurs at the end of the requested stroke.
            // The callback can arrive later, especially on busy tablets.
            val liftedAt = minOf(now, start + ms * 1_000_000L)
            edge(if (liftStick) 0 else x, if (liftStick) 0 else y, jumping && !liftJump,
                liftTime(start, liftedAt))
        }
        return true
    }

    override fun forget() {
        try { hand.forget() } finally { released() }
    }
}

/** A turn may keep the joystick held. New fingers start together, as in
 * Pilot. All deadlines are relative to ONE clock, never to the last callback. */
internal object TileWalk {
    private const val MS = 1_000_000L
    private const val MAX_LAG = 80 * MS
    const val HEADER = 9 // kind, display size, centre, edge, jump

    fun play(hand: Pilot.Hand, packet: IntArray, active: () -> Boolean, report: (Int) -> Unit,
             adjustUs: (Int) -> Int = { 0 }): Boolean {
        val end = packet.lastIndex // generation
        if (end <= HEADER || (end - HEADER) % 4 != 0 || packet[0] != 6) return false
        var stick = false
        var jump = false
        var lastX = 0
        var lastY = 0
        val origin = hand.nanos()
        var shift = 0L
        try {
            for (i in HEADER until end step 4) {
                val x = packet[i]
                val y = packet[i + 1]
                val moving = x != 0 || y != 0
                val wantJump = packet[i + 2] == 1
                val nextStick = i + 4 < end && (packet[i + 4] != 0 || packet[i + 5] != 0)
                val nextJump = i + 4 < end && packet[i + 6] == 1
                val due = if (i == HEADER) origin else origin + packet[i - 1].toLong() * 1000L + shift
                var deadline = origin + packet[i + 3].toLong() * 1000L + shift
                var eligible = moving && !wantJump && deadline - due >= 600 * MS
                if (!active() || !hand.ready(moving) || x !in -1..1 || y !in -1..1 || packet[i+2] !in 0..1) return false
                if (deadline <= due || hand.nanos() - due > MAX_LAG) return false
                report((i - HEADER) / 4)
                if (hand.nanos() - due > MAX_LAG) return false
                if (!moving && !wantJump) {
                    if ((stick || jump) && !hand.cont(null, 1L, true, true)) return false
                    stick = false
                    jump = false
                    while (hand.nanos() < deadline) {
                        if (!active()) return false
                        hand.sleepUntil(minOf(deadline, hand.nanos() + 12 * MS))
                    }
                    continue
                }
                // A lift takes effect at the end of continueStroke. Detach
                // only the obsolete finger at the boundary, not 100ms later.
                if (stick && jump && (!moving || !wantJump)) {
                    if (!hand.cont(null, 1L, !moving, !wantJump)) return false
                    stick = moving
                    jump = wantJump
                }
                val dir = if (moving) {
                    val length = Math.hypot(x.toDouble(), y.toDouble())
                    doubleArrayOf(x / length, y / length)
                } else null
                var first = true
                while (first || hand.nanos() < deadline) {
                    if (!active() || !hand.ready(moving)) return false
                    val fresh = (moving && !stick) || (wantJump && !jump)
                    val turn = moving && (x != lastX || y != lastY)
                    val slice = when {
                        fresh -> Pilot.START_MS
                        turn -> Pilot.MOVE_MS
                        else -> Pilot.HOLD_MS
                    }
                    var remaining = deadline - hand.nanos()
                    if (eligible && remaining in (120 * MS + 1)..(340 * MS)) {
                        val correction = try {
                            adjustUs((i - HEADER) / 4)
                        } catch (_: RuntimeException) {
                            eligible = false
                            0
                        }
                        // A later stroke may have a new frame. Never wait for one.
                        if (correction != 0) eligible = false
                        val delta = correction.coerceIn(-100_000, 100_000) * 1000L
                        deadline += delta
                        shift += delta
                        remaining = deadline - hand.nanos()
                    }
                    if (first && (remaining <= 0 || hand.nanos() - due > MAX_LAG)) return false
                    if (remaining <= 0) break
                    val leftMs = ((remaining + MS / 2) / MS).coerceAtLeast(1L)
                    // Preserve the recorded 90 ms start and 60 ms turn. Split
                    // holds evenly, leaving room for the previous callback so
                    // it cannot swallow a very short final stroke.
                    val duration = when {
                        leftMs <= slice -> leftMs
                        fresh || turn -> minOf(slice, leftMs - 2 * Pilot.MIN_MS)
                        else -> minOf(slice, leftMs / 2)
                    }
                    // End outgoing fingers on this stroke. A fresh gesture
                    // can only keep or release its fingers together.
                    val boundary = remaining <= duration * MS + MS / 2
                    val releaseAll = boundary && !nextStick && !nextJump
                    val liftStick = if (fresh) releaseAll else boundary && !nextStick && moving
                    val liftJump = if (fresh) releaseAll else boundary && !nextJump && wantJump
                    val ok = if (fresh) {
                        hand.fresh(dir, 1.0, wantJump, duration, !releaseAll)
                    } else {
                        hand.cont(if (turn) dir else null, duration, liftStick, liftJump)
                    }
                    if (!ok) return false
                    first = false
                    stick = moving && !liftStick
                    jump = wantJump && !liftJump
                    lastX = x
                    lastY = y
                    if (boundary) break
                }
                if (hand.nanos() - deadline > MAX_LAG) return false
            }
            return active()
        } finally {
            hand.forget()
        }
    }
}
