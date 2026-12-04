package com.acrux.mobile;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.graphics.Typeface;
import android.media.projection.MediaProjectionConfig;
import android.media.projection.MediaProjectionManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Switch;
import android.widget.TextView;

import com.acrux.mobile.core.I18n;
import com.acrux.mobile.core.Mover;
import com.acrux.mobile.core.Seller;

import java.util.ArrayList;
import java.util.List;

/**
 * 앱 화면 — PC 버전처럼 칸(탭)으로 나눔: 홈 · 낚시 · 이동 · 판매 · 기록 · 설정
 *  · 위쪽 칸 이름을 누르거나 화면을 좌우로 밀어서 칸 이동 · 마지막에 본 칸을 기억
 *  · 묶음(카드)이 3개 이상인 칸은 위쪽에 바로 가기 (PC 와 같음 · 짧은 칸은 없음) — 누르면 그 묶음으로 부드럽게 이동
 *  · 글자는 한국어로 쓰면 Ui 가 지금 언어로 번역 (홈 → 언어)
 * 새 기능 추가: page("열쇠", "칸 이름") 로 칸을 만들고 section(칸, "묶음 이름") 으로 카드를 붙이면 바로 가기 · 이동이 저절로 됨
 */
public class MainActivity extends Activity {
    static final int REQ_CAPTURE = 7;

    TextView accState, capState, calState, logView, runState, posView, reelInfo, itemState, itemPositions, hdPlan;
    TextView accBtn, capBtn, updState, updBtn, updNotes, updBanner, uiBtn, uiBtn2, onDot, onText;
    /** 디버깅 모드 켜기 · 끄기 (앱 맨 위 작은 것 · 설정) — 왼쪽으로 밀어서 */
    Slide dbgSw, dbgSw2;
    final Runnable refresh = this::refresh;
    /** 매크로 중 알림 끄기 스위치 · 권한 화면에 다녀오는 중 (돌아오면 켬) */
    Switch quietSw;
    boolean quietWait, quietQuiet;

    /** 스위치를 코드에서 맞춤 (설정 바뀜으로 안 봄) */
    void quietShow(boolean on) {
        quietQuiet = true;
        quietSw.setChecked(on);
        quietQuiet = false;
    }
    final TextView[][] statCells = new TextView[4][2];
    TextView statRunHead, statAllHead;
    TextView dcState, dcBtn, dcHomeSub, dcHomeGo;
    LinearLayout dcHome;
    final Runnable relang = this::recreate;

    // ---------------------------------------------------------------- 칸 (탭)
    static final class Page {
        final String key, name;
        LinearLayout body, jump;
        ScrollView sv;
        View root;
        TextView tab;
        final List<View> sections = new ArrayList<>();
        final List<TextView> jumps = new ArrayList<>();

        Page(String key, String name) {
            this.key = key;
            this.name = name;
        }
    }

    final List<Page> pages = new ArrayList<>();
    GuideCard guide;
    FrameLayout guideDim;
    final Runnable guideView = this::showGuide;

    // ---- 업데이트 팝업 (Updater.level: 1 권장 · 2 강제)
    FrameLayout updDim;
    TextView updTitle, updBody, updStatus, updGo, updLater;
    /** 권장 팝업을 [나중에] 로 닫은 버전 (앱을 다시 켤 때까지 안 띄움) */
    static String updDismissed;

    void buildUpdatePopup(FrameLayout frame) {
        updDim = new FrameLayout(this);
        updDim.setBackgroundColor(0xB0000000);
        updDim.setClickable(true);                         // 뒤 화면은 안 눌림
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        int p = Ui.dp(this, 20);
        card.setPadding(p, p, p, p);
        card.setBackground(new Ui.Deco(this, Ui.PANEL, Ui.LINE, Ui.ACCENT, true));
        updTitle = Ui.text(this, "", 17, Ui.FG, true);
        card.addView(updTitle, Ui.fill(this, 8));
        updStatus = Ui.text(this, "", 12, Ui.YELLOW, false);          // 새 버전 있음 · 받는 중 — 제목 바로 밑 (눈에 잘 띄게)
        card.addView(updStatus, Ui.fill(this, 6));
        updBody = Ui.text(this, "", 13, Ui.MUTED, false);
        android.widget.ScrollView sv = new android.widget.ScrollView(this);
        sv.addView(updBody);
        LinearLayout.LayoutParams svp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(this, 180));
        svp.topMargin = Ui.dp(this, 10);
        card.addView(sv, svp);
        LinearLayout btns = new LinearLayout(this);
        btns.setGravity(Gravity.END);
        updLater = Ui.button(this, "나중에", Ui.MUTED, v -> {
            updDismissed = Updater.latest;
            refresh();
        });
        updGo = Ui.button(this, "업데이트", Ui.ACCENT, v -> {
            if (Updater.newVer != null) Updater.download(this);
            else Updater.check(this, true);                  // 아직 확인 전 (지난번 값으로 강제) → 확인하고 바로 받음
        });
        LinearLayout.LayoutParams lp = Ui.wrap();
        lp.leftMargin = Ui.dp(this, 10);
        btns.addView(updLater, Ui.wrap());
        btns.addView(updGo, lp);
        card.addView(btns, Ui.fill(this, 0));
        int sw = getResources().getDisplayMetrics().widthPixels;
        updDim.addView(card, new FrameLayout.LayoutParams(Math.min(Ui.dp(this, 420), sw - Ui.dp(this, 32)), FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        updDim.setVisibility(View.GONE);
        frame.addView(updDim, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    boolean updShown() {
        int lv = Updater.level;
        return lv == 2 || (lv == 1 && Updater.latest != null && !Updater.latest.equals(updDismissed));
    }

    void showUpdatePopup() {
        if (updDim == null) return;
        boolean on = updShown();
        updDim.setVisibility(on ? View.VISIBLE : View.GONE);
        if (!on) return;
        boolean forced = Updater.forced();
        String v = Updater.latest;
        Ui.set(updTitle, I18n.f(forced ? "{0} 버전 업데이트가 필요합니다." : "{0} 버전 업데이트가 있습니다.", v));
        String n = Updater.notes;
        // 안내 · (빈 줄) · 업데이트 로그 (굵게) · 바뀐 점
        android.text.SpannableStringBuilder b = new android.text.SpannableStringBuilder(Ui.tr(forced
                ? "전 버전과는 많은 차이점이 발생했기 때문에, 이 업데이트는 필수입니다."
                : "지금 버전 이후로 업데이트가 3번 이상 나왔기 때문에, 이 업데이트를 권장합니다."));
        if (n != null && !n.isEmpty()) {
            b.append("\n\n");
            int at = b.length();
            b.append(Ui.tr("업데이트 로그"));
            b.setSpan(new android.text.style.StyleSpan(Typeface.BOLD), at, b.length(), 0);
            b.setSpan(new android.text.style.ForegroundColorSpan(Ui.FG), at, b.length(), 0);
            b.append("\n").append(n);
        }
        updBody.setText(b);
        updStatus.setText(Updater.status.isEmpty() ? "" : Ui.tr(Updater.status));
        updLater.setVisibility(forced ? View.GONE : View.VISIBLE);
        updGo.setEnabled(!Updater.busy);
        updGo.setAlpha(Updater.busy ? 0.4f : 1f);
    }

    void showGuide() {
        if (guideDim == null) return;
        boolean on = Guide.cur != null;
        guideDim.setVisibility(on ? View.VISIBLE : View.GONE);
        if (on) guide.bind(null);
    }
    FrameLayout content;
    HorizontalScrollView tabScroll;
    int current = -1;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Hub.init(this);
        Biome.resume(this);                                // 바이옴 매크로가 켜져 있었으면 다시 감시
        getWindow().getDecorView().setBackgroundColor(Ui.BG);
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != 0) {
            requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"}, 1);
        }
        FrameLayout frame = new FrameLayout(this);
        frame.setBackgroundColor(Ui.BG);
        // 안드로이드 15 부터 앱 화면이 위 알림 줄 · 아래 내비게이션 바 (||| ○ <) 밑까지 깔림 → 그만큼 안쪽으로 (키보드가 뜨면 키보드 위까지)
        if (Build.VERSION.SDK_INT >= 35) {               // (14 이하는 안드로이드가 알아서 비켜 줌)
            frame.setOnApplyWindowInsetsListener((v, in) -> {
                android.graphics.Insets i = in.getInsets(android.view.WindowInsets.Type.systemBars()
                        | android.view.WindowInsets.Type.displayCutout() | android.view.WindowInsets.Type.ime());
                v.setPadding(i.left, i.top, i.right, i.bottom);
                return in;
            });
        }
        frame.addView(build(), new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(frame);
        // 설정 안내 (PC 튜토리얼처럼): 앱 위에 어둡게 깔고 가운데 카드
        guideDim = new FrameLayout(this);
        guideDim.setBackgroundColor(0x9E000000);
        guideDim.setClickable(true);                       // 뒤 화면은 안 눌림
        guide = new GuideCard(this, this, 0.42f, false);
        int sw = getResources().getDisplayMetrics().widthPixels;
        guideDim.addView(guide.card, new FrameLayout.LayoutParams(Math.min(Ui.dp(this, 420), sw - Ui.dp(this, 32)), FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        guideDim.setVisibility(View.GONE);
        frame.addView(guideDim, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        Guide.views.add(guideView);
        Hub.langListeners.add(relang);
        buildUpdatePopup(frame);                           // 업데이트 팝업은 안내보다 위
        if (!Updater.checkedOnce) {                        // 앱을 켤 때 한 번: 확인 (팝업) · 자동 업데이트가 켜져 있거나 강제면 받아서 설치 화면까지
            Updater.checkedOnce = true;
            Updater.check(this, true);
        }
    }

    @Override
    protected void onDestroy() {
        Hub.langListeners.remove(relang);
        Guide.views.remove(guideView);
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        Hub.listeners.add(refresh);
        Hub.appVisible = true;
        TapService t = TapService.instance;
        if (t != null) t.updateVisible();
        refresh();                                         // (안내 권한 상태도 같이)
        if (quietSw != null) {                             // 방해 금지 권한을 허용하고 돌아왔으면 켬 · 권한이 빠졌으면 끔
            boolean ok = Quiet.granted(this);
            if (quietWait) Quiet.setWanted(this, ok);         // 허용 안 하고 돌아왔으면 꺼 둠
            quietWait = false;
            quietShow(Quiet.wanted(this) && ok);
        }
        Guide.auto();                                      // 필요한 설정 안내가 있으면 띄움
    }

    @Override
    public void onBackPressed() {
        if (updDim != null && updDim.getVisibility() == View.VISIBLE) {
            if (!Updater.forced()) {                       // 뒤로 가기 = [나중에] · 강제는 앱을 닫음
                updDismissed = Updater.latest;
                refresh();
                return;
            }
            super.onBackPressed();
            return;
        }
        if (Guide.cur != null) {                           // 뒤로 가기 = [나중에]
            Guide.postpone();
            return;
        }
        super.onBackPressed();
    }

    @Override
    protected void onPause() {
        Hub.listeners.remove(refresh);
        Hub.appVisible = false;
        TapService t = TapService.instance;
        if (t != null) t.updateVisible();
        super.onPause();
    }

    // ---------------------------------------------------------------- 뼈대
    View build() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(Ui.BG);
        int p = Ui.dp(this, 18);

        // 머리말
        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.VERTICAL);
        head.setPadding(p, Ui.dp(this, Build.VERSION.SDK_INT >= 35 ? 14 : 36), p, Ui.dp(this, 6));     // 15 이상은 위 알림 줄 높이를 화면 여백 (insets) 으로 따로 뺌
        LinearLayout title = new LinearLayout(this);
        title.setOrientation(LinearLayout.HORIZONTAL);
        title.setGravity(Gravity.BOTTOM);
        title.addView(Ui.text(this, "Acrux Mobile ", 22, Ui.FG, true));
        title.addView(Ui.text(this, "V" + version(), 22, Ui.ACCENT, true));
        // 제목 오른쪽: UI 끄기 · 켜기 (떠 있는 Acrux 창 · 매크로를 안 돌릴 때)
        LinearLayout top = new LinearLayout(this);
        top.setOrientation(LinearLayout.HORIZONTAL);
        top.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout names = new LinearLayout(this);
        names.setOrientation(LinearLayout.VERTICAL);
        names.addView(title);
        names.addView(Ui.text(this, "Sol's RNG 매크로", 13, Ui.MUTED, false));
        // 사용자 수 (PC 와 같은 서버 · PC + 모바일)
        LinearLayout online = new LinearLayout(this);
        online.setOrientation(LinearLayout.HORIZONTAL);
        online.setGravity(Gravity.CENTER_VERTICAL);
        onDot = Ui.text(this, "●", 10, Ui.MUTED, false);
        onText = Ui.text(this, "Now Active : --", 12, Ui.MUTED, true);
        online.addView(onDot, Ui.wrap());
        LinearLayout.LayoutParams ot = Ui.wrap();
        ot.leftMargin = Ui.dp(this, 6);
        online.addView(onText, ot);
        LinearLayout.LayoutParams ol = Ui.wrap();
        ol.topMargin = Ui.dp(this, 4);
        names.addView(online, ol);
        top.addView(names, Ui.weight());
        // 오른쪽: UI 끄기 · 켜기 + 그 밑에 작은 디버깅 켜기 · 끄기 (왼쪽으로 밀어서 · 켜져 있으면 노랑)
        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.VERTICAL);
        uiBtn = Ui.button(this, "UI 끄기", Ui.MUTED, v -> Hub.setUi(!Hub.uiOn()));
        LinearLayout.LayoutParams ubl = Ui.wrap();
        ubl.gravity = Gravity.END;
        btns.addView(uiBtn, ubl);
        dbgSw = dbgSlide("디버깅", 10.5f);
        LinearLayout.LayoutParams dbl = new LinearLayout.LayoutParams(Ui.dp(this, 124), Ui.dp(this, 24));
        dbl.topMargin = Ui.dp(this, 5);
        dbl.gravity = Gravity.END;
        btns.addView(dbgSw, dbl);
        top.addView(btns, Ui.wrap());
        head.addView(top);
        root.addView(head);

        // 칸 이름 줄
        tabScroll = new HorizontalScrollView(this);
        tabScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout tabs = new LinearLayout(this);
        tabs.setOrientation(LinearLayout.HORIZONTAL);
        tabs.setPadding(Ui.dp(this, 8), Ui.dp(this, 2), Ui.dp(this, 8), 0);
        tabScroll.addView(tabs);
        root.addView(tabScroll);
        View line = new View(this);                        // 칸 이름 아래 얇은 선 (PC 와 같음)
        line.setBackgroundColor(Ui.LINE);
        root.addView(line, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, Ui.dp(this, 1))));

        content = new SwipeFrame(this);
        root.addView(content, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        buildHome(page("home", "홈"));
        buildBase(page("move", "이동"));               // 기준 장소 = 낚시 말고 다른 기능도 같이 씀 → 낚시 앞에 따로
        buildBotCommands(page("bot", "봇 명령어"));
        Page fishPg = page("fish", "낚시");              // 낚시 · 판매 · 길 한 칸
        buildFishing(fishPg);
        buildMove(fishPg);
        buildItems(page("items", "아이템 사용"));          // 기능마다 칸 하나 (PC 의 매크로 설정과 같음)
        buildBiome(page("biome", "바이옴"));
        buildLog(page("log", "로그"));
        buildSettings(page("settings", "설정"));

        for (int i = 0; i < pages.size(); i++) {
            Page pg = pages.get(i);
            int idx = i;
            pg.tab = Ui.tab(this, pg.name, v -> show(idx, true));
            tabs.addView(pg.tab, Ui.wrap());
            finishPage(pg);
            content.addView(pg.root, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        }
        String last = Hub.prefs().getString("tab", "home");
        int start = 0;
        for (int i = 0; i < pages.size(); i++) if (pages.get(i).key.equals(last)) start = i;
        show(start, false);
        return root;
    }

    Page page(String key, String name) {
        Page pg = new Page(key, name);
        pg.body = new LinearLayout(this);
        pg.body.setOrientation(LinearLayout.VERTICAL);
        int p = Ui.dp(this, 18);
        pg.body.setPadding(p, Ui.dp(this, 12), p, Ui.dp(this, 32));
        pages.add(pg);
        return pg;
    }

    /** 칸 안에 묶음(카드) 하나 — 제목은 바로 가기 이름도 됨 */
    LinearLayout section(Page pg, String name) {
        LinearLayout card = Ui.card(this);
        card.addView(Ui.text(this, name, 15, Ui.FG, true));
        pg.body.addView(card, Ui.fill(this, pg.sections.isEmpty() ? 0 : 12));
        pg.sections.add(card);
        card.setTag(name);
        return card;
    }

    void finishPage(Page pg) {
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);
        pg.sv = new ScrollView(this);
        pg.sv.addView(pg.body);
        pg.sv.setVerticalScrollBarEnabled(false);
        // 바로 가기: 묶음이 3개 이상일 때만 (PC 와 같음 — 짧은 칸은 없음)
        if (pg.sections.size() >= 3) {
            HorizontalScrollView hs = new HorizontalScrollView(this);
            hs.setHorizontalScrollBarEnabled(false);
            pg.jump = new LinearLayout(this);
            pg.jump.setOrientation(LinearLayout.HORIZONTAL);
            int p = Ui.dp(this, 18);
            pg.jump.setPadding(p, Ui.dp(this, 10), p, 0);
            for (int i = 0; i < pg.sections.size(); i++) {
                View sec = pg.sections.get(i);
                TextView j = Ui.chip(this, (String) sec.getTag(), v -> pg.sv.smoothScrollTo(0, Math.max(0, sec.getTop() - Ui.dp(this, 4))));
                j.setTextSize(12);
                LinearLayout.LayoutParams lp = Ui.wrap();
                if (i > 0) lp.leftMargin = Ui.dp(this, 5);
                pg.jump.addView(j, lp);
                pg.jumps.add(j);
            }
            hs.addView(pg.jump);
            wrap.addView(hs);
            pg.sv.setOnScrollChangeListener((v, x, y, ox, oy) -> markJump(pg));
            pg.sv.post(() -> markJump(pg));
        }
        wrap.addView(pg.sv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        pg.root = wrap;
    }

    /** 지금 보이는 묶음의 바로 가기를 강조 (맨 아래까지 내리면 마지막 묶음) */
    void markJump(Page pg) {
        if (pg.jumps.isEmpty()) return;
        int y = pg.sv.getScrollY() + Ui.dp(this, 40), at = 0;
        boolean bottom = !pg.sv.canScrollVertically(1) && pg.sv.getScrollY() > 0;
        for (int i = 0; i < pg.sections.size(); i++) if (pg.sections.get(i).getTop() <= y) at = i;
        if (bottom) at = pg.sections.size() - 1;
        for (int i = 0; i < pg.jumps.size(); i++) Ui.chipOn(this, pg.jumps.get(i), i == at);
    }

    /** 열쇠로 칸 찾아 열기 (칸 순서가 바뀌어도 그대로) */
    void show(String key) {
        for (int i = 0; i < pages.size(); i++) if (pages.get(i).key.equals(key)) show(i, true);
    }

    void show(int i, boolean save) {
        if (i < 0 || i >= pages.size() || i == current) return;
        current = i;
        for (int k = 0; k < pages.size(); k++) {
            Page pg = pages.get(k);
            pg.root.setVisibility(k == i ? View.VISIBLE : View.GONE);
            Ui.tabOn(this, pg.tab, k == i);
        }
        TextView t = pages.get(i).tab;
        tabScroll.post(() -> tabScroll.smoothScrollTo(Math.max(0, t.getLeft() - Ui.dp(this, 40)), 0));
        if ("log".equals(pages.get(i).key)) refreshLogs();
        if (save) Hub.prefs().edit().putString("tab", pages.get(i).key).apply();
    }

    /** 화면을 좌우로 밀면 옆 칸으로 (세로 스크롤 · 버튼 누르기는 그대로) */
    final class SwipeFrame extends FrameLayout {
        final int slop = ViewConfiguration.get(getContext()).getScaledTouchSlop();
        float sx, sy;
        boolean swiping;

        SwipeFrame(Context c) {
            super(c);
        }

        @Override
        public boolean onInterceptTouchEvent(MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    sx = e.getX();
                    sy = e.getY();
                    swiping = false;
                    break;
                case MotionEvent.ACTION_MOVE:
                    float dx = e.getX() - sx, dy = e.getY() - sy;
                    if (Math.abs(dx) > slop * 3 && Math.abs(dx) > Math.abs(dy) * 2) swiping = true;
                    break;
                default:
                    break;
            }
            return swiping;
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            if (e.getActionMasked() == MotionEvent.ACTION_UP && swiping) {
                float dx = e.getX() - sx;
                if (Math.abs(dx) > Ui.dp(getContext(), 70)) show(current + (dx < 0 ? 1 : -1), true);
                swiping = false;
            }
            return true;
        }
    }

    // ---------------------------------------------------------------- 홈
    void buildHome(Page pg) {
        updBanner = Ui.text(this, "", 13, Ui.YELLOW, true);
        updBanner.setPadding(Ui.dp(this, 14), Ui.dp(this, 10), Ui.dp(this, 14), Ui.dp(this, 10));
        updBanner.setBackground(new Ui.Deco(this, 0x29F0B232, Ui.YELLOW, 0, true, 0, 0));
        updBanner.setOnClickListener(v -> {
            show("settings");
            if (Updater.newVer != null) Updater.download(this);
        });
        updBanner.setVisibility(View.GONE);
        pg.body.addView(updBanner, Ui.fill(this, 0));
        // 지난번에 앱이 꺼졌으면 (크래시 기록이 있으면) 알림 → 로그 칸
        if (Crash.read() != null) {
            TextView cb = Ui.text(this, "지난번에 앱이 꺼짐 — 로그 칸의 크래시 기록을 복사해서 보내 주세요", 13, Ui.RED, true);
            cb.setPadding(Ui.dp(this, 14), Ui.dp(this, 10), Ui.dp(this, 14), Ui.dp(this, 10));
            cb.setBackground(new Ui.Deco(this, 0x29F23F43, Ui.RED, 0, true, 0, 0));
            cb.setOnClickListener(v -> show("log"));
            pg.body.addView(cb, Ui.fill(this, 8));
        }
        // 디스코드 연결 (매크로 봇) — 잘 보이게 홈 맨 위에 · 안 했으면 [연결하기] (바로 연결 시작) · 했으면 이름 (누르면 설정 칸)
        dcHome = new LinearLayout(this);
        dcHome.setOrientation(LinearLayout.HORIZONTAL);
        dcHome.setGravity(Gravity.CENTER_VERTICAL);
        dcHome.setPadding(Ui.dp(this, 14), Ui.dp(this, 10), Ui.dp(this, 12), Ui.dp(this, 10));
        LinearLayout dcCol = new LinearLayout(this);
        dcCol.setOrientation(LinearLayout.VERTICAL);
        dcCol.addView(Ui.text(this, "디스코드 연결", 14, Ui.FG, true), Ui.wrap());
        dcHomeSub = Ui.text(this, "디스코드 봇으로 매크로 상태 · 통계 · 기록 보기", 12, Ui.MUTED, false);
        dcCol.addView(dcHomeSub, Ui.wrap());
        dcHome.addView(dcCol, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f));
        dcHomeGo = Ui.text(this, "연결하기", 13, 0xFFFFFFFF, true);
        dcHomeGo.setPadding(Ui.dp(this, 12), Ui.dp(this, 6), Ui.dp(this, 12), Ui.dp(this, 6));
        LinearLayout.LayoutParams dgp = Ui.wrap();
        dgp.leftMargin = Ui.dp(this, 10);
        dcHome.addView(dcHomeGo, dgp);
        dcHome.setOnClickListener(v -> {
            if (!DiscordLink.linked() && DiscordLink.code == null) DiscordLink.login(this);
            else show("settings");
            showDiscord();
        });
        pg.body.addView(dcHome, Ui.fill(this, 8));
        pg.body.addView(new View(this), new LinearLayout.LayoutParams(1, Ui.dp(this, 8)));

        LinearLayout lang = section(pg, "언어");
        lang.addView(Ui.text(this, "앱 언어 · 떠 있는 Acrux 창도 같이 바뀜", 12, Ui.MUTED, false));
        LinearLayout langs = new LinearLayout(this);
        langs.setOrientation(LinearLayout.HORIZONTAL);
        for (int i = 0; i < I18n.CODES.length; i++) {
            String code = I18n.CODES[i];
            TextView c = Ui.chip(this, I18n.NAMES[i], v -> {
                if (!code.equals(I18n.lang())) Hub.setLang(code);
            });
            c.setText(I18n.NAMES[i]);                       // 언어 이름은 번역하지 않음
            Ui.chipOn(this, c, code.equals(I18n.lang()));
            LinearLayout.LayoutParams lp = Ui.wrap();
            if (i > 0) lp.leftMargin = Ui.dp(this, 6);
            langs.addView(c, lp);
        }
        lang.addView(langs, Ui.fill(this, 10));

        LinearLayout ready = section(pg, "준비");
        accState = Ui.text(this, "", 13, Ui.MUTED, false);
        accBtn = Ui.button(this, "켜기", Ui.ACCENT, v -> openAccessibility());
        ready.addView(row("① 접근성 권한", "Acrux가 로블록스 화면을 대신 터치함 · 설정 → 접근성 → 설치된 앱 → Acrux Mobile", accState, accBtn), Ui.fill(this, 10));
        TextView restricted = Ui.text(this, "안드로이드 13 이상에서 '제한된 설정'이라며 켜지지 않으면: 설정 → 앱 → Acrux Mobile → 오른쪽 위 ⋮ → '제한된 설정 허용' 후 다시 켜기",
                12, Ui.YELLOW, false);
        restricted.setOnClickListener(v -> openAppInfo());
        ready.addView(restricted, Ui.fill(this, 6));
        capState = Ui.text(this, "", 13, Ui.MUTED, false);
        capBtn = Ui.button(this, "시작", Ui.ACCENT, v -> toggleCapture());
        ready.addView(row("② 화면 캡처", "매크로가 화면을 보고 상태를 판단함 · 녹화 · 저장은 하지 않음 · '전체 화면' 공유를 고르기", capState, capBtn), Ui.fill(this, 12));
        TextView stickHelp = Ui.text(this, "③ 이동 · 판매: 로블록스 설정 → 이동 방식은 '조이스틱' (클래식), 카메라 모드는 '클래식'",
                12, Ui.YELLOW, false);
        ready.addView(stickHelp, Ui.fill(this, 6));

        LinearLayout st = section(pg, "상태");
        runState = Ui.text(this, "", 13, Ui.FG, false);
        st.addView(runState, Ui.fill(this, 8));
        calState = Ui.text(this, "", 13, Ui.MUTED, false);
        st.addView(calState, Ui.fill(this, 6));
        TextView reset = Ui.button(this, "보정 초기화", Ui.RED, v -> {
            Hub.resetCalibration();
            Hub.log("보정 초기화", 'd');
        });
        LinearLayout.LayoutParams rp = Ui.wrap();
        rp.topMargin = Ui.dp(this, 10);
        st.addView(reset, rp);

        LinearLayout how = section(pg, "사용법");
        String[] steps = {
                "1. 로블록스(Sol's RNG)를 전체 화면 가로로 켜고 낚시 자리로 가서 Fish 버튼이 보이게 하기",
                "2. 떠 있는 Acrux 창 → [낚시] → [낚시 보정] → 낚시 자동 보정 — Fish 를 한 번 던져 대기 창 · 미니게임 창 · 결과창 위치를 자동으로 맞춤",
                "3. [매크로 시작] — 자동 낚시 · 멈출 때는 [매크로 정지]",
                "4. Acrux 창은 화면 오른쪽 손잡이를 누르거나 왼쪽으로 밀면 열림 · 시작하면 자동으로 닫힘",
                "5. 이동: [조이스틱] 조이스틱 찾기 → [기준 장소] VIP 여부 · 공통 위치 → 낚시: 낚시 장소 · 판매 장소 길 기록 → 대화 버튼 · 판매 자동 보정",
                "6. 바이옴 알림: 바이옴 칸 → 무선 디버깅 연결 → 웹후크 입력 → Acrux 창의 바이옴 매크로 줄로 켜고 끄기",
        };
        for (String s : steps) how.addView(Ui.text(this, s, 13, Ui.MUTED, false), Ui.fill(this, 6));
        LinearLayout.LayoutParams tl = Ui.wrap();
        tl.topMargin = Ui.dp(this, 10);
        how.addView(Ui.text(this, "설정 안내 — 기능마다 하나씩 (처음 쓸 때 저절로 뜸 · 여기서 다시 보기)", 13, Ui.FG, true), tl);
        LinearLayout gl = new LinearLayout(this);
        gl.setOrientation(LinearLayout.VERTICAL);
        for (Guide.Tut t : Guide.all()) {
            LinearLayout.LayoutParams gp = Ui.fill(this, 6);
            gl.addView(Ui.button(this, t.name, Ui.ACCENT, v -> Guide.start(t.id)), gp);
        }
        how.addView(gl, Ui.fill(this, 4));

        LinearLayout don = section(pg, "후원");
        don.addView(Ui.text(this, "Acrux 가 도움이 됐다면 후원으로 응원해 주세요", 12, Ui.MUTED, false));
        LinearLayout.LayoutParams dl = Ui.wrap();
        dl.topMargin = Ui.dp(this, 10);
        don.addView(Ui.button(this, "후원하기", Ui.YELLOW, v -> openUrl("https://ko-fi.com/acrux_")), dl);
    }

    // ---------------------------------------------------------------- 낚시
    TextView botPositions;

    void buildBotCommands(Page pg) {
        LinearLayout server = section(pg, "서버 체크");
        botPositions = Ui.text(this, "", 12, Ui.MUTED, false);
        server.addView(botPositions, Ui.fill(this, 6));
        server.addView(Ui.text(this, "게임에서 버튼 위치를 지정하세요.", 12, Ui.MUTED, false), Ui.fill(this, 8));
        server.addView(Ui.button(this, "게임에서 보정", Ui.ACCENT, v -> {
            TapService service = TapService.instance;
            if (service == null || !TapService.bringFront(TapService.roblox == null ? "com.roblox.client" : TapService.roblox)) {
                android.widget.Toast.makeText(this, Ui.tr("접근성 권한과 Roblox 설치 상태를 확인하세요."), android.widget.Toast.LENGTH_LONG).show();
                return;
            }
            Hub.setUi(true);
            service.page = "pscheck";
            service.showPage("pscheck");
        }), Ui.wrap());
    }

    void buildFishing(Page pg) {
        // 낚시 통계: 이번 실행 (앱을 켠 뒤) · 전체 (저장됨) — PC '이번 실행 · 올타임'
        LinearLayout st = section(pg, "낚시 통계");
        String[] names = {"성공", "쓰레기", "실패", "성공률"};
        LinearLayout hdr = statRow(Ui.text(this, "", 12, Ui.MUTED, true), statRunHead = Ui.text(this, "이번 실행", 12, Ui.MUTED, true),
                statAllHead = Ui.text(this, "전체", 12, Ui.MUTED, true));
        st.addView(hdr, Ui.fill(this, 10));
        for (int i = 0; i < names.length; i++) {
            statCells[i][0] = Ui.text(this, "0", 14, Ui.FG, true);
            statCells[i][1] = Ui.text(this, "0", 14, Ui.FG, false);
            st.addView(statRow(Ui.text(this, names[i], 13, Ui.MUTED, false), statCells[i][0], statCells[i][1]), Ui.fill(this, 6));
        }
        LinearLayout btns = new LinearLayout(this);
        btns.setOrientation(LinearLayout.HORIZONTAL);
        btns.addView(Ui.button(this, "이번 실행 초기화", Ui.MUTED, v -> Hub.resetStats(false)));
        LinearLayout.LayoutParams bl = Ui.wrap();
        bl.leftMargin = Ui.dp(this, 8);
        btns.addView(Ui.button(this, "전체 초기화", Ui.RED, v -> Hub.resetStats(true)), bl);
        st.addView(btns, Ui.fill(this, 12));

        LinearLayout set = section(pg, "세부 설정");
        set.addView(num("입질 최대 대기 (초)", "넘으면 Exit 후 다시 던짐 · 기본 60", Hub.cfg.biteMax, v -> Hub.cfg.biteMax = clamp(v, 5, 600)), Ui.fill(this, 10));
        set.addView(num("누르는 시간 (ms)", "릴링 때 한 번 누르는 시간 · 기본 30", Hub.cfg.clickMs, v -> Hub.cfg.clickMs = (int) clamp(v, 5, 200)), Ui.fill(this, 8));
        set.addView(sw("릴링 때 미니게임 창 위쪽을 누름", Hub.cfg.tapAbove, on -> Hub.cfg.tapAbove = on), Ui.fill(this, 10));
        set.addView(Ui.text(this, "모바일은 미니게임 창 바로 아래가 Roll 버튼이라 위쪽 빈 화면 (캐릭터 쪽) 을 누름 · 끄면 창 아래를 누름", 12, Ui.MUTED, false));
        // 1.6.0: 미리 누르기 · 목표 위치 · 터치 지연에 맞춰 기다리기는 없앰 — 터치 지연 · 미니게임 속도를 낚시할 때마다 자동으로 잼
        reelInfo = Ui.text(this, "", 12, Ui.ACCENT, false);
        set.addView(row("릴링 측정값", "터치가 화면에 보이기까지 걸리는 시간 · 미니게임 속도를 낚시할 때마다 자동으로 재서 맞춤", reelInfo,
                Ui.button(this, "초기화", Ui.MUTED, v -> Hub.resetReel())), Ui.fill(this, 10));
    }

    /** 릴링 측정값 한 줄 (아직 없으면 그렇다고) */
    static String reelText(com.acrux.mobile.core.Settings c) {
        if (c.reelDelay <= 0) return Ui.tr("아직 없음 — 첫 릴링 때 잼");
        String d = String.format(java.util.Locale.ROOT, "%.2f", c.reelDelay);
        String s = I18n.f("터치 지연 {0}초", d);
        if (c.reelSpot > 0) s += " · " + I18n.f("누르는 자리 {0}번", c.reelSpot + 1);
        return s;
    }

    /** 통계 한 줄: 이름 | 이번 실행 | 전체 */
    LinearLayout statRow(TextView name, TextView a, TextView b) {
        LinearLayout r = new LinearLayout(this);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.addView(name, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.2f));
        a.setGravity(Gravity.END);
        b.setGravity(Gravity.END);
        r.addView(a, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        r.addView(b, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return r;
    }

    static String pct(long ok, long all) {
        return all <= 0 ? "-" : String.format(java.util.Locale.ROOT, "%.1f%%", ok * 100.0 / all);
    }

    // ---------------------------------------------------------------- 이동 · 판매
    /** 이동 칸: 기준 장소 (리셋 → 정해진 걸음으로 늘 같은 자리) — 낚시 말고 다른 기능도 여기서 시작 */
    void buildBase(Page pg) {
        LinearLayout mv = section(pg, "이동");
        mv.addView(Ui.text(this, "조이스틱 · 기준 장소 위치는 Acrux 창 → [이동] 에서 지정 · 낚시 말고 다른 기능도 같이 씀",
                12, Ui.MUTED, false), Ui.fill(this, 4));

        LinearLayout base = section(pg, "기준 장소 (초)");
        Mover.Cfg m = Hub.move;
        base.addView(num("리셋 후 대기", "기본 3.5", m.resetWait, v -> m.resetWait = clamp(v, 0.5, 30)), Ui.fill(this, 8));
        base.addView(sw("VIP 있음", m.vip, on -> m.vip = on), Ui.fill(this, 6));
        base.addView(num("W + A (VIP 있음)", "VIP 는 걸음이 빨라서 짧게 · 기본 2.5", m.waVip, v -> m.waVip = clamp(v, 0, 30)), Ui.fill(this, 6));
        base.addView(num("W + A (VIP 없음)", "기본 3.5", m.waTime, v -> m.waTime = clamp(v, 0, 30)), Ui.fill(this, 6));
        base.addView(num("A", "기본 3", m.aTime, v -> m.aTime = clamp(v, 0, 30)), Ui.fill(this, 6));
        base.addView(num("A + W", "기본 2", m.awTime, v -> m.awTime = clamp(v, 0, 30)), Ui.fill(this, 6));
        base.addView(num("쉼", "D 누르기 전에 기다림 · 기본 0.5", m.pauseTime, v -> m.pauseTime = clamp(v, 0, 10)), Ui.fill(this, 6));
        base.addView(num("D", "기본 1", m.dTime, v -> m.dTime = clamp(v, 0, 30)), Ui.fill(this, 6));
        base.addView(num("내려다보기 (번)", "화면을 아래로 끄는 횟수 · 기본 3", m.tiltSwipes, v -> m.tiltSwipes = (int) clamp(v, 0, 10)), Ui.fill(this, 6));
        base.addView(num("줌 아웃 (번)", "두 손가락 오므리는 횟수 · 기본 4", m.zoomPinches, v -> m.zoomPinches = (int) clamp(v, 0, 10)), Ui.fill(this, 6));
        base.addView(num("도착 뒤 여유", "길을 다 걸은 뒤 기다림 · 기본 0.3", m.margin, v -> m.margin = clamp(v, 0, 5)), Ui.fill(this, 6));
    }

    void buildMove(Page pg) {
        LinearLayout mv = section(pg, "이동 · 판매");
        mv.addView(Ui.text(this, "시작하면 재설정 → 기준 장소 → 기록한 길로 낚시 장소 · 인벤토리가 가득 차면 판매 장소에서 팔고 돌아옴 · 전부 화면 터치 (조이스틱 · 탭) · 위치 · 길은 Acrux 창에서",
                12, Ui.MUTED, false), Ui.fill(this, 4));
        // 자동 낚시는 이동 · 판매까지 항상 함 (V1.4.13 — 켜고 끄는 스위치 없음) · 설정이 덜 됐으면 [시작] 때 안내
        mv.addView(Ui.text(this, "자동 낚시는 이동 · 판매 설정을 모두 마쳐야 시작됩니다 · 덜 된 설정은 [시작] 을 누르면 차례로 안내",
                13, Guide.moveNeeded() ? Ui.YELLOW : Ui.GREEN, true), Ui.fill(this, 8));

        LinearLayout sell = section(pg, "판매");
        sell.addView(num("판매 최대 종류", "한 번에 파는 최대 종류 수 · 기본 100", Hub.sellMax, v -> Hub.sellMax = (int) clamp(v, 1, 500)), Ui.fill(this, 8));
        sell.addView(num("판매 클릭 추가 대기 (초)", "렉이 있으면 늘림 · 기본 0", Hub.sellDelay, v -> Hub.sellDelay = clamp(v, 0, 5)), Ui.fill(this, 8));

        LinearLayout saved = section(pg, "저장된 위치 · 길");
        posView = Ui.text(this, "", 12, Ui.MUTED, false);
        posView.setTypeface(Typeface.MONOSPACE);
        saved.addView(posView, Ui.fill(this, 6));
        TextView clearPos = Ui.button(this, "판매 위치와 낚시·판매 길 지우기", Ui.RED, v -> {
            for (String[] k : Seller.TALK) Hub.pos.remove(k[0]);
            for (String[] k : Seller.KEYS) Hub.pos.remove(k[0]);
            Hub.fishRoute = new com.acrux.mobile.core.Route();
            Hub.sellRoute = new com.acrux.mobile.core.Route();
            Hub.save();
            Hub.changed();
            Hub.log("판매 위치와 낚시·판매 길 지움", 'd');
        });
        LinearLayout.LayoutParams cp = Ui.wrap();
        cp.topMargin = Ui.dp(this, 8);
        saved.addView(clearPos, cp);

        // 길 복사 · 붙여넣기 · 기본 길로 — 다른 폰과 길을 나누거나, 기본 길을 만들 때 씀
        LinearLayout rs = section(pg, "길 공유");
        rs.addView(Ui.text(this, "판매 장소 길은 기본값이 들어 있습니다. 길을 다시 기록하면 그 길로 걷고, [기본값으로] 를 누르면 기본 길로 돌아갑니다. 기록한 길은 복사해서 다른 폰에 붙여 넣을 수 있습니다.",
                12, Ui.MUTED, false), Ui.fill(this, 6));
        LinearLayout rb = new LinearLayout(this);
        rb.addView(Ui.button(this, "내 길 복사", Ui.ACCENT, v -> copyRoutes()), Ui.wrap());
        LinearLayout.LayoutParams rl = Ui.wrap();
        rl.leftMargin = Ui.dp(this, 10);
        rb.addView(Ui.button(this, "길 붙여넣기", Ui.MUTED, v -> pasteRoutes()), rl);
        rs.addView(rb, Ui.fill(this, 6));
        for (boolean forSell : new boolean[]{false, true}) {             // 기본값이 있는 길만 [기본값으로]
            if (!com.acrux.mobile.core.DefaultRoutes.has(forSell)) continue;
            rs.addView(Ui.button(this, forSell ? "판매 장소 길 기본값으로" : "낚시 장소 길 기본값으로", Ui.RED, v -> {
                if (Hub.defaultRoute(forSell)) toast("이미 기본 길을 쓰는 중입니다.");
                else if (Hub.resetRoute(forSell)) toast("기본 길로 되돌렸습니다.");
            }), cp);
        }
    }

    /** 아이템 사용 — 자동 낚시와 따로인 기능 (켜 두면 자동 낚시 중에도 같이 씀) · 아이템 · 언제 · 조건은 직접 만듦 · 위치는 게임에서 직접 지정 */
    void buildItems(Page pg) {
        com.acrux.mobile.core.ItemUser.Cfg c = Hub.items.cfg;
        LinearLayout on = section(pg, "아이템 사용");
        on.addView(Ui.text(this, "정한 때가 되면 인벤토리에서 아이템을 사용 · 혼자서 돌리거나, 켜 두면 자동 낚시 중에도 던지기 전에 같이 씀",
                12, Ui.MUTED, false), Ui.fill(this, 6));
        on.addView(sw("아이템 사용", c.on, v -> {
            c.on = v;
            Hub.changed();
        }), Ui.fill(this, 6));
        itemState = Ui.text(this, "", 13, Ui.MUTED, true);
        on.addView(itemState, Ui.fill(this, 8));
        LinearLayout btns = new LinearLayout(this);
        btns.addView(Ui.button(this, "아이템 사용만 시작", Ui.ACCENT, v -> inGame(s -> {
            Hub.setUi(true);
            s.startMode("items");
        }, 1500)), Ui.wrap());
        LinearLayout.LayoutParams bl = Ui.wrap();
        bl.leftMargin = Ui.dp(this, 10);
        btns.addView(Ui.button(this, "지금 사용 테스트", Ui.MUTED, v -> inGame(s -> {
            Hub.setUi(true);
            s.startMode("itemtest");
        }, 1500)), bl);
        on.addView(btns, Ui.fill(this, 0));

        LinearLayout list = section(pg, "아이템");
        list.addView(Ui.text(this, "아이템마다 이름 (인벤토리 검색에 그대로 씀) · 개수 · 언제 쓸지 · 조건을 정함. 바이옴 관련은 바이옴 매크로가 켜져 있어야 함.",
                12, Ui.MUTED, false), Ui.fill(this, 6));
        itemsBox = new LinearLayout(this);
        itemsBox.setOrientation(LinearLayout.VERTICAL);
        list.addView(itemsBox, Ui.fill(this, 4));
        itemAdd = new LinearLayout(this);
        itemAdd.setOrientation(LinearLayout.HORIZONTAL);
        list.addView(itemAdd, Ui.fill(this, 10));
        drawItems();

        LinearLayout set = section(pg, "설정");
        set.addView(sw("다 쓰고 인벤토리 닫기", c.close, v -> c.close = v), Ui.fill(this, 6));
        set.addView(num("이름 일치율 (%)", "글자 읽기로 확인하는 기준 · 기본 70", c.match, v -> c.match = clamp(v, 1, 100)), Ui.fill(this, 8));

        LinearLayout ps = section(pg, "위치");
        itemPositions = Ui.text(this, "", 12, Ui.MUTED, false);
        itemPositions.setTypeface(Typeface.MONOSPACE);
        ps.addView(itemPositions, Ui.fill(this, 6));
        ps.addView(Ui.text(this, "인벤토리 → Items 를 연 채로 게임에서 버튼 위치를 지정하세요.", 12, Ui.MUTED, false), Ui.fill(this, 8));
        ps.addView(Ui.button(this, "게임에서 위치 지정", Ui.ACCENT, v -> inGame(s -> {
            Hub.setUi(true);
            s.page = "items";
            s.showPage("items");
        }, 0)), Ui.wrap());
    }

    LinearLayout itemsBox, itemAdd;
    /** 언제 — 종류 · 보이는 이름 */
    static final String[][] ITEM_TRIGGERS = {
            {com.acrux.mobile.core.ItemUser.EVERY, "몇 분마다"},
            {com.acrux.mobile.core.ItemUser.BIOME, "이 바이옴이 되면"},
            {com.acrux.mobile.core.ItemUser.BIOME_CHANGE, "바이옴이 바뀌면"},
            {com.acrux.mobile.core.ItemUser.START, "시작할 때 한 번"},
    };
    /** 기본 아이템 (빠져 있으면 [+ 이름] 으로 다시 넣음) */
    static final Object[][] ITEM_TEMPLATES = {{"Strange Controller", 10.5}, {"Biome Randomizer", 18.0}};

    static String triggerName(String t) {
        for (String[] x : ITEM_TRIGGERS) if (x[0].equals(t)) return x[1];
        return t;
    }

    /** 고를 수 있는 바이옴 (NORMAL + 바이옴 매크로가 아는 것) */
    static String[] biomeChoices() {
        java.util.TreeSet<String> s = new java.util.TreeSet<>(Biome.TARGET);
        s.add("NORMAL");
        s.addAll(Biome.SHOW.keySet());
        return s.toArray(new String[0]);
    }

    static String biomeList(java.util.Set<String> bs, String none) {
        if (bs.isEmpty()) return Ui.tr(none);
        StringBuilder b = new StringBuilder();
        for (String x : bs) b.append(b.length() > 0 ? ", " : "").append(Biome.show(x));
        return b.toString();
    }

    /** 아이템 목록 다시 그리기 (추가 · 삭제 · 언제 종류를 바꿨을 때) */
    void drawItems() {
        if (itemsBox == null) return;
        itemsBox.removeAllViews();
        java.util.List<com.acrux.mobile.core.ItemUser.Item> its = Hub.items.items;
        if (its.isEmpty()) itemsBox.addView(Ui.text(this, "아이템이 없음 — 아래에서 추가하세요", 12, Ui.MUTED, false), Ui.fill(this, 4));
        for (com.acrux.mobile.core.ItemUser.Item it : its) itemsBox.addView(itemCard(it), Ui.fill(this, 8));
        itemAdd.removeAllViews();
        itemAdd.addView(Ui.button(this, "+ 새 아이템", Ui.ACCENT, v -> {
            com.acrux.mobile.core.ItemUser.Item n = new com.acrux.mobile.core.ItemUser.Item();
            n.min = 10;
            Hub.items.items.add(n);
            itemsChanged(true);
        }), Ui.wrap());
        for (Object[] t : ITEM_TEMPLATES) {
            boolean has = false;
            for (com.acrux.mobile.core.ItemUser.Item it : its) has |= it.name.trim().equalsIgnoreCase((String) t[0]);
            if (has) continue;
            LinearLayout.LayoutParams lp = Ui.wrap();
            lp.leftMargin = Ui.dp(this, 8);
            itemAdd.addView(Ui.button(this, "+ " + t[0], Ui.MUTED, v -> {
                Hub.items.items.add(com.acrux.mobile.core.ItemUser.Item.of((String) t[0], (Double) t[1]));
                itemsChanged(true);
            }), lp);
        }
    }

    void itemsChanged(boolean redraw) {
        Hub.save();
        Hub.changed();
        if (redraw) drawItems();
    }

    /** 아이템 하나: 켜기 · 이름 · 삭제 / 언제 (+ 분 · 바이옴 · 횟수) / 개수 / 조건 (이 바이옴일 때만 · 아닐 때만) */
    View itemCard(com.acrux.mobile.core.ItemUser.Item it) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        int p = Ui.dp(this, 12);
        card.setPadding(p, Ui.dp(this, 10), p, Ui.dp(this, 12));
        card.setBackground(new Ui.Deco(this, Ui.BG, Ui.LINE, Ui.LINE, true, 8, 1.5f));

        LinearLayout top = new LinearLayout(this);
        top.setGravity(Gravity.CENTER_VERTICAL);
        Switch s = new Switch(this);
        Ui.tint(s);
        s.setChecked(it.on);
        s.setOnCheckedChangeListener((v, c) -> {
            it.on = c;
            itemsChanged(false);
        });
        top.addView(s, Ui.wrap());
        View name = field(Ui.tr("아이템 이름 (예: Heavenly Potion)"), it.name, false, v -> {
            if (v.equals(it.name)) return;
            it.name = v;
            Hub.save();
        });
        LinearLayout.LayoutParams nl = Ui.weight();
        nl.leftMargin = Ui.dp(this, 8);
        top.addView(name, nl);
        LinearLayout.LayoutParams dl = Ui.wrap();
        dl.leftMargin = Ui.dp(this, 8);
        top.addView(Ui.button(this, "삭제", Ui.RED, v -> new android.app.AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                .setTitle(Ui.tr("아이템을 삭제할까요?"))
                .setMessage(it.name.trim().isEmpty() ? "?" : it.name.trim())
                .setPositiveButton(Ui.tr("삭제"), (d, w) -> {
                    Hub.items.items.remove(it);
                    itemsChanged(true);
                })
                .setNegativeButton(Ui.tr("취소"), null).show()), dl);
        card.addView(top, Ui.fill(this, 0));

        // 언제
        TextView when = Ui.button(this, I18n.f("언제: {0}", Ui.tr(triggerName(it.trigger))), Ui.ACCENT, null);
        when.setOnClickListener(v -> {
            android.widget.PopupMenu pm = new android.widget.PopupMenu(this, when);
            for (int i = 0; i < ITEM_TRIGGERS.length; i++) pm.getMenu().add(0, i, i, Ui.tr(ITEM_TRIGGERS[i][1]));
            pm.setOnMenuItemClickListener(mi -> {
                it.trigger = ITEM_TRIGGERS[mi.getItemId()][0];
                it.pending = false;
                itemsChanged(true);
                return true;
            });
            pm.show();
        });
        card.addView(when, Ui.fill(this, 10));
        switch (it.trigger) {
            case com.acrux.mobile.core.ItemUser.EVERY:
                card.addView(num("몇 분마다", "0.1분 이상", it.min, v -> it.min = clamp(v, 0.1, 1440)), Ui.fill(this, 8));
                break;
            case com.acrux.mobile.core.ItemUser.BIOME:
                card.addView(biomePick("어떤 바이옴이 되면", "바이옴 고르기", it.biomes), Ui.fill(this, 8));
                break;
            case com.acrux.mobile.core.ItemUser.BIOME_CHANGE:
                card.addView(Ui.text(this, "바이옴이 다른 바이옴으로 바뀔 때마다 한 번", 12, Ui.MUTED, false), Ui.fill(this, 6));
                break;
            default:
                card.addView(Ui.text(this, "아이템 사용 · 자동 낚시를 시작할 때 한 번", 12, Ui.MUTED, false), Ui.fill(this, 6));
        }
        card.addView(num("개수", "한 번에 쓰는 개수 · 가진 것보다 많으면 가진 만큼", it.amount, v -> it.amount = (int) clamp(Math.round(v), 1, 99)), Ui.fill(this, 8));
        // 조건
        card.addView(Ui.text(this, "조건", 13, Ui.FG, true), Ui.fill(this, 10));
        card.addView(biomePick("이 바이옴일 때만", "상관없음", it.only), Ui.fill(this, 4));
        card.addView(biomePick("이 바이옴이 아닐 때만", "없음", it.not), Ui.fill(this, 4));
        return card;
    }

    /** 하나 고르기 줄 (누르면 목록) — names 는 한국어 (보일 때 번역) */
    View choice(String title, String[] names, java.util.function.IntSupplier get, java.util.function.IntConsumer set) {
        TextView btn = Ui.button(this, Ui.tr(names[Math.max(0, Math.min(names.length - 1, get.getAsInt()))]), Ui.MUTED, null);
        btn.setOnClickListener(v -> {
            android.widget.PopupMenu pm = new android.widget.PopupMenu(this, btn);
            for (int i = 0; i < names.length; i++) pm.getMenu().add(0, i, i, Ui.tr(names[i]));
            pm.setOnMenuItemClickListener(mi -> {
                set.accept(mi.getItemId());
                btn.setText(Ui.tr(names[mi.getItemId()]));
                Hub.save();
                Hub.changed();
                return true;
            });
            pm.show();
        });
        return row(title, "", null, btn);
    }

    /** 바이옴 여러 개 고르기 줄 (누르면 목록 창) */
    View biomePick(String title, String none, java.util.Set<String> set) {
        TextView val = Ui.text(this, biomeList(set, none), 12, set.isEmpty() ? Ui.MUTED : Ui.FG, false);
        TextView btn = Ui.button(this, "고르기", Ui.MUTED, null);
        btn.setOnClickListener(v -> {
            String[] all = biomeChoices();
            boolean[] on = new boolean[all.length];
            String[] shown = new String[all.length];
            for (int i = 0; i < all.length; i++) {
                on[i] = set.contains(all[i]);
                shown[i] = Biome.show(all[i]);
            }
            new android.app.AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                    .setTitle(Ui.tr(title))
                    .setMultiChoiceItems(shown, on, (d, i, c) -> on[i] = c)
                    .setPositiveButton(Ui.tr("확인"), (d, w) -> {
                        set.clear();
                        for (int i = 0; i < all.length; i++) if (on[i]) set.add(all[i]);
                        val.setText(biomeList(set, none));
                        val.setTextColor(set.isEmpty() ? Ui.MUTED : Ui.FG);
                        itemsChanged(false);
                    })
                    .setNeutralButton(Ui.tr("모두 해제"), (d, w) -> {
                        set.clear();
                        val.setText(biomeList(set, none));
                        val.setTextColor(Ui.MUTED);
                        itemsChanged(false);
                    })
                    .setNegativeButton(Ui.tr("취소"), null).show();
        });
        return row(title, "", val, btn);
    }

    /** 로블록스를 앞으로 가져온 뒤 (ms 뒤) Acrux 창에서 할 일 — 접근성 · 로블록스가 없으면 안내 */
    void inGame(java.util.function.Consumer<TapService> then, long ms) {
        TapService service = TapService.instance;
        if (service == null || !TapService.bringFront(TapService.roblox == null ? "com.roblox.client" : TapService.roblox)) {
            android.widget.Toast.makeText(this, Ui.tr("접근성 권한과 Roblox 설치 상태를 확인하세요."), android.widget.Toast.LENGTH_LONG).show();
            return;
        }
        if (ms <= 0) then.accept(service);
        else Hub.main.postDelayed(() -> then.accept(service), ms);
    }

    void toast(String msg) {
        android.widget.Toast.makeText(this, Ui.tr(msg), android.widget.Toast.LENGTH_LONG).show();
    }

    /** [내 길 복사] — 직접 기록한 낚시 · 판매 길을 클립보드로 */
    void copyRoutes() {
        if (Hub.fishRoute.isEmpty() && Hub.sellRoute.isEmpty()) {
            toast("복사할 길이 없습니다. 먼저 길을 기록하세요.");
            return;
        }
        android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
        if (cm == null) return;
        cm.setPrimaryClip(android.content.ClipData.newPlainText("Acrux routes", Hub.exportRoutes()));
        toast("길을 복사했습니다.");
    }

    /** [길 붙여넣기] — 클립보드의 길로 바꿈 */
    void pasteRoutes() {
        android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
        CharSequence t = null;
        if (cm != null && cm.hasPrimaryClip() && cm.getPrimaryClip() != null && cm.getPrimaryClip().getItemCount() > 0)
            t = cm.getPrimaryClip().getItemAt(0).coerceToText(this);
        int n = t == null ? 0 : Hub.importRoutes(t.toString());
        toast(n > 0 ? "길을 붙여 넣었습니다." : "클립보드에 Acrux 길이 없습니다.");
    }

    /** 아이템 사용 칸의 상태 + 저장된 위치 (refresh 에서) */
    void showItems() {
        if (itemState == null) return;
        com.acrux.mobile.core.ItemUser iu = Hub.items;
        String miss = com.acrux.mobile.core.ItemUser.missing(Hub.pos);
        int n = com.acrux.mobile.core.ItemUser.saved(Hub.pos), all = TapService.itemSlots();
        String st;
        int col;
        if (!iu.cfg.on) {
            st = Ui.tr("꺼짐");
            col = Ui.MUTED;
        } else if (miss != null) {
            st = I18n.f("위치 {0} / {1} 저장됨", n, all) + " — " + Ui.tr("게임에서 위치 지정");
            col = Ui.YELLOW;
        } else {
            StringBuilder b = new StringBuilder(Ui.tr("켜짐"));
            boolean going = Hub.running() && ("run".equals(Hub.mode) || "items".equals(Hub.mode));
            double t = com.acrux.mobile.core.ItemUser.now();
            int shown = 0;
            for (com.acrux.mobile.core.ItemUser.Item it : iu.items) {
                if (!it.on || it.name.trim().isEmpty()) continue;
                shown++;
                b.append("\n").append(it.name.trim()).append(" · ").append(com.acrux.mobile.core.ItemUser.describe(it));
                if (going) {
                    double left = iu.left(it, t);
                    if (left >= 0) b.append(" · ").append(left <= 0 ? Ui.tr("곧 사용") : I18n.f("{0}분 뒤", TapService.fmt(Math.ceil(left / 6) / 10.0)));
                    else if (it.pending) b.append(" · ").append(Ui.tr("곧 사용"));
                }
                if (it.used > 0) b.append(" · ").append(I18n.f("{0}번 사용", it.used));
            }
            if (shown == 0) b.append("\n").append(Ui.tr("켜 둔 아이템이 없음"));
            else if (!going) b.append("\n").append(Ui.tr("[아이템 사용만 시작] 또는 자동 낚시를 시작하면 사용"));
            st = b.toString();
            col = Ui.GREEN;
        }
        itemState.setText(st);
        itemState.setTextColor(col);
        StringBuilder ps = new StringBuilder();
        for (String[] k : com.acrux.mobile.core.ItemUser.KEYS) line(ps, Ui.tr(k[1]), Hub.pos.get(k[0]));
        for (String[] k : com.acrux.mobile.core.ItemUser.OCR) line(ps, Ui.tr(k[1]), Hub.pos.get(k[0]));
        itemPositions.setText(ps.toString().trim());
    }

    // ---------------------------------------------------------------- 기록
    // ---- 바이옴 (무선 디버깅으로 로블록스 로그 읽기 · PC 버전과 같은 방식 · 1단계: 로그에 바이옴 줄이 있는지 테스트)
    TextView adbState, testBtn, testOut;
    volatile boolean biomeTesting;
    final java.util.ArrayDeque<String> testLines = new java.util.ArrayDeque<>();

    void buildBiome(Page pg) {
        // 바이옴 매크로 켜고 끄기 — 탭 맨 위
        LinearLayout top = section(pg, "바이옴 매크로");
        biomeState = Ui.text(this, "", 13, Ui.MUTED, true);
        top.addView(biomeState, Ui.fill(this, 6));
        biomeSw = (Switch) sw("바이옴 매크로 켜기", Biome.on(), on -> Biome.set(this, on));
        top.addView(biomeSw, Ui.fill(this, 8));

        LinearLayout c = section(pg, "무선 디버깅 연결");
        c.addView(Ui.text(this, "로블록스 로그로 바이옴을 읽으려면 로그를 읽을 권한이 필요해요. "
                + "안드로이드의 무선 디버깅 기능으로 Acrux 가 이 폰에 직접 연결해요 [ 안드로이드 11 이상, 와이파이 필요 ]", 13, Ui.MUTED, false), Ui.fill(this, 6));
        adbState = Ui.text(this, "", 13, Ui.MUTED, true);
        c.addView(adbState, Ui.fill(this, 10));
        String[] steps = {
                "1. 설정 → 휴대전화 정보 → 소프트웨어 정보 → '빌드 번호' 7번 눌러서 개발자 옵션 켜기",
                "2. 아래 [페어링 시작] → 개발자 옵션 → 무선 디버깅 켜기 → '페어링 코드로 기기 페어링'",
                "3. 코드 창을 띄운 채로 화면 위를 내려서 Acrux 알림의 [코드 입력] 에 6자리 코드",
                "4. 한 번 페어링하면 다음부터는 무선 디버깅만 켜져 있으면 [연결] (재부팅 · 와이파이가 바뀌면 다시 켜기)"};
        for (String st : steps) c.addView(Ui.text(this, st, 13, Ui.FG, false), Ui.fill(this, 4));
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.addView(Ui.button(this, "페어링 시작", Ui.ACCENT, v -> startPair()), Ui.wrap());
        LinearLayout.LayoutParams g = Ui.wrap();
        g.leftMargin = Ui.dp(this, 8);
        row.addView(Ui.button(this, "연결", Ui.MUTED, v -> adbConnect(true)), g);
        LinearLayout.LayoutParams g2 = Ui.wrap();
        g2.leftMargin = Ui.dp(this, 8);
        row.addView(Ui.button(this, "개발자 옵션", Ui.MUTED, v -> openDevSettings()), g2);
        c.addView(row, Ui.fill(this, 12));

        // 바이옴 알림 (웹후크)
        LinearLayout bm = section(pg, "바이옴 알림");
        bm.addView(Ui.text(this, "디스코드 웹후크 (여러 개면 줄바꿈)", 13, Ui.FG, true), Ui.fill(this, 4));
        bm.addView(field("https://discord.com/api/webhooks/…", Hub.prefs().getString("biomeHooks", ""), true,
                v -> Hub.prefs().edit().putString("biomeHooks", v).apply()), Ui.fill(this, 4));
        bm.addView(Ui.text(this, "비공개 서버 링크", 13, Ui.FG, true), Ui.fill(this, 10));
        bm.addView(field("https://www.roblox.com/share?code=…", Biome.ps(), false,
                v -> Hub.prefs().edit().putString("biomePs", v).apply()), Ui.fill(this, 4));
        bm.addView(sw("레어 바이옴 @everyone [ GLITCHED, DREAMSPACE, CYBERSPACE ]", Biome.everyone(),
                on -> Hub.prefs().edit().putBoolean("biomeEveryone", on).apply()), Ui.fill(this, 10));
        bm.addView(sw("안전 모드", Biome.safe(), on -> {
            Hub.prefs().edit().putBoolean("biomeSafe", on).apply();
            Hub.changed();
        }), Ui.fill(this, 10));
        bm.addView(Ui.text(this, "서버 ID 가 1분 이상 그대로일 때만 바이옴 알림을 보내요 · 다른 사람 서버에 잠깐 들어갔을 때 알림이 안 가게 · 미니 UI 의 안내를 누르면 타이머 건너뛰기", 12, Ui.MUTED, false), Ui.fill(this, 4));
        bm.addView(Ui.button(this, "웹후크 테스트", Ui.MUTED, v -> {
            if (Biome.hooks().isEmpty()) {
                Hub.log("웹후크를 먼저 입력해 주세요", 'y');
                return;
            }
            Biome.sendAll(Biome.test());
            Hub.log("웹후크 테스트를 보냈어요", 'c');
        }), Ui.fill(this, 10));
        showBiome();

        LinearLayout t = section(pg, "바이옴 로그 테스트");
        t.addView(Ui.text(this, "모바일 로블록스가 바이옴 정보를 로그에 남기는지 확인해요.", 13, Ui.MUTED, false), Ui.fill(this, 6));
        t.addView(Ui.text(this, "무선 디버깅을 연결한 뒤 [테스트 시작] → 로블록스로 Sol's RNG 에 들어가서 90초 동안 두기 (바이옴이 바뀌는 때면 더 좋아요). 결과는 로그 칸에 떠요.", 13, Ui.FG, false), Ui.fill(this, 6));
        testBtn = Ui.button(this, biomeTesting ? "테스트 중…" : "테스트 시작 (90초)", Ui.ACCENT, v -> biomeTest());
        t.addView(testBtn, Ui.fill(this, 10));
        t.addView(Ui.text(this, "결과 (로그 칸에도 같이 떠요 · 끝나면 알림)", 12, Ui.MUTED, true), Ui.fill(this, 10));
        testOut = Ui.text(this, "", 12, Ui.FG, false);
        testOut.setTextIsSelectable(true);
        testOut.setBackgroundColor(Ui.FIELD);
        testOut.setPadding(Ui.dp(this, 10), Ui.dp(this, 8), Ui.dp(this, 10), Ui.dp(this, 8));
        t.addView(testOut, Ui.fill(this, 4));
        showTestOut();
        refreshAdb();
        if (Adb.supported()) new Thread(() -> {                // 켜져 있으면 조용히 연결해 둠
            Adb.connect(getApplicationContext());
            runOnUiThread(this::refreshAdb);
        }, "acrux-adb").start();
    }

    TextView biomeState;
    Switch biomeSw;

    void showBiome() {
        if (biomeState == null) return;
        if (biomeSw != null && biomeSw.isChecked() != Biome.on()) biomeSw.setChecked(Biome.on());   // 미니 UI 의 [바이옴] 으로 바꿨을 때
        String st = Biome.on() ? Biome.status : "꺼짐";
        String sf = Biome.waiting() ? " · " + Ui.tr("안전 모드 " + Biome.safeLeft() + "초 · " + Biome.show(Biome.held) + " 알림 대기") : "";
        Ui.set(biomeState, "지금 바이옴: " + Biome.show(Biome.current) + " · " + Ui.tr(st) + sf);
        biomeState.setTextColor(Biome.watching ? Ui.GREEN : Ui.MUTED);
    }

    interface Str {
        void set(String v);
    }

    /** 글자 입력칸 (포커스를 잃으면 저장) */
    View field(String hint, String value, boolean multi, Str on) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setHintTextColor(Ui.MUTED);
        e.setText(value);
        e.setTextColor(Ui.FG);
        e.setTextSize(13);
        e.setBackground(Ui.field(this));
        e.setPadding(Ui.dp(this, 10), Ui.dp(this, 8), Ui.dp(this, 10), Ui.dp(this, 8));
        e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI | (multi ? InputType.TYPE_TEXT_FLAG_MULTI_LINE : 0));
        if (multi) e.setMinLines(2);
        else e.setSingleLine(true);
        e.setOnFocusChangeListener((v, has) -> {
            if (!has) on.set(e.getText().toString().trim());
        });
        e.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence a, int b, int c, int d) {}
            public void onTextChanged(CharSequence a, int b, int c, int d) {}
            public void afterTextChanged(android.text.Editable a) {
                on.set(a.toString().trim());
            }
        });
        return e;
    }

    void refreshAdb() {
        if (adbState == null) return;
        if (!Adb.supported()) {
            Ui.set(adbState, "✗ 안드로이드 11 이상만 돼요");
            adbState.setTextColor(Ui.RED);
        } else if (Adb.connected) {
            Ui.set(adbState, "✓ 연결됨");
            adbState.setTextColor(Ui.GREEN);
        } else {
            Ui.set(adbState, "· 연결 안 됨");
            adbState.setTextColor(Ui.MUTED);
        }
    }

    void openDevSettings() {
        try {
            startActivity(new Intent(android.provider.Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS));
        } catch (RuntimeException e) {
            Hub.log("개발자 옵션이 아직 꺼져 있어요 — 설정 → 휴대전화 정보 → 소프트웨어 정보 → '빌드 번호' 7번", 'y');
        }
    }

    void startPair() {
        if (!Adb.supported()) {
            Hub.log("무선 디버깅 페어링은 안드로이드 11 이상만 돼요", 'r');
            return;
        }
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS}, 41);
        }
        Adb.showPairNotice(this, "무선 디버깅 → '페어링 코드로 기기 페어링' 창을 띄운 채로 여기 [코드 입력] 에 6자리 코드를 넣으세요");
        Hub.log("페어링: 무선 디버깅 → '페어링 코드로 기기 페어링' → 알림 칸의 Acrux [코드 입력] 에 6자리 코드", 'c');
        openDevSettings();
    }

    void adbConnect(boolean say) {
        new Thread(() -> {
            String r = Adb.connect(getApplicationContext());
            if (say) {
                switch (r) {
                    case "ok": Hub.log("무선 디버깅 연결됨", 'g'); break;
                    case "pair": Hub.log("페어링이 먼저 필요해요 — [페어링 시작]", 'y'); break;
                    case "old": Hub.log("안드로이드 11 이상만 돼요", 'r'); break;
                    default: Hub.log("연결 안 됨 — 개발자 옵션 → 무선 디버깅이 켜져 있는지 · 와이파이에 연결돼 있는지 확인", 'y'); break;
                }
            }
            runOnUiThread(this::refreshAdb);
        }, "acrux-adb").start();
    }

    /** 테스트 결과 한 줄 → 로그 칸 + 바이옴 칸 결과 상자 */
    void say(String msg, char color) {
        Hub.log(msg, color);
        synchronized (testLines) {
            testLines.addLast(Ui.tr(msg));
            while (testLines.size() > 60) testLines.pollFirst();
        }
        runOnUiThread(this::showTestOut);
    }

    void showTestOut() {
        if (testOut == null) return;
        String txt;
        synchronized (testLines) {
            txt = testLines.isEmpty() ? Ui.tr("아직 테스트 안 함") : String.join("\n", testLines);
        }
        testOut.setText(txt);
        if (testBtn != null) {
            Ui.set(testBtn, biomeTesting ? "테스트 중… (로블록스로 가세요)" : "테스트 시작 (90초)");
            testBtn.setAlpha(biomeTesting ? 0.5f : 1f);
        }
    }

    /** 1단계 테스트: ① 지금까지 쌓인 로그 ② 로블록스 폴더의 로그 파일 ③ 90초 동안 새로 나오는 로그 — 바이옴 줄이 있는지 */
    void biomeTest() {
        if (biomeTesting) {
            say("바이옴 로그 테스트가 이미 진행 중이에요", 'y');
            return;
        }
        biomeTesting = true;
        synchronized (testLines) {
            testLines.clear();
        }
        showTestOut();
        say("바이옴 로그 테스트 시작 — 지금 로블록스로 Sol's RNG 에 들어가 주세요 (90초)", 'c');
        new Thread(() -> {
            android.content.Context ctx = getApplicationContext();
            int[] hits = {0};
            try {
                String r = Adb.connect(ctx);
                runOnUiThread(this::refreshAdb);
                if (!r.equals("ok")) {
                    say(r.equals("pair") ? "테스트 못 함 — 무선 디버깅 페어링이 먼저 필요해요" : "테스트 못 함 — 무선 디버깅이 연결 안 됨 (개발자 옵션 → 무선 디버깅 켜기)", 'r');
                    return;
                }
                java.util.function.Consumer<String> show = l -> {
                    hits[0]++;
                    if (hits[0] <= 40) say("  " + (l.length() > 220 ? l.substring(0, 220) + "…" : l), 'g');
                };
                say("① 쌓인 로그에서 찾는 중", 'c');
                Adb.shell(ctx, "logcat -d -v brief 2>&1 | grep -i -E 'bloxstrap|biome' | tail -n 15", 20000, show);
                int h1 = hits[0];
                say("① " + h1 + "줄", h1 > 0 ? 'g' : 'y');
                say("② 로블록스 폴더의 로그 파일", 'c');
                int[] files = {0};
                Adb.shell(ctx, "ls /sdcard/Android/data/com.roblox.client/files 2>&1 | head -n 20; "
                        + "find /sdcard/Android/data/com.roblox.client -maxdepth 6 -iname '*log*' 2>/dev/null | head -n 15", 20000, l -> {
                    files[0]++;
                    if (files[0] <= 35) say("  " + l, 'c');
                });
                Adb.shell(ctx, "for f in $(grep -rli 'BloxstrapRPC' /sdcard/Android/data/com.roblox.client 2>/dev/null | head -n 3); do echo \"== $f\"; grep -i 'BloxstrapRPC' \"$f\" | tail -n 3; done", 30000, show);
                int h2 = hits[0] - h1;
                say("② " + h2 + "줄", h2 > 0 ? 'g' : 'y');
                say("③ 90초 동안 새로 나오는 로그 지켜보는 중 (로블록스를 켜 두세요)", 'c');
                int[] seen = {0};
                long until = System.currentTimeMillis() + 90000;
                Thread tick = new Thread(() -> {                   // 떠 있는 Acrux 창에 남은 시간
                    while (System.currentTimeMillis() < until && biomeTesting) {
                        Hub.state = Ui.tr("바이옴 로그 테스트 중") + " · " + Math.max(0, (until - System.currentTimeMillis()) / 1000) + "s";
                        Hub.changed();
                        try {
                            Thread.sleep(1000);
                        } catch (InterruptedException e) {
                            return;
                        }
                    }
                }, "acrux-biome-tick");
                tick.setDaemon(true);
                tick.start();
                Adb.shell(ctx, "logcat -T 1 -v brief", 90000, l -> {
                    seen[0]++;
                    String low = l.toLowerCase(java.util.Locale.ROOT);
                    if (low.contains("bloxstrap") || low.contains("biome")) show.accept(l);
                });
                int h3 = hits[0] - h1 - h2;
                say("③ 로그 " + seen[0] + "줄 중 바이옴 " + h3 + "줄", h3 > 0 ? 'g' : 'y');
                if (hits[0] > 0) say("결과: 바이옴 줄 발견 — 위의 바이옴 매크로를 쓸 수 있어요", 'g');
                else if (seen[0] > 0) say("결과: 로그는 읽히는데 바이옴 줄이 없음 — Sol's RNG 에 들어가 있었는지 확인하고 한 번 더 · 그래도 없으면 모바일 로블록스가 바이옴 정보를 안 남기는 것", 'y');
                else say("결과: 로그를 하나도 못 읽음 — 이 기록을 캡처해서 보내 주세요", 'r');
            } catch (Throwable th) {
                say("바이옴 로그 테스트 오류: " + th, 'r');
            } finally {
                biomeTesting = false;
                Hub.state = "대기";
                Hub.changed();
                runOnUiThread(this::showTestOut);
                Adb.notifyDone(ctx, hits[0] > 0 ? "바이옴 줄 발견! 앱의 바이옴 칸에서 결과를 확인해 주세요" : "끝 — 앱의 바이옴 칸에서 결과를 확인해 주세요");
            }
        }, "acrux-biome-test").start();
    }

    void buildLog(Page pg) {
        LinearLayout lg = section(pg, "로그");
        lg.addView(Ui.text(this, "최근 기록 (최대 300줄)", 12, Ui.MUTED, false));
        logView = Ui.text(this, "", 12, Ui.MUTED, false);
        logView.setTypeface(Typeface.MONOSPACE);
        logView.setTextIsSelectable(true);
        lg.addView(logView, Ui.fill(this, 8));
        TextView clear = Ui.button(this, "기록 지우기", Ui.MUTED, v -> Hub.clearLogs());
        LinearLayout.LayoutParams lp = Ui.wrap();
        lp.topMargin = Ui.dp(this, 10);
        lg.addView(clear, lp);

        // 크래시 기록 (앱이 꺼졌을 때 남은 오류 내용 · 기종 · 안드로이드 버전) — 복사해서 보내면 원인을 바로 앎
        String crash = Crash.read();
        if (crash != null) {
            LinearLayout cr = section(pg, "크래시 기록");
            cr.addView(Ui.text(this, "지난번에 앱이 꺼진 이유 · 기종 · 안드로이드 버전 (개인 정보 없음)", 12, Ui.MUTED, false));
            TextView ct = Ui.text(this, "", 11, Ui.RED, false);
            ct.setText(crash);
            ct.setTypeface(Typeface.MONOSPACE);
            ct.setTextIsSelectable(true);
            cr.addView(ct, Ui.fill(this, 8));
            LinearLayout cb = new LinearLayout(this);
            cb.setOrientation(LinearLayout.HORIZONTAL);
            cb.addView(Ui.button(this, "복사", Ui.ACCENT, v -> {
                android.content.ClipboardManager cm = getSystemService(android.content.ClipboardManager.class);
                if (cm != null) cm.setPrimaryClip(android.content.ClipData.newPlainText("Acrux crash", crash));
                Hub.log("크래시 기록 복사됨", 'g');
            }));
            LinearLayout.LayoutParams dl = Ui.wrap();
            dl.leftMargin = Ui.dp(this, 8);
            cb.addView(Ui.button(this, "지우기", Ui.MUTED, v -> {
                Crash.clear();
                Hub.log("크래시 기록 지움", 'd');
                recreate();
            }), dl);
            cr.addView(cb, Ui.fill(this, 10));
        }
    }

    // ---------------------------------------------------------------- 설정
    void buildSettings(Page pg) {
        LinearLayout up = section(pg, "업데이트");
        updState = Ui.text(this, "", 13, Ui.MUTED, false);
        updBtn = Ui.button(this, "확인", Ui.ACCENT, v -> {
            if (Updater.newVer != null) Updater.download(this);
            else Updater.check(this, false);
        });
        up.addView(row("Acrux Mobile V" + version(), I18n.f("지금 V{0} · 새 버전이 나오면 받아서 바로 설치 (설정은 그대로)", version()), updState, updBtn), Ui.fill(this, 8));
        up.addView(sw("앱을 켤 때 자동으로 업데이트", Hub.autoUpdate, on -> Hub.autoUpdate = on), Ui.fill(this, 8));
        updNotes = Ui.text(this, "", 12, Ui.MUTED, false);
        up.addView(updNotes, Ui.fill(this, 4));

        // 버그 보고 — BugReport
        LinearLayout bug = section(pg, "버그 보고");
        bug.addView(Ui.text(this, "매크로가 막히면 매크로 기록 · 게임 화면 (스크린샷 · 최근 1분 클립) · 기기 이름 · 안드로이드 · 앱 버전을 개발자에게 보냄. 전화번호 같은 개인 정보는 보내지 않고, 다른 앱 화면 · 알림은 찍지 않음.",
                12, Ui.MUTED, false), Ui.fill(this, 8));
        bug.addView(sw("버그가 나면 자동으로 보고", BugReport.on, v -> BugReport.on = v), Ui.fill(this, 6));
        bug.addView(sw("최근 1분 클립도 같이 보내기", BugReport.clip, v -> BugReport.clip = v), Ui.fill(this, 8));
        // 고화질 클립 (웹사이트용) — 화질 · FPS 는 자동 (폰 성능) 또는 직접 · 디스코드엔 늘 가벼운 클립
        bug.addView(Ui.text(this, "디스코드에는 지금처럼 가벼운 클립 (4fps · 가로 800) 이 올라가고, 고화질 클립은 웹사이트에만 저장됨. 화질 · FPS 를 올리면 폰이 더 뜨거워지고 매크로가 느려질 수 있음.",
                12, Ui.MUTED, false), Ui.fill(this, 4));
        hdPlan = Ui.text(this, "", 12, Ui.FG, false);
        bug.addView(choice("클립 화질", HdClip.QUALITY_NAMES, () -> HdClip.quality, i -> HdClip.quality = i), Ui.fill(this, 8));
        String[] fpsNames = new String[HdClip.FPS_CHOICES.length];
        for (int i = 0; i < fpsNames.length; i++) fpsNames[i] = HdClip.FPS_CHOICES[i] == 0 ? "자동" : HdClip.FPS_CHOICES[i] + "fps";
        bug.addView(choice("클립 FPS", fpsNames, () -> {
            for (int i = 0; i < HdClip.FPS_CHOICES.length; i++) if (HdClip.FPS_CHOICES[i] == HdClip.fps) return i;
            return 0;
        }, i -> HdClip.fps = HdClip.FPS_CHOICES[i]), Ui.fill(this, 6));
        bug.addView(hdPlan, Ui.fill(this, 6));
        bug.addView(sw("고화질 클립은 와이파이에서만 보내기", HdClip.wifiOnly, v -> HdClip.wifiOnly = v), Ui.fill(this, 8));
        LinearLayout.LayoutParams bbp = Ui.wrap();
        bbp.topMargin = Ui.dp(this, 4);
        bug.addView(Ui.button(this, "지금 버그 신고", Ui.ACCENT, v -> {
            if (BugReport.manual()) android.widget.Toast.makeText(this, Ui.tr("버그 신고를 보내는 중 — 로그 탭에서 결과를 볼 수 있음"), android.widget.Toast.LENGTH_LONG).show();
        }), bbp);

        // 디스코드 연결 (매크로 봇) — DiscordLink
        LinearLayout dc = section(pg, "디스코드 연결");
        dc.addView(Ui.text(this, "연결하면 디스코드 봇 (/상태 · /통계 · /로그) 으로 이 매크로를 볼 수 있음", 12, Ui.MUTED, false));
        dcState = Ui.text(this, "", 13, Ui.FG, true);
        dc.addView(dcState, Ui.fill(this, 10));
        dcBtn = Ui.button(this, "디스코드 로그인", Ui.ACCENT, v -> {
            if (DiscordLink.linked()) DiscordLink.logout();
            else if (DiscordLink.code != null) DiscordLink.cancel();
            else DiscordLink.login(this);
            showDiscord();
        });
        LinearLayout.LayoutParams dbp = Ui.wrap();
        dbp.topMargin = Ui.dp(this, 8);
        dc.addView(dcBtn, dbp);
        dc.addView(Ui.text(this, "봇 명령이 왔을 때만 보냄: /상태 = 작동 여부 · 지금 하는 일 · 바이옴 · /통계 = 통계 · /로그 = 최근 기록 · 평소에는 데이터 없이 요청이 왔는지만 확인 · 화면은 안 보냄 · acruxmacro.com/link 에서도 끊을 수 있음",
                12, Ui.MUTED, false), Ui.fill(this, 6));
        showDiscord();

        LinearLayout win = section(pg, "조작 창");
        win.addView(Ui.text(this, "떠 있는 Acrux 창 · 어디든 잡고 끌면 움직임", 12, Ui.MUTED, false));
        uiBtn2 = Ui.button(this, "UI 끄기", Ui.MUTED, v -> Hub.setUi(!Hub.uiOn()));
        LinearLayout.LayoutParams ub = Ui.wrap();
        ub.topMargin = Ui.dp(this, 10);
        win.addView(uiBtn2, ub);
        win.addView(Ui.text(this, "매크로를 안 돌릴 때 떠 있는 창을 통째로 끔 · 앱 맨 위 버튼과 같음 · 끄면 돌던 매크로도 멈춤", 12, Ui.MUTED, false), Ui.fill(this, 4));
        win.addView(sw("Acrux 앱을 볼 때는 숨기기", Hub.prefs().getBoolean("hideOnApp", true), on -> {
            Hub.prefs().edit().putBoolean("hideOnApp", on).apply();
            TapService t = TapService.instance;
            if (t != null) t.updateVisible();
        }), Ui.fill(this, 4));
        win.addView(Ui.text(this, "조작 창 투명도", 13, Ui.FG, true), Ui.fill(this, 12));
        SeekBar alpha = new SeekBar(this);
        alpha.setMax(60);
        alpha.setProgress(Hub.prefs().getInt("panelAlpha", 90) - 40);
        alpha.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar s, int v, boolean user) {
                if (!user) return;
                Hub.prefs().edit().putInt("panelAlpha", v + 40).apply();
                TapService t = TapService.instance;
                if (t != null) t.applyAlpha();
            }

            @Override
            public void onStartTrackingTouch(SeekBar s) {}

            @Override
            public void onStopTrackingTouch(SeekBar s) {}
        });
        win.addView(alpha, Ui.fill(this, 4));

        LinearLayout quiet = section(pg, "매크로 중 알림 끄기");
        quiet.addView(Ui.text(this, "매크로가 도는 동안 방해 금지 모드를 켜서 알림 배너가 안 뜨게 함 · 배너가 떠 있을 때 매크로가 그 자리를 누르면 다른 앱이 열렸음 · 끝나면 원래대로 되돌림",
                12, Ui.MUTED, false));
        quietSw = new Switch(this);
        quietSw.setText(Ui.tr("매크로 중 알림 끄기"));
        quietSw.setTextColor(Ui.FG);
        quietSw.setTextSize(14);
        Ui.tint(quietSw);
        quietShow(Quiet.wanted(this) && Quiet.granted(this));
        quietSw.setOnCheckedChangeListener((v, c) -> {
            if (quietQuiet) return;
            if (c && !Quiet.granted(this)) {
                // 권한부터: 설정 화면에서 Acrux 허용 → 돌아오면 (onResume) 켜짐
                Quiet.setWanted(this, true);
                quietWait = true;
                quietShow(false);
                try {
                    startActivity(new android.content.Intent(android.provider.Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS));
                    android.widget.Toast.makeText(this, Ui.tr("목록에서 Acrux 를 허용한 뒤 돌아오세요"), android.widget.Toast.LENGTH_LONG).show();
                } catch (RuntimeException e) {
                    android.widget.Toast.makeText(this, Ui.tr("휴대폰 설정 → 알림 → 방해 금지 접근에서 Acrux 를 허용하세요"), android.widget.Toast.LENGTH_LONG).show();
                }
                return;
            }
            quietWait = false;
            Quiet.setWanted(this, c);
            if (c && Hub.running()) Quiet.on(this);              // 매크로가 이미 도는 중이면 바로
            else if (!c) Quiet.off(this);
        });
        quiet.addView(quietSw, Ui.fill(this, 8));
        quiet.addView(Ui.text(this, "처음 한 번 방해 금지 접근 권한이 필요함 · 매크로 중에는 전화 · 메시지 · 앱 알림이 모두 조용해짐 (알람은 울림)",
                12, Ui.MUTED, false), Ui.fill(this, 4));

        LinearLayout dbg = section(pg, "디버깅 모드");
        dbg.addView(Ui.text(this, "켜면 모든 기능 (자동 낚시 · 낚시 보정 · 낚시 테스트 · 판매 · 판매 보정 · 이동 · 길 기록 · 조이스틱 · 점프 · 바이옴 매크로) 을 돌릴 때 매크로가 보는 칸 · 읽은 것 · 누른 자리를 로블록스 화면에 그림",
                12, Ui.MUTED, false));
        dbgSw2 = dbgSlide("디버깅 모드", 13);
        LinearLayout.LayoutParams d2 = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(this, 38));
        d2.topMargin = Ui.dp(this, 8);
        dbg.addView(dbgSw2, d2);
        dbg.addView(Ui.text(this, "왼쪽 끝까지 밀었다 놓으면 켜고 끔 · 실행 중에 켜고 꺼도 바로 바뀜 · 앱 맨 위 · 떠 있는 Acrux 창 첫 화면과 같음 · 그린 칸은 화면 캡처에서 지우고 읽음",
                12, Ui.MUTED, false), Ui.fill(this, 4));

        LinearLayout info = section(pg, "정보");
        info.addView(Ui.text(this, "사용자 수 집계: 켜져 있다는 신호만 보냄 (무작위 번호 · 개인 정보 없음)", 12, Ui.MUTED, false), Ui.fill(this, 8));
        info.addView(Ui.text(this, "Acrux Mobile V" + version(), 13, Ui.FG, false), Ui.fill(this, 6));
        info.addView(Ui.text(this, "Made by 얼로니", 12, Ui.MUTED, false));
    }

    // ---------------------------------------------------------------- 부품
    interface Num {
        void set(double v);
    }

    interface Flag {
        void set(boolean on);
    }

    /** 디버깅 모드 켜기 · 끄기 — 왼쪽 끝까지 밀었다 놓으면 바뀜 (톡 눌러서는 안 바뀜) · sp: 글자 크기 */
    Slide dbgSlide(String title, float sp) {
        Slide s = new Slide(this, title, sp, Ui.YELLOW, Ui.MUTED, Ui.FIELD, Ui.FG, Ui.MUTED, on -> {
            if (on != Hub.debug) Hub.setDebug(on);
        });
        s.set(Hub.debug);
        return s;
    }

    View sw(String title, boolean on, Flag f) {
        Switch s = new Switch(this);
        s.setText(Ui.tr(title));
        s.setTextColor(Ui.FG);
        s.setTextSize(14);
        Ui.tint(s);
        s.setChecked(on);
        s.setOnCheckedChangeListener((v, c) -> {
            f.set(c);
            Hub.save();
        });
        return s;
    }

    static double clamp(double v, double lo, double hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    /** 숫자 보이기: 3.5 · 3 · 0.3 (쓸데없는 소수 꼬리 없이) */
    static String numText(double v) {
        double r = Math.round(v * 10000.0) / 10000.0;
        if (r == Math.rint(r)) return String.valueOf((long) r);
        return java.math.BigDecimal.valueOf(r).stripTrailingZeros().toPlainString();
    }

    /**
     * 숫자 설정 칸 — 글자를 고치는 즉시 적용 · 저장
     * (전에는 다른 칸을 눌러 이 칸에서 벗어나야 적용됐음 → 숫자만 고치고 바로 로블록스로 가면 칸에는 새 숫자가 보이는데 실제로는 예전 값으로 돌았음)
     */
    View num(String title, String sub, double value, Num on) {
        EditText e = new EditText(this);
        e.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL);
        e.setText(numText(value));
        e.setTextColor(Ui.FG);
        e.setBackground(Ui.field(this));
        e.setPadding(Ui.dp(this, 10), Ui.dp(this, 6), Ui.dp(this, 10), Ui.dp(this, 6));
        e.setMinWidth(Ui.dp(this, 80));
        e.setGravity(Gravity.CENTER);
        e.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
        e.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence a, int b, int c, int d) {}
            public void onTextChanged(CharSequence a, int b, int c, int d) {}
            public void afterTextChanged(android.text.Editable a) {
                try {
                    on.set(Double.parseDouble(a.toString().trim().replace(',', '.')));
                    Hub.save();
                } catch (NumberFormatException ignored) {              // 쓰는 중 (빈 칸 · "3.") → 예전 값 그대로
                }
            }
        });
        e.setOnEditorActionListener((v, id, ev) -> {
            if (id == android.view.inputmethod.EditorInfo.IME_ACTION_DONE) e.clearFocus();
            return false;
        });
        return row(title, sub, null, e);
    }

    /** 제목 + 설명 (+ 상태) · 오른쪽에 버튼 · 입력칸 */
    LinearLayout row(String title, String sub, TextView state, View right) {
        LinearLayout r = new LinearLayout(this);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        left.addView(Ui.text(this, title, 14, Ui.FG, true));
        left.addView(Ui.text(this, sub, 12, Ui.MUTED, false));
        if (state != null) left.addView(state);
        r.addView(left, Ui.weight());
        LinearLayout.LayoutParams lp = Ui.wrap();
        lp.leftMargin = Ui.dp(this, 10);
        r.addView(right, lp);
        return r;
    }

    String version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "?";
        }
    }

    void openAccessibility() {
        startActivity(new Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS));
    }

    void openUrl(String u) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(u)));
        } catch (RuntimeException ignored) {
        }
    }

    void openAppInfo() {
        startActivity(new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + getPackageName())));
    }

    void toggleCapture() {
        if (CaptureService.active != null) {
            Hub.stop();
            stopService(new Intent(this, CaptureService.class));
            return;
        }
        MediaProjectionManager mpm = getSystemService(MediaProjectionManager.class);
        Intent i = Build.VERSION.SDK_INT >= 34
                ? mpm.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
                : mpm.createScreenCaptureIntent();
        startActivityForResult(i, REQ_CAPTURE);
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req != REQ_CAPTURE) return;
        if (res != RESULT_OK || data == null) {
            Hub.log("화면 캡처를 허용하지 않음", 'y');
            return;
        }
        Intent s = new Intent(this, CaptureService.class).putExtra("code", res).putExtra("data", data);
        startForegroundService(s);
    }

    static String pos(double[] a) {
        return a == null ? "없음" : "있음";
    }

    // ---------------------------------------------------------------- 새로 그리기
    /** 디스코드 연결 상태 · 버튼 글자 */
    static final int DISCORD = 0xFF5865F2;

    void showDiscord() {
        if (dcHome != null) {
            boolean on = DiscordLink.linked(), wait = !on && DiscordLink.code != null;
            String e = DiscordLink.error;
            if (on) Ui.set(dcHomeSub, I18n.f("연결됨 — {0}", DiscordLink.name()));
            else if (wait) Ui.set(dcHomeSub, I18n.f("브라우저에서 [연결] 을 눌러 주세요 · 코드 {0}", DiscordLink.code.substring(0, 4) + "-" + DiscordLink.code.substring(4)));
            else Ui.set(dcHomeSub, e == null || e.isEmpty() ? "디스코드 봇으로 매크로 상태 · 통계 · 기록 보기" : e);
            dcHomeSub.setTextColor(on ? Ui.GREEN : wait ? Ui.YELLOW : e != null && !e.isEmpty() ? Ui.RED : Ui.MUTED);
            Ui.set(dcHomeGo, on ? "설정 ›" : wait ? "기다리는 중" : "연결하기");
            dcHomeGo.setTextColor(on ? Ui.MUTED : 0xFFFFFFFF);
            dcHomeGo.setBackground(on ? null : new Ui.Deco(this, wait ? 0x665865F2 : DISCORD, 0, 0, false, 0, 0));
            dcHome.setBackground(new Ui.Deco(this, on ? Ui.PANEL : 0x2E5865F2, on ? Ui.LINE : DISCORD, 0, true, 0, 0));
        }
        if (dcState == null) return;
        if (DiscordLink.linked()) {
            Ui.set(dcState, I18n.f("연결됨 — {0}", DiscordLink.name()));
            dcState.setTextColor(Ui.GREEN);
            Ui.set(dcBtn, "연결 끊기");
        } else if (DiscordLink.code != null) {
            String c = DiscordLink.code;
            Ui.set(dcState, I18n.f("브라우저에서 [연결] 을 눌러 주세요 · 코드 {0}", c.substring(0, 4) + "-" + c.substring(4)));
            dcState.setTextColor(Ui.YELLOW);
            Ui.set(dcBtn, "취소");
        } else {
            String e = DiscordLink.error;
            Ui.set(dcState, e == null || e.isEmpty() ? "연결 안 됨" : e);
            dcState.setTextColor(e == null || e.isEmpty() ? Ui.MUTED : Ui.RED);
            Ui.set(dcBtn, "디스코드 로그인");
        }
    }

    void refresh() {
        showDiscord();
        showGuide();
        showUpdatePopup();
        showBiome();
        Integer on = Online.count;
        onText.setText("Now Active : " + (on == null ? "--" : String.valueOf(on)));
        onDot.setTextColor(on == null ? Ui.MUTED : Ui.GREEN);
        onText.setTextColor(on == null ? Ui.MUTED : Ui.FG);
        boolean ui = Hub.uiOn();
        for (TextView b : new TextView[]{uiBtn, uiBtn2}) {
            Ui.set(b, ui ? "UI 끄기" : "UI 켜기");
            Ui.paintButton(this, b, ui ? Ui.MUTED : Ui.ACCENT);
        }
        boolean dbgOn = Hub.debug;
        for (Slide b : new Slide[]{dbgSw, dbgSw2}) if (b != null) b.set(dbgOn);
        String us = Updater.status;
        Ui.set(updState, us);
        updState.setTextColor(Updater.newVer != null ? Ui.YELLOW : us.startsWith("최신") || us.startsWith("업데이트 완료") ? Ui.GREEN : Ui.MUTED);
        Ui.set(updBtn, Updater.newVer != null ? "업데이트" : "확인");
        updBtn.setEnabled(!Updater.busy);
        updBtn.setAlpha(Updater.busy ? 0.4f : 1f);
        String n = Updater.notes;
        updNotes.setText(Updater.newVer != null && n != null && !n.isEmpty() ? I18n.f("V{0} 바뀐 점", Updater.newVer) + "\n" + n : "");
        updNotes.setVisibility(updNotes.getText().length() > 0 ? View.VISIBLE : View.GONE);
        updBanner.setVisibility(Updater.newVer != null ? View.VISIBLE : View.GONE);
        if (Updater.newVer != null) Ui.set(updBanner, Updater.busy ? us : I18n.f("새 버전 V{0} 있음", Updater.newVer) + " — " + Ui.tr("업데이트"));

        boolean acc = TapService.instance != null, cap = CaptureService.active != null;
        Ui.set(accState, acc ? "✓ 켜짐" : "꺼짐");
        accState.setTextColor(acc ? Ui.GREEN : Ui.MUTED);
        Ui.set(accBtn, acc ? "설정" : "켜기");
        Ui.set(capState, cap ? "✓ 캡처 중" : "꺼짐");
        capState.setTextColor(cap ? Ui.GREEN : Ui.MUTED);
        Ui.set(capBtn, cap ? "중지" : "시작");

        com.acrux.mobile.core.Settings c = Hub.cfg;
        Ui.set(calState, "대기 창: " + pos(c.panelRegion) + "  ·  미니게임 창: " + (c.reelRegion == null ? "없음" : c.reelDerived ? "대기 창으로 계산" : "있음")
                + "  ·  결과창: " + pos(c.resultRegion) + (c.ready() ? "" : "\n→ Acrux 창 → 낚시 → 낚시 자동 보정을 해야 함"));
        if (reelInfo != null) {
            String ri = reelText(c);
            if (!ri.contentEquals(reelInfo.getText())) reelInfo.setText(ri);
        }
        long[] r = Hub.statRun.clone();
        String stats = "\n" + I18n.f("성공 {0} · 쓰레기 {1} · 실패 {2}", r[0], r[1], r[2]) + "  (" + Ui.tr("이번 실행") + ")";
        for (int k = 0; k < 2; k++) {
            long[] v = new long[3];
            for (int i = 0; i < 3; i++) v[i] = k == 0 ? r[i] : Hub.statAll(i);
            String[] cells = {String.valueOf(v[0]), String.valueOf(v[1]), String.valueOf(v[2]), pct(v[0] + v[1], v[0] + v[1] + v[2])  /* 쓰레기도 잡은 것 → (성공 + 쓰레기) / 전체 */};
            for (int i = 0; i < cells.length; i++) statCells[i][k].setText(cells[i]);
        }
        String mode = !Hub.running() ? "" : "cal".equals(Hub.mode) ? "자동 보정 중" : "fishtest".equals(Hub.mode) ? "낚시 테스트 중" : "sellcal".equals(Hub.mode) ? "판매 보정 중"
                : "sell".equals(Hub.mode) ? "판매 중" : "run".equals(Hub.mode) ? "자동 낚시 중" : "itemtest".equals(Hub.mode) ? "아이템 사용 테스트 중" : "items".equals(Hub.mode) ? "아이템 사용 중"
                : Hub.mode.startsWith("rec_") ? "길 기록 중" : Hub.mode.startsWith("stick") ? "조이스틱" : "이동 테스트 중";
        runState.setText((mode.isEmpty() ? "" : Ui.tr(mode) + (Hub.debug ? " (" + Ui.tr("디버깅") + ")" : "") + " · ") + Ui.tr(Hub.state) + stats);

        StringBuilder ps = new StringBuilder();
        double[] stk = Hub.stick;
        ps.append(stk == null ? "· " : "✓ ").append(Ui.tr("조이스틱")).append(stk == null ? "" : "  " + TapService.fmt(stk[0]) + ", " + TapService.fmt(stk[1]) + "  r " + TapService.fmt(stk[2])).append('\n');
        for (String[] k : Mover.BASE_KEYS) line(ps, Ui.tr(k[1]), Hub.pos.get(k[0]));
        for (String[] k : Mover.JUMP_KEYS) line(ps, Ui.tr(k[1]), Hub.pos.get(k[0]));
        StringBuilder bot = new StringBuilder();
        for (String[] k : Mover.RESET_KEYS) line(bot, Ui.tr(k[1]), Hub.pos.get(k[0]));
        line(bot, Ui.tr(Hub.PS_MENU_KEY[1]), Hub.pos.get(Hub.PS_MENU));
        line(bot, "Private Server Commands", Hub.pos.get(Hub.PS_COMMANDS));
        for (String[] k : Hub.PS_CLOSE_KEYS) line(bot, Ui.tr(k[1]), Hub.pos.get(k[0]));
        botPositions.setText(bot.toString().trim());
        for (String[] k : Seller.TALK) line(ps, Ui.tr(k[1]), Hub.pos.get(k[0]));
        for (String[] k : Seller.KEYS) line(ps, I18n.f("{0} (판매)", Ui.tr(k[1])), Hub.pos.get(k[0]));
        route(ps, Ui.tr("낚시 장소 길"), false);
        route(ps, Ui.tr("판매 장소 길"), true);
        posView.setText(ps.toString().trim());
        showItems();
        if (hdPlan != null) hdPlan.setText(HdClip.plan());

        if (current >= 0 && "log".equals(pages.get(current).key)) refreshLogs();
    }

    long displayedLogRevision = -1;
    String displayedLogLang;
    void refreshLogs() {
        long revision = Hub.logRevision;
        String lang = I18n.lang();
        if (revision == displayedLogRevision && lang.equals(displayedLogLang)) return;
        displayedLogRevision = revision;
        displayedLogLang = lang;
        java.util.List<String> lines = Hub.recentLogsShown(300);
        StringBuilder s = new StringBuilder();
        for (int i = lines.size() - 1; i >= 0; i--) s.append(lines.get(i)).append('\n');
        if (s.length() == 0) Ui.set(logView, "아직 기록 없음");
        else logView.setText(s.toString().trim());
    }

    static void line(StringBuilder b, String name, double[] v) {
        b.append(v == null ? "· " : "✓ ").append(name);
        if (v != null) b.append("  ").append(v[0]).append(", ").append(v[1]);
        b.append('\n');
    }

    static void route(StringBuilder b, String name, boolean sell) {
        com.acrux.mobile.core.Route r = sell ? Hub.sell() : Hub.fish();
        b.append(r.isEmpty() ? "· " : "✓ ").append(name);
        if (Hub.defaultRoute(sell)) b.append("  ").append(Ui.tr("(기본 길)"));
        if (!r.isEmpty()) b.append("  ").append(I18n.f("{0}초", TapService.fmt(r.seconds()))).append(" · ").append(I18n.f("{0}조각", r.parts()))
                .append(" · ").append(I18n.f("점프 {0}번", r.jumps()));
        b.append('\n');
    }
}
