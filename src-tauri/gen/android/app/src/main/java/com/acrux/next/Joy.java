package com.acrux.next;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.graphics.Path;
import android.os.Handler;
import android.os.HandlerThread;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

/**
 * 손가락 두 개 (조이스틱 · 점프 버튼) 를 따로따로 누르고 · 끌고 · 꾹 누르고 있기 (접근성 터치 · Shizuku 없이)
 *  · 조이스틱 손가락: 가운데를 누르고 원하는 방향으로 끌어서 계속 누르고 있음 (끄는 거리 = 반지름 × 1.35 · 판 밖이어도 최대 속도)
 *  · 점프 손가락: 점프 버튼을 누르고 있음 (꾹 누르면 로블록스는 계속 뜀) → 떼라고 할 때 뗌
 *  · 계속 누르는 건 '이어지는 터치' (continueStroke) 를 짧게 (0.06 ~ 0.1초) 계속 이어 붙임 — 두 손가락을 같은 터치로 함께 이어 감
 *  · 새 손가락을 더해야 할 때 (조이스틱을 누르는 중에 점프 시작 등) 는 '이어지는 터치' 에 새 손가락을 섞으면 로블록스가 안 받음
 *    → 지금 누르고 있어야 하는 손가락 전부를 새 터치로 다시 시작 (조이스틱은 가운데부터 다시 끌기 · 끊김은 한 프레임 정도)
 *  · 언제 누르고 뗄지는 core/Pilot 이 정함 — 여기는 터치를 보내는 손
 * 주의: 접근성 터치는 한 번에 하나 — 이 밖에서 다른 탭을 보내면 지금 손가락들이 떨어짐 (다음 조각에서 다시 누름)
 */
final class Joy {
    private Joy() {}

    static volatile long userDownAt;
    static volatile long lastDownAt;
    private static Handler cb;

    private static synchronized Handler callbacks() {
        if (cb == null) {
            HandlerThread ht = new HandlerThread("acrux-joy-cb", android.os.Process.THREAD_PRIORITY_DISPLAY);
            ht.start();
            cb = new Handler(ht.getLooper());
        }
        return cb;
    }

    private static final int COMPLETED = -1;

    /** Return the outcome of this dispatch only. A late callback cannot change the next one. */
    private static int send(TapService owner, List<GestureDescription.StrokeDescription> strokes, long ms) {
        TapService t = TapService.Companion.getCurrent();
        if (t != owner) return TapService.DISCONNECTED;
        if (strokes.isEmpty()) return TapService.INVALID;
        GestureDescription.Builder gb = new GestureDescription.Builder();
        for (GestureDescription.StrokeDescription s : strokes) gb.addStroke(s);
        Semaphore done = new Semaphore(0);
        boolean[] ok = {false};
        boolean sent;
        try {
            sent = t.dispatchGesture(gb.build(), new AccessibilityService.GestureResultCallback() {
                @Override
                public void onCompleted(GestureDescription g) {
                    ok[0] = true;
                    done.release();
                }

                @Override
                public void onCancelled(GestureDescription g) {
                    done.release();
                }
            }, callbacks());
        } catch (RuntimeException e) {
            return TapService.INVALID;
        }
        if (!sent) return TapService.REFUSED;
        try {
            if (!done.tryAcquire(ms + 1500, TimeUnit.MILLISECONDS)) return TapService.TIMED_OUT;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return TapService.CANCELLED;
        }
        return ok[0] ? COMPLETED : TapService.CANCELLED;
    }

    static Path line(double x0, double y0, double x1, double y1) {
        Path p = new Path();
        p.moveTo((float) x0, (float) y0);
        p.lineTo((float) x1, (float) y1);
        return p;
    }

    /** 터치를 보내는 손 (Pilot 이 부름 · 한 번에 한 스레드만) */
    static final class H implements Pilot.Hand {
        private final TapService owner;
        private final int generation;
        private final int[] display;
        private final double cx, cy, r;
        private final float jx, jy;

        H(TapService service, int token, int[] size, int x, int y, int edgeX, int edgeY,
          int jumpX, int jumpY) {
            owner = service;
            generation = token;
            cx = x;
            cy = y;
            display = size;
            r = Math.hypot(edgeX - cx, edgeY - cy);
            jx = jumpX;
            jy = jumpY;
        }

        GestureDescription.StrokeDescription stick, jumpF;
        double px, py, qx, qy;               // 조이스틱 손가락 · 점프 손가락 지금 자리
        boolean wig;
        int failure = TapService.CANCELLED;
        private boolean clear(double x, double y) {
            if (owner.safePoint((float) x, (float) y)) return true;
            failure = TapService.OVERLAP;
            return false;
        }

        @Override
        public boolean ready(boolean needStick) {
            TapService service = TapService.Companion.getCurrent();
            return service == owner && service.getGameVisible() && Native.inputCurrent(generation) && (!needStick || r > 0);
        }

        @Override
        public boolean fresh(double[] dir, double frac, boolean jump, long ms, boolean keep) {
            failure = TapService.CANCELLED;
            if (!ready(dir != null)) return false;
            failure = TapService.INVALID;
            ms = Math.max(1, ms);
            List<GestureDescription.StrokeDescription> g = new ArrayList<>();
            GestureDescription.StrokeDescription ns = null, nj = null;
            double gx = cx, gy = cy;
            float bx = jx, by = jy;
            if (dir != null) {
                double[] to = StickRange.goal(display, cx, cy, r, dir, frac);
                if (to == null) return false;
                gx = to[0];
                gy = to[1];
                if (!clear(cx, cy) || !clear(gx, gy)) return false;
                ns = new GestureDescription.StrokeDescription(line(cx, cy, gx, gy), 0, ms, keep);      // 가운데를 누르고 그 방향으로 끌기
                g.add(ns);
            }
            if (jump) {
                if (bx < 0 || by < 0 || bx + 2 >= display[0] || by >= display[1] || !clear(bx, by)) return false;
                long st = dir != null ? Math.min(30, ms / 3) : 0;                                       // 조이스틱이 먼저 닿은 뒤
                nj = new GestureDescription.StrokeDescription(line(bx, by, bx + 1, by), st, Math.max(1, ms - st), keep);
                g.add(nj);
            }
            stick = null;
            jumpF = null;
            failure = send(owner, g, ms);
            if (failure != COMPLETED) return false;
            if (keep) {
                stick = ns;
                jumpF = nj;
                px = gx;
                py = gy;
                qx = bx + 1;
                qy = by;
            }
            return true;
        }

        @Override
        public boolean cont(double[] dir, long ms, boolean liftStick, boolean liftJump) {
            failure = TapService.CANCELLED;
            if (!ready(false)) { liftStick = true; liftJump = true; ms = 1; }
            if (stick == null && jumpF == null) return false;
            failure = TapService.INVALID;
            ms = Math.max(1, ms);
            List<GestureDescription.StrokeDescription> g = new ArrayList<>();
            GestureDescription.StrokeDescription ns = null, nj = null;
            double nx = px, ny = py, mx = qx;
            if (stick != null) {
                // The last continued stroke can turn and lift at its end.
                if (dir != null) {
                    double[] to = StickRange.goal(display, cx, cy, r, dir, 1);
                    if (to == null) return false;
                    nx = to[0];
                    ny = to[1];
                    if (!clear(nx, ny)) return false;
                } else {
                    nx = px + (wig ? -1 : 1);                                    // 그 자리 (1px 흔들기 · 이어지는 터치는 움직임이 있어야 함)
                }
                ns = stick.continueStroke(line(px, py, nx, ny), 0, ms, !liftStick);
                g.add(ns);
            }
            if (jumpF != null) {
                mx = qx + (wig ? -1 : 1);
                nj = jumpF.continueStroke(line(qx, qy, mx, qy), 0, ms, !liftJump);
                g.add(nj);
            }
            wig = !wig;
            failure = send(owner, g, ms);
            if (failure != COMPLETED) {
                stick = null;
                jumpF = null;
                return false;
            }
            stick = liftStick ? null : ns;
            jumpF = liftJump ? null : nj;
            px = nx;
            py = ny;
            qx = mx;
            return true;
        }

        @Override
        public void forget() {
            if (stick != null || jumpF != null) cont(null, 1, true, true);
            stick = null;
            jumpF = null;
        }

        @Override
        public long nanos() {
            return System.nanoTime();
        }

        @Override
        public void sleepUntil(long at) {
            while (!Thread.currentThread().isInterrupted()) {
                long left = at - System.nanoTime();
                if (left <= 0) return;
                java.util.concurrent.locks.LockSupport.parkNanos(left);
            }
        }

        @Override
        public long userDown() {
            long u = userDownAt;
            return u != 0 && System.nanoTime() - u < 600_000_000L ? u : 0;
        }
    }

}
