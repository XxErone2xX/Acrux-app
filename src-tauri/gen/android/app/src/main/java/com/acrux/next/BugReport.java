package com.acrux.next;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.media.MediaMuxer;
import android.os.Build;
import android.os.SystemClock;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * 버그 보고 — 매크로가 막히면 (또는 직접 신고) 기록 · 스크린샷 · 최근 1분 클립을 acruxmacro.com 으로 보냄
 *  · 앱에는 웹후크 · 토큰이 없음 (웹사이트가 받아서 개발자 탭 · 봇이 디스코드 채널에 올림)
 *  · 가벼운 클립 (디스코드용): 매크로가 돌고 로블록스가 맨 앞일 때만 초당 4장을 작게 (가로 800) JPEG 로 1분치 → 보낼 때 MP4
 *  · 고화질 클립 (웹사이트용): HdClip — 화질 · FPS 는 자동 (폰 성능) 또는 직접 · 따로 올림 (와이파이에서만 · 설정)
 *  · 스크린샷: 기기 스크린샷처럼 원본 크기 PNG · 알림이 화면을 덮고 있으면 안 찍음 · 기록의 웹후크 주소 · 전화번호 · 이메일 · IP 는 지움
 *  · 무엇이든 실패하면 조용히 넘어감 (매크로에 영향 없게) · 못 보낸 건 최대 3개까지 두고 나중에 다시
 */
final class BugReport {
    private BugReport() {}

    static final String URL = "https://acruxmacro.com/api/report";
    /** 설정 (Hub 가 불러오고 저장) */
    static volatile boolean on = false, clip = true;

    static final int FPS = 4, CLIP_SEC = 60, FRAME_W = 800;
    static final long AUTO_GAP_MS = 5 * 60_000L, SAME_GAP_MS = 30 * 60_000L, MANUAL_GAP_MS = 60_000L;
    static final int AUTO_PER_DAY = 12, MAX_PENDING = 3;
    /** 웹사이트가 받는 고화질 클립 한도 (100MB) 안 */
    static final long HD_MAX = 95L << 20;

    static final class Frame {
        final long t;
        final int w, h;
        final byte[] jpg;

        Frame(long t, int w, int h, byte[] jpg) {
            this.t = t;
            this.w = w;
            this.h = h;
            this.jpg = jpg;
        }
    }

    static final ArrayDeque<Frame> ring = new ArrayDeque<>();
    static final ExecutorService SEND = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "acrux-report");
        t.setPriority(Thread.MIN_PRIORITY);
        return t;
    });
    static Thread sampler;
    static volatile long lastAuto, lastManual, lastRetry;
    static final java.util.Map<String, Long> lastByReason = new java.util.HashMap<>();
    static volatile String lastResult = "";

    static android.content.Context app;
    static volatile long consentAt, epoch;
    static volatile String grant = "";
    static volatile java.net.HttpURLConnection sending;
    static volatile boolean sampling, stillRequested;
    static volatile long lastLite, lastShot;
    static Bitmap latest;
    static long eventCursor;
    static android.content.SharedPreferences prefs() {return app.getSharedPreferences("reports",0);}
    static String version() {
        try {return app.getPackageManager().getPackageInfo(app.getPackageName(),0).versionName;}
        catch (Exception ignored) {return "unknown";}
    }
    static String installId() {
        String id=prefs().getString("install",null);
        if(id==null){id=java.util.UUID.randomUUID().toString();prefs().edit().putString("install",id).apply();}
        return id;
    }
    static synchronized void init(android.content.Context context){
        if(app!=null)return;
        app=context.getApplicationContext(); Crash.install(app);Quiet.off(app);
        on=prefs().getBoolean("enabled",false);clip=prefs().getBoolean("clip",true);
        consentAt=prefs().getLong("since",System.currentTimeMillis());
        HdClip.quality=prefs().getInt("quality",0); HdClip.fps=prefs().getInt("fps",0);HdClip.wifiOnly=prefs().getBoolean("wifiOnly",true);
        grant = on ? prefs().getString("grant", "") : "";
        if (on && grant.isEmpty()) {
            grant = java.util.UUID.randomUUID().toString();
            prefs().edit().putString("grant", grant).commit();
        }
        if(on) start();
        SEND.execute(BugReport::discardRevoked);
    }
    static synchronized void enabled(boolean enabled){
        if(on==enabled)return;
        epoch++;
        grant = enabled ? java.util.UUID.randomUUID().toString() : "";
        on = enabled;
        consentAt = System.currentTimeMillis();
        prefs().edit().putBoolean("enabled",enabled).putLong("since",consentAt).putString("grant", grant).commit();
        if(enabled){start();return;}
        if(sending!=null)sending.disconnect();
        clearFrames();
        SEND.execute(BugReport::discardRevoked);
    }
    static synchronized void clearFrames(){
        synchronized(ring){ring.clear();}
        HdClip.clearRecording();
        if(latest!=null){latest.recycle();latest=null;}
        stillRequested = false;
        BugReport.class.notifyAll();
    }
    static synchronized void start(){
        if(!on)return;
        if(sampler==null){
            sampler=new Thread(()->{
                while(true){
                    try{
                        if(on){
                            pollEvents();
                            if (Native.active() && clip) requestWindow(epoch);
                            long at=SystemClock.elapsedRealtime();
                            if(at-lastRetry>60000){lastRetry=at;SEND.execute(BugReport::flush);}
                        }
                        Thread.sleep(on && clip ? 100 : 1000);
                    }catch(InterruptedException stop){return;}catch(Exception ignored){SystemClock.sleep(1000);}
                }
            },"acrux-report-sampler");
            sampler.setDaemon(true);sampler.start();
        }
        SEND.execute(()->{if(on){sendCrash();flush();}});
    }
    static synchronized void pollEvents() throws org.json.JSONException {
        if (!on) return;
        org.json.JSONArray result = new org.json.JSONArray(Native.reportEvents(eventCursor, consentAt));
        eventCursor = result.getLong(0);
        org.json.JSONArray lines = result.getJSONArray(1);
        for (int i = 0; i < lines.length(); i++) onLog(lines.getString(i));
    }

    private static synchronized boolean requestWindow(long generation) {
        if (!on || epoch != generation || Build.VERSION.SDK_INT < 34) return false;
        TapService service = TapService.Companion.getCurrent();
        if (service == null || !service.getGameVisible()) return false;
        if (!sampling) {
            sampling = true;
            service.sampleReportWindow(generation);
        }
        return true;
    }

    static synchronized void receive(Bitmap frame, long generation) {
        try {
            if (frame == null || !on || generation != epoch || (!clip && !stillRequested)) return;
            long at = SystemClock.uptimeMillis();
            if (clip) {
                int w = frame.getWidth(), h = frame.getHeight();
                int[] hd = HdClip.target();
                if (hd != null) HdClip.feed(frame, w, h, hd);
                if (at - lastLite >= 1000 / FPS) {
                    int nw = Math.min(w, FRAME_W), nh = Math.max(1, h * nw / w);
                    Bitmap small = Bitmap.createScaledBitmap(frame, nw, nh, true);
                    addLite(small, nw, nh);
                    if (small != frame) small.recycle();
                    synchronized (ring) {
                        while (!ring.isEmpty() && (at - ring.peekFirst().t > 60000 || ring.size() > FPS * 60)) ring.removeFirst();
                    }
                    lastLite = at;
                }
            }
            if (latest != null) latest.recycle();
            latest = frame;
            frame = null;
            lastShot = at;
        } finally {
            if (frame != null) frame.recycle();
            sampling = false;
            if (generation == epoch) stillRequested = false;
            BugReport.class.notifyAll();
        }
    }
    static File dir(){File dir=new File(app.getFilesDir(),"reports");dir.mkdirs();return dir;}
    /** 가벼운 클립 한 장 (JPEG) */
    static void addLite(Bitmap b, int w, int h) {
        ByteArrayOutputStream o = new ByteArrayOutputStream(64 * 1024);
        b.compress(Bitmap.CompressFormat.JPEG, 55, o);
        Frame f = new Frame(SystemClock.uptimeMillis(), w, h, o.toByteArray());
        synchronized (ring) {
            ring.addLast(f);
        }
    }

    /** 기기 스크린샷처럼: 원본 크기 PNG (화면 그대로 · 손실 없음) */
    static synchronized byte[] screenshot(long generation) throws InterruptedException {
        if (!on || generation != epoch || Build.VERSION.SDK_INT < 34) return null;
        TapService service = TapService.Companion.getCurrent();
        if (service == null || !service.getGameVisible()) return null;
        if (latest == null || SystemClock.uptimeMillis() - lastShot > 2000) {
            stillRequested = true;
            if (requestWindow(generation)) {
                long end = SystemClock.uptimeMillis() + 1500;
                long left;
                while (on && generation == epoch && stillRequested && (left = end - SystemClock.uptimeMillis()) > 0)
                    BugReport.class.wait(left);
            }
            stillRequested = false;
        }
        if (!on || generation != epoch || latest == null || SystemClock.uptimeMillis() - lastShot > 2000) return null;
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        latest.compress(Bitmap.CompressFormat.PNG, 100, out);
        if (!clip) { latest.recycle(); latest = null; }
        return out.toByteArray();
    }

    static void onLog(String msg) {
        if (!on || msg == null || !stuck(msg)) return;
        TapService service = TapService.Companion.getCurrent();
        if (notBug(msg) || service == null || !service.getGameVisible()) return;   // 로블록스가 앞에 없으면 클립에 찍힐 것도 없음
        auto(msg);
    }

    /** 버그가 아니라 사용자 쪽 상태 · 설정 문제 — 자동 보고 안 함 (로블록스가 앞에 없음 · 권한 꺼짐 · 위치 미지정 · 화면을 건드림 · "~해 주세요" 안내) */
    static final String[] NOT_BUG = {
            "맨 앞에 없음", "접근성 권한", "먼저 지정", "먼저 조이스틱", "지정되지 않음", "화면이 계속 눌려 있어서", "화면을 아직 못 받음", "주세요", "방해 금지 접근",
    };

    static boolean notBug(String msg) {
        for (String s : NOT_BUG) if (msg.contains(s)) return true;
        return false;
    }

    /** 자동 낚시가 막힌 줄 (PC · 모바일 공통 문구 일부) */
    static final String[] STUCK = {
            "초 동안 안 보임", "한동안 낚시가 진행되지 않음", "결과창을 닫은 뒤",
            "끝나지 않음 — 멈춘 것으로 보고", "자동 낚시 오류", "Exit 버튼이 사라졌는데",
            "연속 실패", "낚시 장소로 다시 감 —", "서버 체크 오류", "내 서버로 복귀 오류", "낚시 장소 복구 실패",
            "확인창 Sell 을 눌러도 안 닫힘", "상점이 안 열림", "아우라 도감 [Exit] 가 씹힘 — 다시 누름 (5/5)",
    };

    static boolean stuck(String msg) {
        // 판매 실패: 마지막 시도까지 실패했을 때만 ("판매 실패 3번: …") · 중간 ("판매 실패 (1/3)") 은 다시 하는 중
        if (msg.startsWith("판매 실패 ") && !msg.startsWith("판매 실패 (")) return true;
        // "Fish 를 N번 눌러도 반응 없음 — 낚시 인벤토리 가득" 은 판매하러 가는 평소 흐름이라 안 셈
        for (String s : STUCK) if (msg.contains(s)) return true;
        return false;
    }

    static synchronized void auto(String reason) {
        long now = System.currentTimeMillis();
        String key = reason.replaceAll("[0-9]+", "#");
        Long same = lastByReason.get(key);
        if (now - lastAuto < AUTO_GAP_MS || (same != null && now - same < SAME_GAP_MS)) return;
        String day = new java.text.SimpleDateFormat("yyyyMMdd", Locale.ROOT).format(new java.util.Date());
        android.content.SharedPreferences p = BugReport.prefs();
        int n = day.equals(p.getString("bugDay", "")) ? p.getInt("bugDayN", 0) : 0;
        if (n >= AUTO_PER_DAY) return;
        p.edit().putString("bugDay", day).putInt("bugDayN", n + 1).apply();
        lastAuto = now;
        lastByReason.put(key, now);
        submit(reason, false);
    }

    /** 직접 신고 (버튼) → 바로 보내기 시작했으면 true */
    static synchronized boolean manual() {
        if(!on)return false;
        long now = System.currentTimeMillis();
        if (now - lastManual < MANUAL_GAP_MS) {
            Native.platformLog("버그 신고는 1분에 한 번만 보낼 수 있음", 'y');
            return false;
        }
        lastManual = now;
        submit("직접 신고", true);
        return true;
    }

    static void submit(String reason, boolean manual) {
        if(!on)return;
        final long generation=epoch;
        final String session=grant;
        final String state=Native.message(), mode=Native.active()?"running":"idle";
        SEND.execute(() -> {
            try {
                if (!manual) Thread.sleep(3000);                  // 막힌 뒤 화면도 조금 담기
                if(!on || epoch!=generation)return;
                File d = make(reason, manual, state, mode, session, generation);
                if(d!=null){if(!on || epoch!=generation)delete(d);else flush();}
            } catch (Throwable e) {
                Native.platformLog("버그 보고를 만들지 못함: " + e, 'd');
            }
        });
    }

    /** 보고 한 건을 파일로 (reports/<시각>/meta.json · log.txt · shot.jpg · clip.mp4) */
    static File make(String reason, boolean manual, String state, String mode, String session, long generation) throws Exception {
        List<Frame> frames;
        synchronized (ring) {
            frames = new ArrayList<>(ring);
            long earliest = SystemClock.uptimeMillis() - CLIP_SEC * 1000L;
            frames.removeIf(frame -> frame.t < earliest);
        }
        File d = new File(dir(), System.currentTimeMillis() + "_" + session);
        if (!d.mkdirs()) return null;
        JSONObject m = new JSONObject();
        m.put("install", installId());
        m.put("app", "mobile");
        m.put("v", BugReport.version());
        m.put("code", code());
        m.put("reason", scrub(reason.length() > 280 ? reason.substring(0, 280) : reason));
        m.put("manual", manual);
        m.put("model", (Build.MANUFACTURER + " " + Build.MODEL).trim());
        m.put("android", Build.VERSION.RELEASE + " (" + Build.VERSION.SDK_INT + ")");
        m.put("lang", app.getSharedPreferences("overlay",0).getString("lang","ko"));
        m.put("mode", mode == null ? "" : mode);
        m.put("state", state == null ? "" : scrub(state));
        m.put("device", device());
        m.put("at", System.currentTimeMillis());
        // 스크린샷 (지금 화면 · 로블록스가 맨 앞일 때만 · 기기 스크린샷처럼 원본 PNG)
        if (on) {
            byte[] png = screenshot(generation);
            if (png != null) write(new File(d, "shot.png"), png);
        }
        // 고화질 클립 (최근 1분 · 웹사이트용)
        if (clip && !frames.isEmpty()) {
            try {
                File hdF = new File(d, "hd.mp4");
                int sec = HdClip.export(hdF);
                if (sec >= 0) {
                    m.put("hd", HdClip.describeNow());
                    m.put("hdSec", sec);
                    if (hdF.length() > HD_MAX) {
                        //noinspection ResultOfMethodCallIgnored
                        hdF.delete();
                        Native.platformLog("버그 보고 고화질 클립이 너무 커서 뺌 (" + (hdF.length() >> 20) + "MB)", 'd');
                    }
                }
            } catch (Throwable e) {
                //noinspection ResultOfMethodCallIgnored
                new File(d, "hd.mp4").delete();
                Native.platformLog("버그 보고 고화질 클립을 만들지 못함: " + e, 'd');
            }
        }
        // 클립 (최근 1분)
        if (clip && frames.size() >= 8) {
            try {
                long t0 = SystemClock.elapsedRealtime();
                int sec = encode(frames, new File(d, "clip.mp4"));
                m.put("clipSec", sec);
                Native.platformLog("버그 보고 클립 " + sec + "초 (" + (SystemClock.elapsedRealtime() - t0) + "ms)", 'd');
            } catch (Throwable e) {
                //noinspection ResultOfMethodCallIgnored
                new File(d, "clip.mp4").delete();
                Native.platformLog("버그 보고 클립을 만들지 못함 — 클립 없이 보냄: " + e, 'd');
            }
        }
        StringBuilder log = new StringBuilder();
        log.append(Native.reportLog(consentAt));
        write(new File(d, "log.txt"), scrub(log.toString()).getBytes(StandardCharsets.UTF_8));
        write(new File(d, "meta.json"), m.toString().getBytes(StandardCharsets.UTF_8));
        trim();
        return d;
    }

    /** 지난번에 앱이 튕겼으면 그 기록을 한 번 보냄 (클립 없음 · 같은 기록은 한 번만) */
    static void sendCrash() {
        try {
            String session = grant;
            if (!on || session.isEmpty() || !session.equals(prefs().getString("crashGrant", ""))) return;
            String c = Crash.read();
            if (c == null || c.isEmpty() || Crash.file.lastModified()<consentAt) return;
            String h = Integer.toHexString(c.hashCode());
            if (h.equals(BugReport.prefs().getString("bugCrash", ""))) return;
            BugReport.prefs().edit().putString("bugCrash", h).apply();
            File d = new File(dir(), System.currentTimeMillis() + "_" + session);
            if (!d.mkdirs()) return;
            JSONObject m = new JSONObject();
            m.put("install", installId());
            m.put("app", "mobile");
            m.put("v", BugReport.version());
            m.put("code", code());
            m.put("reason", "앱이 튕김 (지난번 실행)");
            m.put("model", (Build.MANUFACTURER + " " + Build.MODEL).trim());
            m.put("android", Build.VERSION.RELEASE + " (" + Build.VERSION.SDK_INT + ")");
            m.put("lang", app.getSharedPreferences("overlay",0).getString("lang","ko"));
            m.put("device", device());
            m.put("at", System.currentTimeMillis());
            write(new File(d, "log.txt"), scrub(c).getBytes(StandardCharsets.UTF_8));
            write(new File(d, "meta.json"), m.toString().getBytes(StandardCharsets.UTF_8));
            trim();
        } catch (Throwable ignored) {
        }
    }

    /**
     * 기기 정보 (버그가 특정 기종에서만 나는지 보려고) — 이름 · 칩 · 메모리 · 화면 · 로블록스 버전 · 배터리 · 발열 · 네트워크 종류
     *  · 기기 고유 번호 (IMEI · 시리얼 · 광고 ID 등) 는 안 넣음
     */
    static JSONObject device() {
        JSONObject d=new JSONObject();
        put(d,"manufacturer",Build.MANUFACTURER);put(d,"model",Build.MODEL);
        put(d,"android",Build.VERSION.RELEASE);return d;
    }

    static void put(JSONObject o, String k, String v) {
        try {
            if (v != null && !v.trim().isEmpty()) o.put(k, v.trim().length() > 80 ? v.trim().substring(0, 80) : v.trim());
        } catch (Exception ignored) {
        }
    }

    static int code() {
        try {
            android.content.pm.PackageInfo i = BugReport.app.getPackageManager().getPackageInfo(BugReport.app.getPackageName(), 0);
            return Build.VERSION.SDK_INT >= 28 ? (int) i.getLongVersionCode() : i.versionCode;
        } catch (Exception e) {
            return 0;
        }
    }

    /** 기록에서 비밀 · 개인 정보 지우기 (웹사이트에서도 한 번 더 지움) */
    static String scrub(String s) {
        return s.replaceAll("https?://(?:(?:ptb|canary)\\.)?discord(?:app)?\\.com/api/(?:v\\d+/)?webhooks/\\S+", "[webhook]")
                .replaceAll("[\\w-]{24,26}\\.[\\w-]{6}\\.[\\w-]{27,38}", "[token]")
                .replaceAll("[\\w.+-]+@[\\w-]+\\.[\\w.-]+", "[email]")
                .replaceAll("\\+\\d{1,3}[- ]?\\d{1,4}[- ]?\\d{3,4}[- ]?\\d{4}\\b", "[phone]")
                .replaceAll("\\b0\\d{1,2}[- ]\\d{3,4}[- ]\\d{4}\\b", "[phone]")
                .replaceAll("\\b01[016789]\\d{7,8}\\b", "[phone]")
                .replaceAll("\\b(?:\\d{1,3}\\.){3}\\d{1,3}\\b", "[ip]");
    }

    static void write(File f, byte[] b) throws java.io.IOException {
        try (FileOutputStream o = new FileOutputStream(f)) {
            o.write(b);
        }
    }

    static File[] pending() {
        File[] fs = dir().listFiles(File::isDirectory);
        if (fs == null) return new File[0];
        Arrays.sort(fs, (a, b) -> a.getName().compareTo(b.getName()));
        return fs;
    }

    static boolean permitted(File report) {
        String session = grant;
        return on && !session.isEmpty() && report.getName().endsWith("_" + session);
    }

    static void discardRevoked() {
        for (File report : pending()) if (!permitted(report)) delete(report);
    }

    static synchronized boolean beginUpload(File report, HttpURLConnection connection) {
        if (!permitted(report)) return false;
        sending = connection;
        return true;
    }

    /** 못 보낸 게 너무 많거나 오래됐으면 오래된 것부터 지움 */
    static void trim() {
        File[] fs = pending();
        long old = System.currentTimeMillis() - 24 * 3600_000L;
        for (int i = 0; i < fs.length; i++) {
            long t;
            try {
                t = Long.parseLong(fs[i].getName().split("_", 2)[0]);
            } catch (NumberFormatException e) {
                t = 0;
            }
            if (i < fs.length - MAX_PENDING || t < old) delete(fs[i]);
        }
    }

    static void delete(File d) {
        File[] fs = d.listFiles();
        if (fs != null) for (File f : fs) //noinspection ResultOfMethodCallIgnored
            f.delete();
        //noinspection ResultOfMethodCallIgnored
        d.delete();
    }

    /** 쌓인 보고를 오래된 것부터 보냄 (SEND 스레드에서) — 보고 → 고화질 클립 (따로 · 와이파이에서만 설정이면 와이파이일 때) */
    static void flush() {
        for (File d : pending()) {
            if(!on)return;
            if (!permitted(d)) { delete(d); continue; }
            File sent = new File(d, "sent.json");
            if (!sent.exists()) {
                int code = upload(d);
                if (code == 400 || code == 413) {
                    delete(d);                                 // 웹사이트가 받을 수 없는 보고 → 다시 보내도 같음
                    lastResult = "bad";
                    continue;
                }
                if (code != 200) {
                    lastResult = code == 429 ? "rate" : "net";
                    break;                                     // 네트워크 · 횟수 제한 → 나중에 다시
                }
                lastResult = "ok";
            }
            File hd = new File(d, "hd.mp4");
            if (!clip || !hd.exists()) {
                delete(d);
                continue;
            }
            if (HdClip.wifiOnly && !wifi()) continue;          // 고화질 클립은 와이파이가 될 때 (하루 안)
            int code = uploadHd(d, hd);
            if (code == 200 || code == 403 || code == 400 || code == 413) delete(d);   // 끝 · 열쇠 만료 · 못 받는 파일
        }
    }

    static boolean wifi() {
        try {
            android.net.ConnectivityManager cm = (android.net.ConnectivityManager) BugReport.app.getSystemService(android.content.Context.CONNECTIVITY_SERVICE);
            android.net.NetworkCapabilities nc = cm.getNetworkCapabilities(cm.getActiveNetwork());
            return nc != null && (nc.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI) || nc.hasTransport(android.net.NetworkCapabilities.TRANSPORT_ETHERNET));
        } catch (Throwable e) {
            return false;
        }
    }

    /** 보고 한 건 → HTTP 코드 (0 = 연결 실패) · 받으면 sent.json 에 번호 · 고화질 클립 열쇠 */
    static int upload(File d) {
        File meta = new File(d, "meta.json");
        if (!meta.exists()) return 400;
        String b = "----acrux" + Long.toHexString(System.nanoTime());
        HttpURLConnection c = null;
        try {
            c = (HttpURLConnection) new URL(URL).openConnection();
            c.setConnectTimeout(15_000);
            c.setReadTimeout(60_000);
            if (!beginUpload(d, c)) return 0;
            c.setInstanceFollowRedirects(false);
            if (!permitted(d)) return 0;
            c.setDoOutput(true);
            c.setRequestMethod("POST");
            c.setChunkedStreamingMode(64 * 1024);
            c.setRequestProperty("Content-Type", "multipart/form-data; boundary=" + b);
            c.setRequestProperty("User-Agent", "AcruxMobile/" + BugReport.version());
            try (DataOutputStream o = new DataOutputStream(c.getOutputStream())) {
                part(o, b, "meta", null, null, meta);
                File log = new File(d, "log.txt");
                if (log.exists()) part(o, b, "log", null, null, log);
                File png = new File(d, "shot.png"), jpg = new File(d, "shot.jpg");
                if (png.exists()) part(o, b, "shot", "shot.png", "image/png", png);
                else if (jpg.exists()) part(o, b, "shot", "shot.jpg", "image/jpeg", jpg);
                File clipF = new File(d, "clip.mp4");
                if (clip && clipF.exists()) part(o, b, "clip", "clip.mp4", "video/mp4", clipF);
                o.writeBytes("--" + b + "--\r\n");
            }
            int code = c.getResponseCode();
            String body = read(code < 400 ? c.getInputStream() : c.getErrorStream());
            if (code == 200) {
                JSONObject r = new JSONObject(body);
                String id = r.optString("id", "");
                write(new File(d, "sent.json"), r.toString().getBytes(StandardCharsets.UTF_8));
                Native.platformLog("버그 보고를 보냄" + (id.isEmpty() ? "" : " (#" + id + ")"), 'd');
            } else Native.platformLog("버그 보고를 못 보냄 (" + code + ")", 'd');
            return code;
        } catch (Exception e) {
            return 0;
        } finally {
            sending=null;
            if (c != null) c.disconnect();
        }
    }

    /** 고화질 클립 (PUT · 받은 번호 · 열쇠로) → HTTP 코드 */
    static int uploadHd(File d, File hd) {
        HttpURLConnection c = null;
        try {
            JSONObject r = new JSONObject(new String(java.nio.file.Files.readAllBytes(new File(d, "sent.json").toPath()), StandardCharsets.UTF_8));
            String id = r.optString("id", ""), key = r.optString("hd", "");
            if (id.isEmpty() || key.isEmpty()) return 400;
            c = (HttpURLConnection) new URL(URL + "/" + id + "/hd?k=" + key).openConnection();
            c.setConnectTimeout(15_000);
            c.setReadTimeout(120_000);
            if (!beginUpload(d, c)) return 0;
            c.setInstanceFollowRedirects(false);
            if (!permitted(d)) return 0;
            c.setDoOutput(true);
            c.setRequestMethod("PUT");
            c.setFixedLengthStreamingMode(hd.length());
            c.setRequestProperty("Content-Type", "video/mp4");
            c.setRequestProperty("User-Agent", "AcruxMobile/" + BugReport.version());
            try (OutputStream o = c.getOutputStream(); InputStream in = new FileInputStream(hd)) {
                byte[] buf = new byte[64 * 1024];
                int n;
                while ((n = in.read(buf)) > 0) {
                    if (!permitted(d)) throw new java.io.InterruptedIOException();
                    o.write(buf, 0, n);
                }
            }
            int code = c.getResponseCode();
            read(code < 400 ? c.getInputStream() : c.getErrorStream());
            Native.platformLog(code == 200 ? "버그 보고 고화질 클립을 보냄 (#" + id + " · " + (hd.length() >> 20) + "MB)" : "버그 보고 고화질 클립을 못 보냄 (" + code + ")", 'd');
            return code;
        } catch (Exception e) {
            return 0;
        } finally {
            sending=null;
            if (c != null) c.disconnect();
        }
    }

    static void part(DataOutputStream o, String b, String name, String file, String mime, File f) throws java.io.IOException {
        o.writeBytes("--" + b + "\r\n");
        o.writeBytes("Content-Disposition: form-data; name=\"" + name + "\"" + (file != null ? "; filename=\"" + file + "\"" : "") + "\r\n");
        o.writeBytes("Content-Type: " + (mime != null ? mime : "text/plain; charset=utf-8") + "\r\n\r\n");
        try (InputStream in = new FileInputStream(f)) {
            byte[] buf = new byte[32 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                if (!permitted(f.getParentFile())) throw new java.io.InterruptedIOException();
                o.write(buf, 0, n);
            }
        }
        o.writeBytes("\r\n");
    }

    static String read(InputStream in) {
        if (in == null) return "";
        try (InputStream s = in) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            byte[] b = new byte[4096];
            int n;
            while ((n = s.read(b)) > 0 && o.size() < 16 * 1024) o.write(b, 0, n);
            return o.toString("UTF-8");
        } catch (Exception e) {
            return "";
        }
    }

    // ---------------------------------------------------------------- MP4 (H.264)

    /** JPEG 장면들 → MP4 (실제 찍힌 시각대로) → 길이 (초) */
    static int encode(List<Frame> all, File out) throws Exception {
        // 마지막 장면과 크기가 같은 것만 (중간에 화면을 돌렸으면 그 앞은 버림)
        Frame lastF = all.get(all.size() - 1);
        List<Frame> fs = new ArrayList<>();
        for (Frame f : all) if (f.w == lastF.w && f.h == lastF.h) fs.add(f);
        if (fs.size() < 4) throw new IllegalStateException("frames");
        int w = lastF.w & ~15, h = lastF.h & ~15;
        if (w < 64 || h < 64) throw new IllegalStateException("size");
        MediaFormat fmt = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, w, h);
        fmt.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
        fmt.setInteger(MediaFormat.KEY_BIT_RATE, 900_000);
        fmt.setInteger(MediaFormat.KEY_FRAME_RATE, FPS);
        fmt.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2);
        MediaCodec codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
        MediaMuxer mux = null;
        boolean started = false;
        try {
            codec.configure(fmt, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            codec.start();
            mux = new MediaMuxer(out.getAbsolutePath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
            MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
            int track = -1;
            long t0 = fs.get(0).t, lastPts = -1;
            int[] px = new int[w * h];
            int i = 0;
            boolean inputDone = false, outputDone = false;
            long deadline = SystemClock.elapsedRealtime() + 120_000;
            while (!outputDone) {
                if (SystemClock.elapsedRealtime() > deadline) throw new IllegalStateException("timeout");
                if (!inputDone) {
                    int in = codec.dequeueInputBuffer(10_000);
                    if (in >= 0) {
                        if (i >= fs.size()) {
                            codec.queueInputBuffer(in, 0, 0, Math.max(0, lastPts + 1), MediaCodec.BUFFER_FLAG_END_OF_STREAM);
                            inputDone = true;
                        } else {
                            Frame f = fs.get(i++);
                            Bitmap bm = BitmapFactory.decodeByteArray(f.jpg, 0, f.jpg.length);
                            if (bm == null) throw new IllegalStateException("decode");
                            try {
                                bm.getPixels(px, 0, w, 0, 0, Math.min(w, bm.getWidth()), Math.min(h, bm.getHeight()));
                            } finally {
                                bm.recycle();
                            }
                            Image img = codec.getInputImage(in);
                            if (img == null) throw new IllegalStateException("image");
                            fillYuv(img, px, w, h);
                            long pts = Math.max(lastPts + 1, (f.t - t0) * 1000);
                            lastPts = pts;
                            codec.queueInputBuffer(in, 0, w * h * 3 / 2, pts, 0);
                        }
                    }
                }
                int o = codec.dequeueOutputBuffer(info, 10_000);
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    track = mux.addTrack(codec.getOutputFormat());
                    mux.start();
                    started = true;
                } else if (o >= 0) {
                    ByteBuffer buf = codec.getOutputBuffer(o);
                    if ((info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) info.size = 0;
                    if (info.size > 0 && started && buf != null) {
                        buf.position(info.offset);
                        buf.limit(info.offset + info.size);
                        mux.writeSampleData(track, buf, info);
                    }
                    codec.releaseOutputBuffer(o, false);
                    if ((info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) outputDone = true;
                }
            }
            return (int) Math.round((fs.get(fs.size() - 1).t - t0) / 1000.0);
        } finally {
            try {
                codec.stop();
            } catch (Exception ignored) {
            }
            codec.release();
            if (mux != null) {
                try {
                    if (started) mux.stop();
                } catch (Exception ignored) {
                }
                mux.release();
            }
        }
    }

    /** ARGB → YUV420 (인코더 입력 이미지의 줄 간격 · 칸 간격대로) */
    static void fillYuv(Image img, int[] px, int w, int h) {
        Image.Plane[] p = img.getPlanes();
        ByteBuffer yb = p[0].getBuffer(), ub = p[1].getBuffer(), vb = p[2].getBuffer();
        int yr = p[0].getRowStride(), yp = p[0].getPixelStride();
        int ur = p[1].getRowStride(), up = p[1].getPixelStride(), vr = p[2].getRowStride(), vp = p[2].getPixelStride();
        for (int y = 0; y < h; y++) {
            int row = y * w;
            for (int x = 0; x < w; x++) {
                int c = px[row + x], r = (c >> 16) & 255, g = (c >> 8) & 255, b = c & 255;
                yb.put(y * yr + x * yp, (byte) (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16));
                if ((y & 1) == 0 && (x & 1) == 0) {
                    int k = (y >> 1);
                    ub.put(k * ur + (x >> 1) * up, (byte) (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128));
                    vb.put(k * vr + (x >> 1) * vp, (byte) (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128));
                }
            }
        }
    }
}
