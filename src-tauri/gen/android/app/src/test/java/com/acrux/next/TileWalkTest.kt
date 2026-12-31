package com.acrux.next

import org.junit.Assert.*
import org.junit.Test

class TileWalkTest {
    private class FakeHand : Pilot.Hand {
        var ns = 0L
        var ok = true
        var lag = 0L
        var released = false
        var contact = 0L
        val events = mutableListOf<String>()
        val lifts = mutableListOf<Triple<Long,Boolean,Boolean>>()
        override fun ready(stick: Boolean) = true
        override fun nanos() = ns
        override fun sleepUntil(nanos: Long) { ns = nanos }
        override fun userDown() = contact
        override fun forget() { released = true }
        private fun send(action: String, ms: Long): Boolean {
            events.add("${ns/1_000_000}:$action")
            ns += ms * 1_000_000 + lag
            return ok
        }
        override fun fresh(dir: DoubleArray?, frac: Double, jump: Boolean, ms: Long, keep: Boolean): Boolean {
            if (!keep) lifts.add(Triple(ns + ms*1_000_000L, dir!=null, jump))
            return send("start ${dir?.joinToString()} $jump", ms)
        }
        override fun cont(dir: DoubleArray?, ms: Long, liftStick: Boolean, liftJump: Boolean): Boolean {
            if (liftStick || liftJump) lifts.add(Triple(ns + ms*1_000_000L, liftStick, liftJump))
            return send("continue ${dir?.joinToString()} $liftStick $liftJump", ms)
        }
    }

    private fun packet(vararg steps: Int) =
        intArrayOf(6, 1024, 768, 110, 640, 175, 640, 700, 500, *steps, 33)

    @Test fun optionalTimingCorrectionsShiftOnlyWalkingDeadlines() {
        val path = packet(0,-1,0,1_000_000, 0,0,0,1_200_000, 0,-1,1,2_000_000,
            0,0,0,2_150_000, 1,0,0,3_150_000)
        for (guide in listOf(false, true)) {
            val hand = FakeHand()
            val starts = mutableListOf<Long>()
            val checks = mutableListOf<Int>()
            assertTrue(TileWalk.play(hand,path,{true},{ starts.add(hand.ns/1_000_000) }) { i ->
                checks.add(i)
                if (!guide) 0 else if (i == 0) 60_000 else -30_000
            })
            assertEquals(listOf(0,4),checks.distinct())
            if (guide) assertEquals(2, checks.size) else assertTrue(checks.size > 2)
            val shift = if (guide) 60L else 0L
            assertEquals(listOf(0L,1000+shift,1200+shift,2000+shift,2150+shift),starts)
            assertEquals(if (guide) 3180L else 3150L, hand.ns/1_000_000)
            assertTrue(hand.released)
        }
    }

    @Test fun aLaterFrameCanCorrectAShortWalkOnlyOnce() {
        val hand = FakeHand()
        val checks = mutableListOf<Long>()
        assertTrue(TileWalk.play(hand,packet(0,-1,0,600_000),{true},{}) { index ->
            assertEquals(0, index)
            checks.add(hand.ns / 1_000_000L)
            if (checks.size == 1) 0 else 48_000
        })
        assertEquals(listOf(290L, 390L), checks)
        assertEquals(648_000_000L, hand.ns)
        assertTrue(hand.released)
        assertEquals(listOf(Triple(hand.ns,true,false)), hand.lifts)
    }

    @Test fun unavailableGuideCannotCancelARecordedWalk() {
        val hand = FakeHand()
        val path = packet(0,-1,0,1_000_000, 1,0,0,2_000_000)
        var requests = 0
        assertTrue(TileWalk.play(hand,path,{true},{}) {
            requests++
            error("no frame")
        })
        assertEquals(2,requests)
        assertEquals(2_000_000_000L,hand.ns)
        assertTrue(hand.released)
    }

    @Test fun controllerOnlyRecordsConfirmedEdgesAndStopsAtTheInterruptingFinger() {
        val raw = FakeHand()
        val changes = mutableListOf<String>()
        val rec = RecordedHand(raw, { raw.contact }) { x, y, jump, us -> changes.add("$x,$y $jump $us") }
        val w = doubleArrayOf(0.0, -1.0)
        val wd = doubleArrayOf(0.707, -0.707)
        raw.ok = false
        assertFalse(rec.fresh(w, 1.0, false, 90, true))
        assertTrue(changes.isEmpty())
        raw.ok = true
        assertTrue(rec.fresh(w, 1.0, false, 90, true))
        assertTrue(rec.cont(null, 100, false, false))
        assertTrue(rec.cont(wd, 60, false, false))
        raw.contact = 362_000_000L
        raw.ok = false
        assertFalse(rec.cont(null, 100, false, false))
        assertEquals(listOf("0,-1 false 90000", "1,-1 false 280000", "0,0 false 362000"), changes)
        assertEquals(0,rec.refused)
    }

    @Test fun jumpHoldAndReleaseUseTheActualHandClock() {
        val raw = FakeHand()
        val changes = mutableListOf<String>()
        val rec = RecordedHand(raw, { 0 }) { x, y, jump, us -> changes.add("$x,$y $jump $us") }
        assertTrue(rec.fresh(doubleArrayOf(-1.0, 0.0), 1.0, true, 90, true))
        assertTrue(rec.cont(null,100,false,true))
        assertTrue(rec.cont(null,30,true,false))
        rec.forget()
        assertEquals(listOf("-1,0 true 0","-1,0 false 190000","0,0 false 220000"),changes)
    }

    @Test fun driverCompensatesCallbackLatencyRatherThanAddingItAtEveryHold() {
        val hand = FakeHand().apply { lag = 7_000_000 }
        val path = packet(0,-1,0,1_000_000, 0,0,0,1_300_000, 1,0,1,2_500_000)
        val points = mutableListOf<Long>()
        assertTrue(TileWalk.play(hand,path,{true},{ points.add(hand.ns) }))
        assertTrue(hand.released)
        assertTrue(hand.ns in 2_500_000_000L..2_508_000_000L)
        assertEquals(1_300_000_000L,points[2])
        assertEquals(2,hand.events.count { it.contains("start") })
        assertTrue(hand.events.any { it.contains("start 1.0, 0.0 true") })
    }

    @Test fun sharedJumpUsesOneTileAndLeavesTheOtherClockDeadlinesAlone() {
        val hand = FakeHand()
        val path = packet(0,-1,0,250_000, 0,-1,1,375_000, 0,-1,0,1_000_000, 1,0,0,1_250_000)
        val starts = mutableListOf<Long>()
        assertTrue(TileWalk.play(hand, path, {true}, { starts.add(hand.ns) }))
        assertEquals(listOf(0L, 250_000_000L, 375_000_000L, 1_000_000_000L), starts)
        assertTrue(hand.events.contains("250:start 0.0, -1.0 true"))
        assertTrue(hand.lifts.contains(Triple(375_000_000L,false,true)))
        assertEquals(Triple(1_250_000_000L,true,false), hand.lifts.last())
        assertTrue(hand.released)
    }

    @Test fun shortcutKeepsAContinuousFullDeflectionDiagonalBetweenStraightSteps() {
        val hand = FakeHand()
        val path = packet(0,-1,0,750_000, 1,-1,0,1_103_553, 1,0,0,1_853_553)
        val starts = mutableListOf<Long>()
        assertTrue(TileWalk.play(hand, path, {true}, { starts.add(hand.ns) }))
        assertEquals(listOf(0L, 750_000_000L, 1_104_000_000L), starts)
        val unit = 1.0 / Math.sqrt(2.0)
        assertTrue(hand.events.contains("750:continue $unit, -$unit false false"))
        assertEquals(1, hand.events.count { it.contains("start") })
        assertEquals(Triple(1_854_000_000L,true,false), hand.lifts.single())
        assertTrue(hand.released)
    }

    @Test fun shortLastTurnActuallyChangesDirectionAndJumpIsReleasedAtItsBoundary() {
        val hand = FakeHand()
        val path = packet(0,-1,1,200_000, 0,-1,0,350_000, 1,0,0,380_000)
        assertTrue(TileWalk.play(hand,path,{true},{}))
        assertTrue(hand.events.any { it.endsWith("continue 1.0, 0.0 true false") })
        assertEquals(Triple(380_000_000L, true, false), hand.lifts.last())
        assertTrue(hand.lifts.contains(Triple(200_000_000L, false, true)))
        assertTrue(hand.released)
    }

    @Test fun shortLegsKeepTheRecordedJoystickRampAndTurn() {
        val hand = FakeHand()
        val path = packet(0,-1,0,150_000, 1,0,0,240_000)
        assertTrue(TileWalk.play(hand,path,{true},{}))
        assertEquals(listOf("0","90","150","210"), hand.events.map { it.substringBefore(':') })
        assertEquals(Triple(240_000_000L,true,false),hand.lifts.single())
    }

    @Test fun noContactIsNotAnInstantReleaseAtTheOrigin() {
        val raw = FakeHand().apply { lag = 16_000_000L }
        val recorded = mutableListOf<Long>()
        val rec = RecordedHand(raw, { 0L }) { _, _, _, us -> recorded.add(us) }
        assertTrue(rec.fresh(doubleArrayOf(1.0,0.0),1.0,false,90L,false))
        rec.forget()
        assertEquals(listOf(0L,90_000L),recorded)
    }

    @Test fun refusedContinuationDoesNotExtendMovementThroughTheCallbackTimeout() {
        val raw = FakeHand()
        val recorded = mutableListOf<String>()
        val rec = RecordedHand(raw, { raw.contact }) { x, y, jump, us ->
            recorded.add("$x,$y $jump $us")
        }
        val forward = doubleArrayOf(0.0, -1.0)
        assertTrue(rec.fresh(forward, 1.0, true, 90, true))
        raw.ok = false
        raw.lag = 1_500_000_000L
        assertFalse(rec.cont(null, 100, false, false))
        assertEquals(1, rec.refused)
        repeat(2) { assertFalse(rec.fresh(forward, 1.0, false, 90, true)) }
        assertEquals(3, rec.refused)
        assertEquals(listOf("0,-1 true 0", "0,0 false 90000"), recorded)
        raw.ok = true
        raw.lag = 0L
        assertTrue(rec.fresh(forward, 1.0, false, 90, true))
        assertEquals(0, rec.refused)
    }

    @Test fun absentContactDoesNotExcuseTheFirstRejectedGesture() {
        val raw = FakeHand().apply { ok = false }
        val rec = RecordedHand(raw, { 0L }) { _, _, _, _ -> fail("no accepted input") }
        assertFalse(rec.fresh(null, 1.0, true, 90, true))
        assertEquals(1, rec.refused)
    }

    @Test fun releaseTimeDoesNotIncludeCallbackDelayTwice() {
        val raw = FakeHand().apply { lag = 18_000_000L }
        val recorded = mutableListOf<Long>()
        val rec = RecordedHand(raw, { 0L }) { _, _, _, us -> recorded.add(us) }
        assertTrue(rec.fresh(doubleArrayOf(1.0,0.0),1.0,false,90L,true))
        assertTrue(rec.cont(null,30L,true,false))
        assertEquals(listOf(0L,138_000L),recorded)
        assertEquals(156_000_000L,raw.ns)
    }

    @Test fun walkingAndJumpingLiftOnTheirOwnDeadlinesDespiteCallbackLag() {
        for (lag in listOf(0L,7L,12L,16L,22L)) {
            val hand = FakeHand().apply { this.lag = lag*1_000_000L }
            val path = packet(0,-1,1,340_000, 0,-1,0,660_000, 0,0,0,760_000, 1,0,0,1_160_000)
            assertTrue(TileWalk.play(hand,path,{true},{}))
            assertEquals(Triple(340_000_000L,false,true),hand.lifts.first())
            assertTrue(hand.lifts.contains(Triple(660_000_000L,true,false)))
            assertEquals(Triple(1_160_000_000L,true,false),hand.lifts.last())
            assertTrue(hand.released)
        }
    }

    @Test fun interruptionsReleaseTheHandAndNeverSendLateGestures() {
        val path = packet(1,0,0,400_000, 0,1,0,500_000)
        for (case in 0..2) {
            val hand = FakeHand().apply {
                if (case == 0) ok = false
                if (case == 1) lag = 600_000_000L
            }
            assertFalse(TileWalk.play(hand,path, { hand.ns < 75_000_000L || case != 2 },{}))
            assertTrue(hand.released)
            assertEquals(1,hand.events.size)
        }
    }

    @Test fun missedTurnIsNeverSentAfterAPauseAtTheBoundary() {
        for (delay in listOf(25L, 85L)) {
            val hand = FakeHand()
            val path = packet(0, -1, 0, 90_000, 1, -1, 0, if (delay == 25L) 110_000 else 300_000)
            assertFalse(TileWalk.play(hand, path, { true }, {
                if (it == 1) hand.ns += delay * 1_000_000
            }))
            assertEquals(1, hand.events.size)
            assertTrue(hand.released)
        }
    }

    @Test fun routesNeedVisibleGameButNoImageReader() {
        assertEquals(CaptureMode.ROUTE,CaptureMode.select(true,true,false,true))
        assertFalse(CaptureMode.ROUTE.frames)
        assertTrue(CaptureMode.ROUTE.running)
        assertEquals(CaptureMode.WAITING,CaptureMode.select(false,true,false,true))
        assertEquals(CaptureMode.ACTIVE,CaptureMode.select(true,true,false,false))
    }

    @Test fun samePixelRoundingAndFullDeflectionEvenAtTabletEdges() {
        val size = intArrayOf(2560,1600)
        val cx = StickRange.pixel(.0502, size[0]).toDouble()
        val cy = StickRange.pixel(.9203, size[1]).toDouble()
        assertEquals(128.0, cx, 0.0)
        assertEquals(1472.0, cy, 0.0)
        assertEquals(1599, StickRange.pixel(1.0, size[1]))
        val bottom = StickRange.goal(size,cx,cy,120.0,doubleArrayOf(0.0,1.0),1.0)!!
        assertEquals(1598.0,bottom[1],1e-6)
        val diagonal = StickRange.goal(size,cx,cy,145.0,doubleArrayOf(-1.0,1.0),1.0)!!
        assertEquals(cx - diagonal[0],diagonal[1] - cy,1e-6)
        assertTrue(Math.hypot(cx - diagonal[0], diagonal[1] - cy) >= 145)
        assertNull(StickRange.goal(size,cx,cy,145.0,doubleArrayOf(0.0,1.0),1.0))
    }
}
