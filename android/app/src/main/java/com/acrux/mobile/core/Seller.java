package com.acrux.mobile.core;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * 물고기 판매 — PC 버전 sell.py 의 Seller · autocal 을 그대로 옮김
 *   기준 장소 → 판매 장소 길 → 카메라 정렬 → 대화 버튼 (E) 탭 → 대화 넘기기 → [Sell Fish]
 *   → (첫 칸 → Sell All → 확인 Sell) 을 확인창이 안 뜰 때까지 반복 → X 로 상점 닫기 → 기준 장소 → 낚시 장소 지점들
 * 첫 칸을 누른 뒤 Sell All 에 확인창이 세 번 연속 안 뜨면 판매를 마침
 * 모바일: 버튼은 전부 손가락 탭 (씹히면 짧게 · 길게 바꿔서 다시)
 */
public final class Seller {
    public static final String[][] KEYS = {{"dialog_pos", "대화창"}, {"sell_fish_pos", "Sell Fish 버튼"}, {"first_fish_pos", "첫 번째 물고기 칸"},
            {"sell_all_pos", "Sell All 버튼"}, {"confirm_sell_pos", "확인 Sell 버튼"}, {"shop_close_pos", "상점 닫기 X"}};
    /** 직접 지정하는 위치: 판매 장소에 도착했을 때 화면에 뜨는 대화 버튼 (PC 의 E) */
    public static final String[][] TALK = {{"talk_btn", "대화 버튼 (E)"}};
    static final double[] CONFIRM_AREA = {0.18, 0.25, 0.82, 0.73};
    static final double[] DIALOG_AREA = {0.0, 0.4, 1.0, 1.0};

    final Fisher.Screen scr;
    final Mover mv;
    final Mover.Ocr ocr;
    final Map<String, double[]> pos;          // 판매 위치 (판매 보정)
    final Route sellRoute, fishRoute;
    final Fisher.Out out;
    public Runnable onSold;
    public int sellMax = 100;
    public double sellDelay = 0;
    /** 선택지가 떠오르는 중일 수 있어서 대화창을 다시 누르기 전에 기다리는 시간 (초) */
    static final double SKIP_PATIENCE = 1.2;

    public Seller(Fisher.Screen scr, Mover mv, Mover.Ocr ocr, Map<String, double[]> pos, Route sellRoute, Route fishRoute, Fisher.Out out) {
        this.scr = scr;
        this.mv = mv;
        this.ocr = ocr;
        this.pos = pos;
        this.sellRoute = sellRoute;
        this.fishRoute = fishRoute;
        this.out = out;
    }

    /** 대화 버튼 기본 = 화면 가운데 (Captain Flarg 앞에 서면 대화 버튼이 캐릭터 위 · 화면 가운데에 뜸) */
    static final double[] TALK_DEFAULT = {0.5, 0.5};

    double[] p(String k) {
        double[] v = pos.get(k);
        return v == null && "talk_btn".equals(k) ? TALK_DEFAULT : v;
    }

    /** 낚시 장소로 못 가는 이유 (null = 갈 수 있음) */
    public String fishMissing() {
        String m = mv.baseMissing();
        if (m != null) return m;
        if (fishRoute == null || fishRoute.isEmpty()) return "낚시 장소 길이 없음 (Acrux 창 → 낚시 장소 길 기록)";
        return null;
    }

    /** 판매를 못 하는 이유 (null = 팔 수 있음) */
    public String missing() {
        List<String> miss = new ArrayList<>();
        for (String[] k : KEYS) if (!pos.containsKey(k[0])) miss.add(k[1]);
        if (!miss.isEmpty()) return "판매 자동 보정 필요: " + String.join(", ", miss) + " (Acrux 창 → 판매 자동 보정)";
        String m = mv.baseMissing();
        if (m != null) return m;
        if (sellRoute == null || sellRoute.isEmpty()) return "물고기 판매 장소 길이 없음 (Acrux 창 → 판매 장소 길 기록)";
        if (sellRoute.jumps() > 0 && !mv.base.containsKey("jump_btn")) return "먼저 지정 필요: 점프 버튼 (Acrux 창 → 조이스틱 → 점프 버튼) — 판매 장소 길에 점프가 있음";
        return fishMissing();
    }

    public void goFish() {
        mv.goPlace("낚시 장소", fishRoute);
    }

    /**
     * Sell/Cancel together identify the modal. After a Sell tap, require the shop to reappear
     * on two observations before counting the sale. An unreadable screen is never a retry target.
     */
    private double[] waitForSaleScreen(double timeout, boolean afterSell) {
        long end = System.nanoTime() + (long) (timeout * 1e9);
        boolean sawShop = false;
        boolean checkedNative = false;
        boolean finalObservation = false;
        while (true) {
            int w = scr.width(), h = scr.height();
            int step = Math.max(1, w / 720);
            Img image = scr.grabStep(0, 0, w, h, step);
            double[] saved = p("confirm_sell_pos");
            double[][] pair = image == null ? null : Buttons.confirmPair(image, saved);
            if (pair != null) return pair[0];

            List<SellText.Box> boxes = ocr.read(afterSell ? null : CONFIRM_AREA);
            pair = SellText.findConfirm(boxes);
            if (pair != null) return pair[0];

            boolean modalText = SellText.findText(boxes, "sellconfirm", "reallywanttosell") != null
                    || SellText.findText(boxes, true, "cancel") != null;
            // Thin borders can disappear when sampled. Check at native resolution before accepting the shop.
            if (step > 1 && (sawShop || modalText || !checkedNative)) {
                image = full();
                checkedNative = true;
                pair = image == null ? null : Buttons.confirmPair(image, saved);
                if (pair != null) return pair[0];
            }
            if (afterSell) {
                SellText.Box title = SellText.findText(boxes, "fishingshop");
                boolean shop = !modalText && ((title != null && SellText.shopSellAll(boxes, title) != null)
                        || (image != null && Buttons.shop(image) != null));
                if (shop && sawShop) return null;
                sawShop = shop;
            }
            // A slow OCR call can consume the timeout. Allow one last observation to confirm a visible shop.
            if (System.nanoTime() >= end) {
                if (!sawShop || finalObservation) break;
                finalObservation = true;
            }
            mv.sleep(0.35);
        }
        if (afterSell) throw new IllegalStateException("판매 확인 후 상점 화면을 확인하지 못함");
        return null;
    }

    /**
     * 대화 넘기기 — 선택지(keys)가 보일 때까지: 확인 → 없으면 조금 더 기다리며 확인 → 그래도 없으면 대화창 한 번 누름
     * 선택지는 대사가 다 나온 뒤 서서히 떠오름 → 전에는 0.35초마다 대화창을 눌러서, 떠오르는 중이라 흐린 선택지를 못 보고
     * 계속 누르기만 하다가 끝났음 ('Sell Fish 를 못 찾음') → 누른 뒤 SKIP_PATIENCE 초 동안은 다시 누르지 않고 보기만 함
     */
    SellText.Box skipDialog(Runnable click, double timeout, String... keys) {
        long end = System.nanoTime() + (long) (timeout * 1e9), next = System.nanoTime() + (long) (SKIP_PATIENCE * 0.6e9);
        SellText.Box b = options(keys);
        while (b == null && System.nanoTime() < end) {
            if (System.nanoTime() >= next) {
                click.run();
                next = System.nanoTime() + (long) (SKIP_PATIENCE * 1e9);
            }
            mv.sleep(0.25);
            b = options(keys);
        }
        return b;
    }

    /** 선택지가 보이나: [Sell Fish] 는 색으로 먼저 (Roll 글자가 비쳐서 글자 읽기가 틀릴 때가 있음) → 글자 (섞여 읽힌 글자 · 양옆 선택지로도) */
    SellText.Box options(String... keys) {
        if (keys.length == 1 && "sellfish".equals(keys[0])) {
            double[] at = findSellFish();
            if (at != null) return new SellText.Box("[Sell Fish]", at[0], at[1], 0, 0);
            return SellText.sellFish(ocr.read(DIALOG_AREA));
        }
        return SellText.findText(ocr.read(DIALOG_AREA), keys);
    }

    /** 로블록스 버튼 누르기: t 번째 시도 — 0 탭 (0.15초) · 1 짧은 탭 (0.08초) · 2 길게 (0.3초) */
    void ui(double[] at, int t) {
        mv.tapUi(at, t == 0 ? 150 : t == 1 ? 80 : 300);
    }

    Img full() {
        return scr.grab(0, 0, scr.width(), scr.height());
    }

    /** 화면에서 대화 선택지 [Sell Fish] 를 색으로 찾음 (글자 읽기보다 먼저 · 선택지가 Roll 버튼과 겹쳐도 됨) */
    double[] findSellFish() {
        Img im = full();
        if (im == null || im.w == 0) return null;
        Buttons.Box[] d = Buttons.dialog(im);
        if (d == null) d = Buttons.dialogRow(im);            // 테두리가 옆 칸과 이어지거나 흐릴 때: 가로 띠로 초록 → 파랑 → 빨강
        return d == null ? null : Buttons.center(d[1], im);
    }

    /** 화면에서 상점 [Sell All] 을 색으로 찾음 */
    SellText.Box sellAllBox() {
        Img im = full();
        if (im == null || im.w == 0) return null;
        Buttons.Box[] d = Buttons.shop(im);
        if (d == null) return null;
        Buttons.Box b = d[1];
        return new SellText.Box("Sell All", b.cx() / im.w, b.cy() / im.h, (double) b.w() / im.w, (double) b.h() / im.h);
    }

    double[] findSellAll() {
        SellText.Box b = sellAllBox();
        return b == null ? null : new double[]{b.x, b.y};
    }

    /** 상점이 열렸나: [Sell] · [Sell All] 색 → 없으면 글자 (Fishing Shop · Sell All) */
    boolean shopOpen() {
        if (findSellAll() != null) return true;
        List<SellText.Box> b = ocr.read(null);
        return SellText.findText(b, "fishingshop") != null || SellText.findText(b, true, "sellall") != null;
    }

    /** 대화창에서 [Sell Fish] 를 눌러 상점 열기 — 최대 3번 (탭 · 짧은 탭 · 길게) · 매번 상점이 열렸는지 확인 */
    boolean openShop(double[] sf, double d) {
        for (int t = 0; t < 3; t++) {
            double[] at = findSellFish();
            if (at == null) at = sf;
            else pos.put("sell_fish_pos", at);
            ui(at, t);
            for (int i = 0; i < 4; i++) {
                mv.sleep(0.5 + d / 2);
                if (shopOpen()) {
                    if (t > 0) out.log("[Sell Fish] 가 " + (t + 1) + "번째에 눌림", 'd');
                    return true;
                }
            }
        }
        return false;
    }

    /**
     * Sell All → 확인창이 뜰 때까지 최대 3번: 탭 → 짧은 탭 → 길게
     * 상점을 연 뒤 처음 누르는 Sell All 이 씹히는 경우가 있음 (한 번 눌리고 나면 그 뒤로는 잘 됨)
     * → 3번 다 안 떠야 '팔 물고기 없음'
     */
    double[] sellAll(double d) {
        double[] first = p("first_fish_pos");
        ui(first, 0);
        mv.sleep(0.5 + d);
        for (int t = 0; t < 3; t++) {
            // 첫 탭이 누락됐으면 두 번째 시도에서 선택한다. 이미 선택돼 풀렸다면 세 번째 탭으로 다시 선택한다.
            if (t > 0) {
                if (t == 1) {
                    double[] located = locateFirst();
                    if (located != null) first = located;
                }
                ui(first, t);
                mv.sleep(0.5 + d);
            }
            // 누르기 직전에 화면에서 [Sell All] 을 다시 찾음 (저장한 자리가 어긋나 있어도)
            double[] btn = findSellAll();
            if (btn != null) pos.put("sell_all_pos", btn);
            else btn = p("sell_all_pos");
            ui(btn, t);
            double[] got = waitForSaleScreen((t == 0 ? 1.5 : 2.0) + d, false);
            if (got != null) {
                if (t > 0) pos.put("first_fish_pos", first);
                if (t > 0) out.log("Sell All 이 " + (t + 1) + "번째에 눌림", 'd');
                return got;
            }
        }
        return null;
    }

    /**
     * 상점 모양으로 계산한 첫 번째 물고기 칸 가운데 (글자 읽기 없이 · 이름을 못 읽어도) — 못 찾으면 null
     * 판매 템플릿 4개 (2400x1080 · 2560x1600 · 3120x1440 두 개) 에서 잰 값: 칸 높이 ≈ [Sell All] 폭 × 0.87 ·
     * 첫 칸 가운데 = [Sell All] 가운데 + 폭 × 1.12 (가로) · 'Fishing Shop' 제목 + 칸 높이 × 1.04 (세로)
     */
    double[] slotFromLayout(List<SellText.Box> boxes) {
        SellText.Box title = SellText.findText(boxes, "fishingshop");
        if (title == null) return null;
        Img im = full();
        if (im == null || im.w == 0) return null;
        Buttons.Box[] s = Buttons.shop(im);
        if (s == null) return null;
        return slotFromFooter(im, s[1], title.y);
    }

    static double[] slotFromFooter(Img im, Buttons.Box sellAll, double headerY) {
        double saw = sellAll.w(), x = (sellAll.cx() + saw * 1.12) / im.w, y = headerY + saw * 0.87 * 1.04 / im.h;
        if (x <= 0 || x >= 1 || y <= headerY || y >= sellAll.cy() / im.h) return null;
        return new double[]{SellText.r4(x), SellText.r4(y)};
    }

    /** 확인창이 안 뜨면 상점 모양 또는 오른쪽 목록의 이름으로 첫 칸 위치를 다시 찾음. */
    double[] locateFirst() {
        List<SellText.Box> boxes = ocr.read(null);
        double[] layout = slotFromLayout(boxes);
        if (layout != null) return layout;
        SellText.Box title = SellText.findText(boxes, "fishingshop");
        SellText.Box all = SellText.findText(boxes, true, "sellall");
        if (title == null || all == null) return null;
        return SellText.firstFish(boxes, title, all, (double) scr.width() / Math.max(1, scr.height()));
    }

    /** 상점이 열린 상태에서: (첫 칸 → Sell All → 확인 Sell) 을 확인창이 안 뜰 때까지 → 판 종류 수 */
    int sellLoop(double d) {
        int sold = 0;
        boolean warned = false;
        for (int i = 0; i < sellMax; i++) {
            out.state("판매 · 파는 중 (" + sold + "종류)");
            double[] sellAt = sellAll(d);
            if (sellAt == null) break;
            double[] saved = p("confirm_sell_pos");
            if (!warned && (Math.abs(sellAt[0] - saved[0]) > 0.025 || Math.abs(sellAt[1] - saved[1]) > 0.025)) {
                warned = true;
                out.log("확인창 Sell 이 지정한 자리와 달라서 화면에서 찾아 누름 — 판매 자동 보정을 다시 해주세요", 'y');
            }
            mv.sleep(0.15 + d);
            for (int t = 0; t < 3 && sellAt != null; t++) {
                ui(sellAt, t);
                mv.sleep(1.2 + d);
                sellAt = waitForSaleScreen(2.0 + d, true);
            }
            if (sellAt != null) throw new IllegalStateException("확인창 Sell 을 눌러도 안 닫힘 — 판매 위치를 확인해 주세요");
            sold++;
            if (onSold != null) onSold.run();
        }
        return sold;
    }

    /** 판매 한 번 → 판 종류 수 */
    public int run() {
        String m = missing();
        if (m != null) throw new RuntimeException(m);
        double d = sellDelay;
        out.log("물고기 팔러 감", 'c');
        out.state("판매 · 물고기 판매 장소로 가는 중");
        mv.goBase();
        mv.walk("물고기 판매 장소", sellRoute);
        out.state("판매 · 카메라 정렬 (아우라 도감)");
        mv.alignCamera();                              // 대화 버튼을 누르기 전에 화면부터 맞춤
        out.state("판매 · 대화");
        mv.tapUi(p("talk_btn"));                       // PC 의 E — 화면에 뜨는 대화 버튼
        mv.sleep(0.2);
        SellText.Box sf = skipDialog(() -> ui(p("dialog_pos"), 0), 12.0, "sellfish");
        mv.sleep(0.15 + d);
                if (!openShop(sf != null ? new double[]{sf.x, sf.y} : p("sell_fish_pos"), d)) out.log("[Sell Fish] 를 3번 눌러도 상점이 안 열림 — 그대로 이어감", 'y');
        mv.sleep(0.5 + d);
        int sold = sellLoop(d);
        out.log("물고기 판매 완료 (" + sold + "종류)", 'g');
        ui(p("shop_close_pos"), 0);
        mv.sleep(0.5 + d);
        out.state("판매 · 낚시 장소로 돌아가는 중");
        mv.goBase();
        mv.walk("낚시 장소", fishRoute);
        out.log("낚시 장소 도착 — 낚시 이어감", 'g');
        return sold;
    }

    // ---------------------------------------------------------------- 판매 자동 보정 (PC autocal)
    /** 플레이어가 Captain Flarg 앞에서 E 를 직접 누르면: 대화창 → [Sell Fish] → Fishing Shop → 확인창 위치를 글자로 찾음 */
    public List<String> autocal() {
        Map<String, double[]> draft = new java.util.HashMap<>(pos);
        Seller calibration = new Seller(scr, mv, ocr, draft, sellRoute, fishRoute, out);
        List<String> notes = calibration.calibratePositions();
        for (String[] key : KEYS) {
            double[] point = draft.get(key[0]);
            if (point != null) pos.put(key[0], point);
        }
        return notes;
    }

    private List<String> calibratePositions() {
        List<String> notes = new ArrayList<>();
        out.state("Captain Flarg 앞에서 대화 버튼을 눌러 대화를 여세요");
        long end = System.nanoTime() + 120_000_000_000L;
        double[] dlg;
        List<SellText.Box> boxes;
        while (true) {
            if (System.nanoTime() > end) throw new RuntimeException("대화창이 안 보임 — Captain Flarg 앞에서 대화 버튼을 눌러 주세요");
            boxes = ocr.read(DIALOG_AREA);
            dlg = SellText.dialogPoint(boxes);
            if (dlg != null || SellText.sellFish(boxes) != null || findSellFish() != null) break;
            mv.sleep(0.4);
        }
        out.state("대화창 찾음 — 이제 화면을 만지지 마세요");
        mv.sleep(0.6);
        boxes = ocr.read(DIALOG_AREA);
        double[] d2 = SellText.dialogPoint(boxes);
        if (d2 != null) dlg = d2;
        if (dlg == null) {
            Img image = full();
            if (image != null) {
                Buttons.Box[] row = Buttons.dialog(image);
                if (row == null) row = Buttons.dialogRow(image);
                if (row != null) {
                    Buttons.Box middle = row[1];
                    // 대화 본문은 선택지 줄 바로 위에 있다. 글자가 Roll HUD에 섞여도 선택지 폭으로 거리를 잰다.
                    dlg = SellText.r(middle.cx() / image.w, (middle.cy() - middle.w() * 0.55) / image.h);
                }
            }
        }
        if (dlg != null) pos.put("dialog_pos", dlg);
        SellText.Box sf = options("sellfish");
        if (sf == null) {
            if (!pos.containsKey("dialog_pos")) throw new RuntimeException("대화창을 못 찾음");
            sf = skipDialog(() -> ui(p("dialog_pos"), 0), 12.0, "sellfish");
        }
        if (sf == null) {
            if (p("sell_fish_pos") == null) throw new RuntimeException("[Sell Fish] 버튼을 못 찾음 — 대화 선택지가 보이는 상태에서 다시 해 주세요");
            notes.add("[Sell Fish] 를 못 찾아서 저장된 자리 그대로");
            sf = new SellText.Box("[Sell Fish]", p("sell_fish_pos")[0], p("sell_fish_pos")[1], 0, 0);
        }
        pos.put("sell_fish_pos", new double[]{SellText.r4(sf.x), SellText.r4(sf.y)});
        if (dlg == null) notes.add("대화창은 못 찾음");
        out.state("상점 여는 중");
        openShop(p("sell_fish_pos"), 0);
        SellText.Box title = null, sa = null;
        double[] first = null, close = null;
        for (int i = 0; i < 8; i++) {
            mv.sleep(0.6);
            boxes = ocr.read(null);
            title = SellText.findText(boxes, "fishingshop");
            Img image = full();
            Buttons.Box[] footerButtons = image == null ? null : Buttons.shop(image);
            if (footerButtons != null) {
                Buttons.Box button = footerButtons[1];
                close = Buttons.shopClose(image, button);
                if (title != null || close != null) {
                    double[] center = Buttons.center(button, image);
                    sa = new SellText.Box("Sell All", center[0], center[1],
                            (double) button.w() / image.w, (double) button.h() / image.h);
                    first = slotFromFooter(image, button, close != null ? close[1] : title.y);
                    break;
                }
            }
            if (title == null) continue;
            sa = SellText.shopSellAll(boxes, title);
            if (sa == null) {
                List<SellText.Box> footer = ocr.read(new double[]{0.08, 0.57, 0.52, 0.90});
                sa = SellText.shopSellAll(footer, title);
            }
            if (sa != null) break;
        }
        if (sa == null) throw new RuntimeException("상점(Fishing Shop · Sell All)을 못 찾음");
        double aspect = (double) scr.width() / Math.max(1, scr.height());
        if (close == null && title != null) close = SellText.closeX(boxes, title);
        if (first == null && title != null) first = SellText.firstFish(boxes, title, sa, aspect);
        pos.put("sell_all_pos", SellText.r(sa.x, sa.y));
        if (first != null) pos.put("first_fish_pos", first);
        else if (p("first_fish_pos") != null) notes.add("물고기 이름을 못 읽어서 첫 번째 물고기 칸은 저장된 자리 그대로");
        else throw new RuntimeException("첫 번째 물고기 칸을 못 찾음 (물고기가 있을 때 다시 하거나 첫 번째 물고기 칸 직접 지정)");
        if (close != null) pos.put("shop_close_pos", close);
        else if (p("shop_close_pos") != null) notes.add("X 를 못 읽어서 상점 닫기는 저장된 자리 그대로");
        else notes.add("상점 닫기 X 를 못 찾음 — 상점 닫기 X 직접 지정");
        out.state("확인창 확인 중 (팔지는 않음)");
        boolean selected = SellText.findText(boxes, "weight") != null;
        if (!selected) {
            ui(p("first_fish_pos"), 0);
            mv.sleep(0.5);
        }
        double[][] conf = null;
        for (int t = 0; t < 4 && conf == null; t++) {
            // 먼저 Sell All 탭을 세 번 시도한다. 선택 여부를 잘못 읽었을 때만 마지막에 첫 칸을 다시 누른다.
            if (t == 3 && SellText.findText(ocr.read(null), "weight") == null) {
                ui(p("first_fish_pos"), t);
                mv.sleep(0.5);
            }
            ui(p("sell_all_pos"), t);
            for (int i = 0; i < 3 && conf == null; i++) {
                mv.sleep(0.6);
                List<SellText.Box> modal = ocr.read(CONFIRM_AREA);
                conf = SellText.findConfirm(modal);
                if (conf == null && SellText.findText(modal, "sellconfirm", "reallywanttosell") != null) {
                    Img image = full();
                    if (image != null) conf = Buttons.confirmPair(image);
                }
            }
        }
        if (conf != null) {
            pos.put("confirm_sell_pos", conf[0]);
            ui(conf[1], 0);                           // Cancel
            mv.sleep(0.6);
        } else {
            notes.add(p("confirm_sell_pos") != null ? "확인창이 안 떠서(물고기 없음?) 확인 Sell 은 저장된 자리 그대로"
                    : "확인창이 안 떠서(물고기 없음?) 확인 Sell 을 못 찾음 — 물고기가 있을 때 다시 보정해 주세요");
        }
        if (p("shop_close_pos") != null) {
            out.state("상점 닫는 중");
            ui(p("shop_close_pos"), 0);
            mv.sleep(0.8);
            if (SellText.findText(ocr.read(null), "fishingshop") != null) notes.add("상점이 안 닫힘 — 상점 닫기 X 위치를 확인해 주세요");
        }
        return notes;
    }
}
