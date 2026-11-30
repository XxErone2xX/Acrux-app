package com.acrux.mobile.core;

import java.util.ArrayList;
import java.util.List;

/**
 * 판매 버튼을 화면 색으로 찾기 (글자 읽기 없이) — 모바일은 선택지가 Roll 버튼 위에 겹쳐 그려져서 글자 읽기가 헷갈림
 *  · 대화 선택지: [Open Shop] 초록 · [Sell Fish] 파랑 · [Leave] 빨강 테두리 상자가 한 줄로 → 가운데 파랑 = Sell Fish
 *  · 상점: [Sell] 초록 바로 오른쪽에 [Sell All] 파랑 (같은 높이 · 비슷한 크기) → 파랑 = Sell All
 * 테두리 색 칸을 이어 붙여 상자로 만들고 (모양 · 크기 · 줄 맞춤) 으로 거름 — 화면 크기 · 비율이 달라도 비율로만 봄
 */
public final class Buttons {
    private Buttons() {}

    public static final int GREEN = 0, BLUE = 1, RED = 2;

    /** 테두리 색 → GREEN · BLUE · RED · -1 */
    static int cls(int r, int g, int b) {
        // 색상(hue) 으로 봄 — 어둡게 · 옅게 · 압축돼도 색상은 거의 그대로 (밝기 · 채도는 낮게 잡음)
        int mx = Math.max(r, Math.max(g, b)), mn = Math.min(r, Math.min(g, b)), d = mx - mn;
        if (mx < 50 || d < 18 || d < mx * 0.2) return -1;
        double h;
        if (mx == r) h = 60.0 * (((g - b) / (double) d) % 6);
        else if (mx == g) h = 60.0 * ((b - r) / (double) d + 2);
        else h = 60.0 * ((r - g) / (double) d + 4);
        if (h < 0) h += 360;
        if (h >= 85 && h <= 160) return GREEN;
        if (h >= 190 && h <= 250) return BLUE;
        if (h >= 335 || h <= 18) return d >= 40 ? RED : -1;
        return -1;
    }

    /** 상자: x1 y1 x2 y2 (px) · 칸 수 · 색 */
    public static final class Box {
        public int x1, y1, x2, y2, n, c;

        public int w() {
            return x2 - x1 + 1;
        }

        public int h() {
            return y2 - y1 + 1;
        }

        public double cx() {
            return (x1 + x2) / 2.0;
        }

        public double cy() {
            return (y1 + y2) / 2.0;
        }

        @Override
        public String toString() {
            return "c" + c + "[" + x1 + "," + y1 + "," + x2 + "," + y2 + "]";
        }
    }

    /** 영역 안의 색 상자들 (작은 조각은 이어 붙임) */
    public static List<Box> boxes(Img im, int x0, int y0, int x1, int y1) {
        int W = im.w;
        x0 = Math.max(0, x0);
        y0 = Math.max(0, y0);
        x1 = Math.min(im.w, x1);
        y1 = Math.min(im.h, y1);
        int w = x1 - x0, h = y1 - y0;
        List<Box> out = new ArrayList<>();
        if (w <= 2 || h <= 2) return out;
        byte[] m = new byte[w * h];
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                int k = (y0 + y) * W + x0 + x;
                m[y * w + x] = (byte) (cls(im.r[k], im.g[k], im.b[k]) + 1);
            }
        }
        int[] stack = new int[w * h];
        for (int i = 0; i < m.length; i++) {
            if (m[i] <= 0) continue;
            int c = m[i];
            Box b = new Box();
            b.c = c - 1;
            b.x1 = b.y1 = Integer.MAX_VALUE;
            int sp = 0;
            stack[sp++] = i;
            m[i] = -1;
            while (sp > 0) {
                int k = stack[--sp], x = k % w, y = k / w;
                b.n++;
                b.x1 = Math.min(b.x1, x);
                b.x2 = Math.max(b.x2, x);
                b.y1 = Math.min(b.y1, y);
                b.y2 = Math.max(b.y2, y);
                for (int dy = -1; dy <= 1; dy++) {
                    for (int dx = -1; dx <= 1; dx++) {
                        int nx = x + dx, ny = y + dy;
                        if (nx < 0 || ny < 0 || nx >= w || ny >= h) continue;
                        int q = ny * w + nx;
                        if (m[q] == c) {
                            m[q] = -1;
                            stack[sp++] = q;
                        }
                    }
                }
            }
            if (b.n < 6) continue;
            b.x1 += x0;
            b.x2 += x0;
            b.y1 += y0;
            b.y2 += y0;
            out.add(b);
        }
        // 같은 색 조각끼리 가까우면 이어 붙임 (테두리가 글자 · 그림자에 끊긴 경우)
        int gap = Math.max(2, im.w / 300);
        boolean merged = true;
        while (merged) {
            merged = false;
            for (int i = 0; i < out.size() && !merged; i++) {
                for (int j = i + 1; j < out.size(); j++) {
                    Box a = out.get(i), b = out.get(j);
                    if (a.c != b.c) continue;
                    if (b.x1 > a.x2 + gap || a.x1 > b.x2 + gap || b.y1 > a.y2 + gap || a.y1 > b.y2 + gap) continue;
                    a.x1 = Math.min(a.x1, b.x1);
                    a.y1 = Math.min(a.y1, b.y1);
                    a.x2 = Math.max(a.x2, b.x2);
                    a.y2 = Math.max(a.y2, b.y2);
                    a.n += b.n;
                    out.remove(j);
                    merged = true;
                    break;
                }
            }
        }
        return out;
    }

    /** 버튼처럼 생긴 상자 (가로로 긴 테두리 · 화면에 비해 알맞은 크기) */
    static List<Box> buttons(List<Box> all, Img im) {
        List<Box> out = new ArrayList<>();
        for (Box b : all) {
            double w = b.w(), h = b.h(), r = w / h;
            if (h < im.h * 0.012 || h < 6 || h > im.h * 0.16 || w < im.w * 0.025 || w > im.w * 0.3) continue;
            if (r < 1.6 || r > 9) continue;
            double fill = b.n / (w * h);
            if (fill > 0.75) continue;                  // 꽉 찬 색 덩어리 (그림 · 배경) 는 버튼 테두리가 아님
            out.add(b);
        }
        return out;
    }

    static boolean sameRow(Box a, Box b, Img im) {
        double hr = (double) a.h() / b.h();
        return Math.abs(a.cy() - b.cy()) <= Math.max(a.h(), b.h()) * 0.35 + im.h * 0.006 && hr > 0.6 && hr < 1.65;
    }

    /**
     * 초록 상자 g 의 줄에서, x 가 [from, to) 인 칸 중 파란 테두리가 있는 범위 → 상자 (없으면 null)
     * 파랑은 로블록스 바닥 · 하늘과 이어져 한 덩어리가 되기 쉬워서 상자 찾기 대신 '그 줄의 파란 칸' 으로 봄
     */
    static Box blueSpan(Img im, Box g, int from, int to) {
        return span(im, g, from, to, BLUE);
    }

    static Box span(Img im, Box g, int from, int to, int want) {
        from = Math.max(0, from);
        to = Math.min(im.w, to);
        int y1 = Math.max(0, g.y1), y2 = Math.min(im.h - 1, g.y2), n = to - from;
        if (n <= 4) return null;
        int[] col = new int[n];
        for (int x = from; x < to; x++) {
            int c = 0;
            for (int y = y1; y <= y2; y++) {
                int k = y * im.w + x;
                if (cls(im.r[k], im.g[k], im.b[k]) == want) c++;
            }
            col[x - from] = c;
        }
        // 위 · 아래 테두리 (열마다 파란 칸 2개 이상) 가 이어진 가장 긴 범위 (작은 틈은 넘어감)
        int bestA = -1, bestB = -1, a = -1, last = -1, skip = Math.max(3, g.w() / 12);
        for (int i = 0; i < n; i++) {
            if (col[i] >= 2) {
                if (a < 0 || i - last > skip) a = i;
                last = i;
                if (last - a > bestB - bestA) {
                    bestA = a;
                    bestB = last;
                }
            }
        }
        if (bestA < 0) return null;
        Box b = new Box();
        b.c = want;
        b.x1 = from + bestA;
        b.x2 = from + bestB;
        b.y1 = g.y1;
        b.y2 = g.y2;
        b.n = 0;
        for (int i = bestA; i <= bestB; i++) b.n += col[i];
        return b;
    }

    /** 대화 선택지 줄 → {Open Shop, Sell Fish, Leave} 또는 null — 초록 상자 → 오른쪽 파란 칸 → 그 오른쪽 빨간 칸 (아래쪽 60% 에서 찾음) */
    public static Box[] dialog(Img im) {
        List<Box> candidates = buttons(boxes(im, 0, (int) (im.h * 0.4), im.w, im.h), im);
        Box[] pair = dialog(im, candidates);
        return pair != null ? pair : dialogBlue(im, candidates);
    }

    static Box[] dialog(Img im, List<Box> bs) {
        Box[] best = null;
        double bestScore = 1e18;
        for (Box g : bs) {
            if (g.c != GREEN) continue;
            Box b = span(im, g, g.x2 + 1, g.x2 + (int) (g.w() * 1.9), BLUE);
            if (b == null || b.w() < g.w() * 0.5 || b.w() > g.w() * 1.6) continue;
            double gl = b.x1 - g.x2;
            if (gl > g.w() * 0.6) continue;
            // 빨강 [Leave] (테두리 일부가 Quick roll 글자에 가려도 칸으로 보면 잡힘)
            Box r = span(im, g, b.x2 + 1, b.x2 + (int) (g.w() * 1.9), RED);
            if (r == null || r.w() < g.w() * 0.3) continue;
            double gr = r.x1 - b.x2;
            if (gr > g.w() * 0.6) continue;
            double score = Math.abs(gl - gr);
            if (score < bestScore) {
                bestScore = score;
                best = new Box[]{g, b, r};
            }
        }
        return best;
    }

    /**
     * 대화 선택지 줄을 '줄 단위 색 띠' 로 찾기 (dialog 가 못 찾을 때) → {Open Shop, Sell Fish, Leave} 또는 null
     *  · dialog 는 초록 테두리를 상자로 먼저 찾는데, 테두리가 옆의 Auto roll 칸 테두리와 이어지거나 반투명으로 흐리면 상자가 틀어져서 못 찾았음
     *  · 여기선 아래쪽을 가로 띠로 훑어서, 띠 안에 초록 → 파랑 → 빨강 글자 · 테두리 칸이 왼쪽부터 차례로 비슷한 폭으로 있으면 선택지 줄로 봄
     */
    public static Box[] dialogRow(Img im) {
        int W = im.w, H = im.h;
        int y0 = (int) (H * 0.5), y1 = H, bh = Math.max(6, (int) (H * 0.05)), step = Math.max(2, bh / 3);
        if (y1 - y0 < bh) return null;
        byte[] cl = new byte[(y1 - y0) * W];
        for (int y = y0; y < y1; y++) {
            for (int x = 0; x < W; x++) {
                int k = y * W + x;
                // 선택지 글자 · 모서리는 밝고 채도가 높다. 반투명 배경에 비친 지형과 이펙트는 제외한다.
                int r = im.r[k], g = im.g[k], b = im.b[k];
                int c = -1;
                if (g >= 150 && g > r + 55 && g > b + 50) c = GREEN;
                else if (b >= 150 && g >= 85 && b > g + 30 && g > r + 35) c = BLUE;
                else if (r >= 150 && r > g + 65 && r > b + 45) c = RED;
                cl[(y - y0) * W + x] = (byte) c;
            }
        }
        Box[] best = null;
        double bestScore = 0;
        int[][] col = new int[3][W];
        for (int top = y0; top + bh <= y1; top += step) {
            for (int c = 0; c < 3; c++) java.util.Arrays.fill(col[c], 0);
            for (int y = top; y < top + bh; y++) {
                int o = (y - y0) * W;
                for (int x = 0; x < W; x++) {
                    int c = cl[o + x];
                    if (c >= 0) col[c][x]++;
                }
            }
            List<int[]> gr = runs(col[GREEN], W), bl = runs(col[BLUE], W), rd = runs(col[RED], W);
            for (int[] g : gr) {
                int gw = g[1] - g[0] + 1;
                if (gw < W * 0.04 || gw > W * 0.3) continue;
                for (int[] b : bl) {
                    int bw = b[1] - b[0] + 1, gap1 = b[0] - g[1];
                    if (gap1 < 0 || gap1 > gw * 0.6 || bw < gw * 0.45 || bw > gw * 1.8) continue;
                    for (int[] r : rd) {
                        int rw = r[1] - r[0] + 1, gap2 = r[0] - b[1];
                        if (gap2 < 0 || gap2 > gw * 0.6 || rw < gw * 0.3 || rw > gw * 1.8) continue;
                        // 세 칸 사이 간격이 비슷해야 함 (한 줄에 고르게 놓인 버튼)
                        if (Math.abs(gap1 - gap2) > Math.max(gw * 0.35, W * 0.02)) continue;
                        double mid = (b[0] + b[1]) * 0.5;
                        if (Math.abs(mid - W * 0.5) > bw * 0.35) continue;
                        double score = g[2] + b[2] + r[2];
                        if (score > bestScore) {
                            bestScore = score;
                            best = new Box[]{box(g, top, bh, GREEN), box(b, top, bh, BLUE), box(r, top, bh, RED)};
                        }
                    }
                }
            }
        }
        if (best == null || bestScore < bh * W * 0.01) return null;
        // 파란 칸의 실제 위아래 (띠보다 정확히 · 버튼 가운데를 누르려고)
        Box b = best[1];
        int ya = -1, yb = -1;
        for (int y = Math.max(y0, b.y1 - bh); y < Math.min(y1, b.y2 + bh); y++) {
            int n = 0, o = (y - y0) * W;
            for (int x = b.x1; x <= b.x2; x++) if (cl[o + x] == BLUE) n++;
            if (n >= Math.max(2, b.w() / 40)) {
                if (ya < 0) ya = y;
                yb = y;
            }
        }
        if (ya >= 0 && yb - ya <= bh * 2.5) {
            b.y1 = ya;
            b.y2 = yb;
        }
        return best;
    }

    /** 열마다 센 수 → 이어진 범위들 {시작, 끝, 합} (열에 2칸 이상 · 작은 틈은 넘어감) */
    static List<int[]> runs(int[] col, int W) {
        List<int[]> out = new ArrayList<>();
        int skip = Math.max(3, W / 36), a = -1, last = -1, sum = 0;
        for (int x = 0; x < W; x++) {
            if (col[x] < 2) continue;
            if (a >= 0 && x - last > skip) {
                out.add(new int[]{a, last, sum});
                a = -1;
            }
            if (a < 0) {
                a = x;
                sum = 0;
            }
            last = x;
            sum += col[x];
        }
        if (a >= 0) out.add(new int[]{a, last, sum});
        return out;
    }

    static Box box(int[] run, int top, int bh, int c) {
        Box b = new Box();
        b.x1 = run[0];
        b.x2 = run[1];
        b.y1 = top;
        b.y2 = top + bh - 1;
        b.n = run[2];
        b.c = c;
        return b;
    }

    /** 밝은 초록 (버튼 테두리 · 글자 · 연한 초록 Sell 글자도) — 상점 창에 비친 어두운 잔디는 빼려고 밝기를 높게 */
    static boolean brightGreen(int r, int g, int b) {
        int mx = Math.max(r, Math.max(g, b)), mn = Math.min(r, Math.min(g, b));
        return g == mx && mx >= 140 && g - Math.max(r, b) >= 30 && cls(r, g, b) == GREEN;
    }

    /** span 과 같은데 밝고 진한 초록만 셈 */
    static Box greenSpan(Img im, Box row, int from, int to) {
        from = Math.max(0, from);
        to = Math.min(im.w, to);
        int y1 = Math.max(0, row.y1), y2 = Math.min(im.h - 1, row.y2), n = to - from;
        if (n <= 4) return null;
        int[] col = new int[n];
        for (int x = from; x < to; x++) {
            int c = 0;
            for (int y = y1; y <= y2; y++) {
                int k = y * im.w + x;
                if (brightGreen(im.r[k], im.g[k], im.b[k])) c++;
            }
            col[x - from] = c;
        }
        // 버튼 오른쪽 끝에서 가까운 이어진 범위 (잔디가 멀리 있어도 바로 옆 버튼만)
        int skip = Math.max(3, (int) (row.w() * 0.35)), b = -1, a = -1, last = -1;   // 테두리와 글자 사이 빈 칸은 넘어감
        for (int i = n - 1; i >= 0; i--) {
            if (col[i] < 2) continue;
            if (b < 0) b = a = last = i;
            else if (last - i <= skip) a = last = i;
            else break;
        }
        if (b < 0) return null;
        Box out = new Box();
        out.c = GREEN;
        out.x1 = from + a;
        out.x2 = from + b;
        out.y1 = row.y1;
        out.y2 = row.y2;
        return out;
    }

    /**
     * 대화 선택지를 파란 [Sell Fish] 부터 찾기 (dialog 가 못 찾을 때) → {Open Shop(없으면 null), Sell Fish, Leave} 또는 null
     *  · 잔디 위에서는 초록 [Open Shop] 테두리가 잔디와 한 덩어리가 돼서 초록 상자를 못 찾았음 (판매 템플릿 1 · 2 · 3 이 전부 그랬음)
     *  · 파란 상자 → 오른쪽에 빨간 [Leave] · 왼쪽에 밝은 초록 [Open Shop] (있으면) · 초록이 안 보이면 화면 가운데에 있어야 함 (선택지 줄은 늘 가운데)
     */
    private static Box[] dialogBlue(Img im, List<Box> bs) {
        Box[] best = null;
        double bestScore = 1e18;
        for (Box b : bs) {
            if (b.c != BLUE) continue;
            int bw = b.w();
            Box r = span(im, b, b.x2 + 1, b.x2 + (int) (bw * 1.9), RED);
            if (r == null || r.w() < bw * 0.3 || r.w() > bw * 1.8) continue;
            double gr = r.x1 - b.x2;
            if (gr > bw * 0.6) continue;
            Box g = greenSpan(im, b, b.x1 - (int) (bw * 1.9), b.x1 - 1);
            double gl = g == null ? -1 : b.x1 - g.x2;
            boolean gOk = g != null && g.w() >= bw * 0.4 && gl <= bw * 0.6 && Math.abs(gl - gr) <= Math.max(bw * 0.35, im.w * 0.02);
            double off = Math.abs(b.cx() - im.w / 2.0);
            if (!gOk && off > im.w * 0.05) continue;
            double score = (gOk ? 0 : im.w) + off + (gOk ? Math.abs(gl - gr) : 0);
            if (score < bestScore) {
                bestScore = score;
                best = new Box[]{gOk ? g : null, b, r};
            }
        }
        return best;
    }

    /**
     * 상점 [Sell All] 을 파란 상자부터 찾기 (shop 이 못 찾을 때) → {Sell, Sell All} 또는 null
     * 잔디 위에서는 상점 창이 반투명이라 초록 [Sell] 테두리가 비친 잔디와 한 덩어리가 됨 → 파란 상자 + 왼쪽 바로 옆 밝은 초록
     */
    private static Box[] shopBlue(Img im, List<Box> bs) {
        Box[] best = null;
        double bestScore = 1e18;
        for (Box b : bs) {
            if (b.c != BLUE) continue;
            // [Sell All] 은 상점 창 왼쪽 칸 아래 (템플릿 4개 모두 가로 0.35 · 세로 0.74 근처)
            if (b.cx() > im.w * 0.5 || b.cx() < im.w * 0.2 || b.cy() < im.h * 0.6 || b.cy() > im.h * 0.9) continue;
            int bw = b.w(), from = Math.max(0, b.x1 - (int) (bw * 1.15)), n = b.x1 - from;
            if (n < 8) continue;
            // 왼쪽 바로 옆 [Sell]: 밝은 초록 테두리 · 글자가 드문드문 (꽉 찬 초록 = 잔디)
            int cols = 0, near = 0;
            for (int x = from; x < b.x1; x++) {
                int c = 0;
                for (int y = b.y1; y <= b.y2; y++) {
                    int k = y * im.w + x;
                    if (brightGreen(im.r[k], im.g[k], im.b[k])) c++;
                }
                if (c >= 2) {
                    cols++;
                    if (x >= b.x1 - bw * 0.3) near++;
                }
            }
            double frac = (double) cols / n;
            if (cols < 3 || frac > 0.7 || near == 0) continue;
            Box r = span(im, b, b.x2 + 1, b.x2 + (int) (bw * 1.9), RED);
            if (r != null && r.w() >= bw * 0.3 && r.x1 - b.x2 <= bw * 0.6) continue;        // 대화 선택지 줄
            Box g = new Box();
            g.c = GREEN;
            g.x1 = from;
            g.x2 = b.x1 - 1;
            g.y1 = b.y1;
            g.y2 = b.y2;
            double score = Math.abs(b.cx() - im.w * 0.35) + Math.abs(b.cy() - im.h * 0.745);
            if (score < bestScore) {
                bestScore = score;
                best = new Box[]{g, b};
            }
        }
        return best;
    }

    /** 상점 [Sell] · [Sell All] → {Sell, Sell All} 또는 null */
    public static Box[] shop(Img im) {
        List<Box> bs = buttons(boxes(im, 0, (int) (im.h * 0.3), im.w, im.h), im);
        Box[] best = null;
        double bestScore = 1e18;
        for (Box g : bs) {
            if (g.c != GREEN) continue;
            // 상점의 [Sell] 은 가운데 창 왼쪽 칸 아래 (오른쪽 위 순위표 · Acrux 창의 초록 · 파랑이 아님)
            if (g.cx() > im.w * 0.6 || g.cx() < im.w * 0.08 || g.cy() < im.h * 0.45) continue;
            Box b = blueSpan(im, g, g.x2 + 1, g.x2 + (int) (g.w() * 1.8));
            if (b == null) continue;
            // 그 오른쪽에 빨강 [Leave] 가 있으면 대화 선택지 ([Open Shop] · [Sell Fish]) — 상점이 아님
            Box r = span(im, g, b.x2 + 1, b.x2 + (int) (g.w() * 1.9), RED);
            if (r != null && r.w() >= g.w() * 0.3 && r.x1 - b.x2 <= g.w() * 0.6) continue;
            double gap = b.x1 - g.x2, wr = (double) g.w() / b.w();
            if (gap > g.w() * 0.4 || wr < 0.6 || wr > 1.65) continue;
            double score = Math.abs(gap) + Math.abs(g.w() - b.w());
            if (score < bestScore) {
                bestScore = score;
                best = new Box[]{g, b};
            }
        }
        return best != null ? best : shopBlue(im, bs);
    }

    /** 하단 Sell / Sell All 쌍과 대칭인 상단 모서리에서 실제 X 획을 찾는다. */
    static double[] shopClose(Img im, Box sellAll) {
        int w = sellAll.w();
        double x = im.w - sellAll.cx() + w * 1.4, y = im.h - sellAll.cy();
        int x0 = Math.max(0, (int) (x - w * 0.45)), x1 = Math.min(im.w, (int) (x + w * 0.45));
        int y0 = Math.max(0, (int) (y - w * 0.45)), y1 = Math.min(im.h, (int) (y + w * 0.45));
        if (x1 <= x0 || y1 <= y0) return null;
        Img corner = im.crop(x0, y0, x1, y1);
        double[] best = null;
        double distance = Double.POSITIVE_INFINITY;
        for (double[] hit : Vision.diagonalCrosses(corner, Math.max(4, w * 0.075), w * 0.27)) {
            double dx = x0 + hit[0] - x, dy = y0 + hit[1] - y;
            if (dx * dx + dy * dy < distance) {
                distance = dx * dx + dy * dy;
                best = SellText.r((x0 + hit[0]) / im.w, (y0 + hit[1]) / im.h);
            }
        }
        return best;
    }

    /** Confirmation dialog: centered pair of equally sized green and red controls. */
    public static double[][] confirmPair(Img im) {
        return confirmPair(im, null);
    }

    static double[][] confirmPair(Img im, double[] savedSell) {
        List<Box> candidates = buttons(boxes(im, im.w / 5, im.h / 2, im.w * 4 / 5, im.h * 7 / 10), im);
        for (Box sell : candidates) {
            if (sell.c != GREEN || sell.cx() >= im.w / 2 || sell.w() < im.w * 0.075) continue;
            for (Box cancel : candidates) {
                if (cancel.c != RED || cancel.cx() <= im.w / 2 || !sameRow(sell, cancel, im)) continue;
                double gap = cancel.x1 - sell.x2;
                if (gap < 0 || gap > sell.w() * 0.4 || Math.abs(cancel.w() - sell.w()) > sell.w() * 0.25) continue;
                double offCenter = Math.abs((sell.cx() + cancel.cx()) / 2 - im.w / 2);
                boolean atSaved = savedSell != null && Math.abs(sell.cx() - savedSell[0] * im.w) <= sell.w() * 0.35
                        && Math.abs(sell.cy() - savedSell[1] * im.h) <= sell.h() * 0.5;
                if (offCenter > sell.w() * 0.22 && !atSaved) continue;
                return new double[][]{center(sell, im), center(cancel, im)};
            }
        }
        return null;
    }

    /** 상자 가운데 (화면 비율) */
    public static double[] center(Box b, Img im) {
        return new double[]{SellText.r4(b.cx() / im.w), SellText.r4(b.cy() / im.h)};
    }
}
