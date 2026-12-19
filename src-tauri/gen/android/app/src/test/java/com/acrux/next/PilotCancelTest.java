package com.acrux.next;

import static org.junit.Assert.*;
import org.junit.Test;

public class PilotCancelTest {
    private static class Hand implements Pilot.Hand {
        int starts, releases;
        public boolean ready(boolean stick) { return true; }
        public boolean fresh(double[] dir, double frac, boolean jump, long ms, boolean keep) {
            starts++;
            return true;
        }
        public boolean cont(double[] dir, long ms, boolean liftStick, boolean liftJump) {
            assertTrue(liftStick && liftJump);
            releases++;
            return true;
        }
        public void forget() {}
        public long nanos() { return 1L; }
        public void sleepUntil(long nanos) {}
        public long userDown() { return 0L; }
    }

    @Test public void pauseDropsQueuedJumpEvenBeforeItStarts() {
        Hand hand = new Hand();
        Pilot pilot = new Pilot(hand);
        pilot.set(new double[]{0, -1});
        pilot.jump(true);
        pilot.jump(false);
        pilot.cancel();
        assertFalse(pilot.step());
        assertEquals(0, hand.starts);
    }

    @Test public void pauseReleasesBothHeldTouchesAndWaitsForNewInput() {
        Hand hand = new Hand();
        Pilot pilot = new Pilot(hand);
        pilot.set(new double[]{-1, 0});
        pilot.jump(true);
        assertTrue(pilot.step());
        pilot.cancel();
        assertTrue(pilot.step());
        assertTrue(pilot.idle());
        assertFalse(pilot.step());
        assertEquals(1, hand.releases);
        assertEquals(1, hand.starts);
        pilot.set(new double[]{1, 0});
        assertTrue(pilot.step());
        assertEquals(2, hand.starts);
    }
}
