package com.acrux.next;

/** 경로 탐색 중 방향 패드와 점프 버튼의 실시간 터치를 처리한다. */
public final class Pilot {
    public interface Hand {
        /** 터치를 보낼 수 있나 (stick: 조이스틱 위치도 있어야 함) */
        boolean ready(boolean stick);

        /**
         * 새 터치: 조이스틱 손가락을 가운데에서 dir 쪽으로 frac (0 ~ 1) 만큼 ms 동안 끌기 (dir null = 없음) · jump = 점프 버튼도 누름
         * keep = 끝나도 누르고 있음 (false 면 끝에서 뗌) · 끝까지 갔으면 true (끊기면 false · 손가락 다 떨어짐)
         */
        boolean fresh(double[] dir, double frac, boolean jump, long ms, boolean keep);

        /** 누르고 있는 손가락을 ms 동안 이어 감 (dir != null 이면 조이스틱을 그쪽으로 옮김) · 끝에서 뗄 손가락 · 끊기면 false */
        boolean cont(double[] dir, long ms, boolean liftStick, boolean liftJump);

        /** 손가락이 다 떨어진 걸로 (사람이 화면을 눌러서 끊김) */
        void forget();

        long nanos();

        void sleepUntil(long nanos);

        /** 사람 손가락이 기록용 패드에 닿아 있으면 닿은 시각 (nanos) · 아니면 0 */
        long userDown();
    }

    public static final long START_MS = 90, MOVE_MS = 60, HOLD_MS = 100, JUMP_MIN_MS = 150, MIN_MS = 15;
    static final long MS = 1_000_000L;

    final Hand hand;
    final Object lock = new Object();
    double tx, ty;
    boolean want, wantJump;
    int jumpAsked, jumpDone;
    long jumpUntil;
    volatile boolean hs, hj;              // 지금 닿아 있는 손가락 (조이스틱 · 점프)
    double fx, fy;                        // 조이스틱 손가락이 가 있는 방향
    public volatile boolean holding;
    public volatile int jumpFallbacks;

    public Pilot(Hand hand) {
        this.hand = hand;
    }

    // ---------------------------------------------------------------- 바로 하기
    public void set(double[] d) {
        synchronized (lock) {
            if (d == null) {
                want = false;
            } else {
                tx = d[0];
                ty = d[1];
                want = true;
            }
            lock.notifyAll();
        }
    }

    public void jump(boolean down) {
        synchronized (lock) {
            if (down && !wantJump) jumpAsked++;
            wantJump = down;
            lock.notifyAll();
        }
    }

    /** Cancel a latched direction, queued jump and minimum jump hold together. */
    public void cancel() {
        synchronized (lock) {
            want = wantJump = false;
            jumpDone = jumpAsked;
            jumpUntil = 0;
            lock.notifyAll();
        }
    }

    public boolean idle() {
        return !hs && !hj;
    }

    public void run() {
        while (true) {
            boolean did;
            try {
                did = step();
            } catch (RuntimeException e) {
                did = false;
                hs = hj = holding = false;
                hand.forget();
                synchronized (lock) {
                    want = wantJump = false;
                    jumpDone = jumpAsked;
                }
            }
            if (did) continue;
            synchronized (lock) {
                if (!want && !wantJump && jumpAsked == jumpDone && !hs && !hj) {
                    try {
                        lock.wait(5000);
                    } catch (InterruptedException e) {
                        return;
                    }
                }
            }
        }
    }

    /** 터치 조각 하나 (할 일이 없으면 false) */
    public boolean step() {
        boolean ws, wj;
        double dx, dy;
        int asked;
        synchronized (lock) {
            wj = wantJump || jumpAsked != jumpDone || (hj && hand.nanos() < jumpUntil);
            ws = want;
            dx = tx;
            dy = ty;
            asked = jumpAsked;
            if (!ws && !wj && !hs && !hj) return false;
        }
        if (!hand.ready(ws)) {
            hs = hj = holding = false;
            hand.forget();
            synchronized (lock) {
                want = wantJump = false;
                jumpDone = jumpAsked;
            }
            return true;
        }
        long ud = hand.userDown();
        if (ud != 0) {
            // 사람 손가락이 패드에 닿아 있는 동안은 안드로이드가 대신 누르던 터치를 끊음 → 뗄 때까지 기다렸다가 한 번에 다시 누름
            if (hs || hj) {
                hs = hj = holding = false;
                hand.forget();
            }
            hand.sleepUntil(hand.nanos() + 4 * MS);
            return true;
        }
        if ((ws && !hs) || (wj && !hj)) {
            // 새 손가락이 필요 → 누르고 있어야 하는 손가락 전부를 새 터치로 다시 시작
            boolean ok = hand.fresh(ws ? new double[]{dx, dy} : null, 1, wj, START_MS, true);
            long te = hand.nanos();
            if (ok) {
                hs = ws;
                hj = wj;
                fx = dx;
                fy = dy;
                if (wj) {
                    synchronized (lock) {
                        if (jumpDone != asked) {
                            jumpDone = asked;
                            jumpUntil = te + (JUMP_MIN_MS - (START_MS - 30)) * MS;
                        }
                    }
                }
            } else {
                hs = hj = false;
                if (wj) jumpFallbacks++;
                hand.sleepUntil(te + 15 * MS);
            }
            holding = hs;
            return true;
        }
        // 이어 가기: 손가락마다 그대로 · 움직임 · 떼기
        boolean moving = hs && ws && Math.hypot(dx - fx, dy - fy) > 0.02;
        long ms = moving ? MOVE_MS : HOLD_MS;
        if (!ws && !wj) ms = 30;
        boolean ls = hs && !ws, lj = hj && !wj;
        boolean ok = hand.cont(moving ? new double[]{dx, dy} : null, ms, ls, lj);
        long te = hand.nanos();
        if (ok) {
            if (moving) {
                fx = dx;
                fy = dy;
            }
            if (ls) hs = false;
            if (lj) hj = false;
        } else {
            hs = hj = false;
            hand.sleepUntil(te + 10 * MS);
        }
        holding = hs;
        return true;
    }
}
