package com.acrux.next

/** A continuous drag, followed by short holds that can release on stop. */
internal data class StickLeg(val x: Int, val y: Int, val ms: Long)

internal fun stickPath(cx: Int, cy: Int, x: Int, y: Int, duration: Long, jump: Boolean): List<StickLeg> {
    if (duration !in 1L..60_000L || cx == x && cy == y || minOf(cx, cy, x, y) < 0) return emptyList()
    val first = minOf(duration, if (jump) 150L else 90L)
    val legs = mutableListOf(StickLeg(x, y, first))
    // Each continuation must start at the exact previous endpoint. Use one
    // pixel of travel towards the centre, never beyond the calibrated edge.
    val nearX = x + cx.compareTo(x)
    val nearY = y + cy.compareTo(y)
    var remaining = duration - first
    while (remaining > 0) {
        val ms = minOf(remaining, 120L)
        legs += if (legs.size % 2 == 1) StickLeg(nearX, nearY, ms) else StickLeg(x, y, ms)
        remaining -= ms
    }
    return legs
}
