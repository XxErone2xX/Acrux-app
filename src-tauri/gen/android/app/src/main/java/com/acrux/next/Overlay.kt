package com.acrux.next

import android.content.Context
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.roundToInt

class Overlay(private val service: TapService) {
    private val prefs = service.getSharedPreferences("overlay", Context.MODE_PRIVATE)
    private val wm = service.getSystemService(WindowManager::class.java)
    private var panel: Panel? = null
    private var menu: LinearLayout? = null
    private var picker: PositionPicker? = null
    private var guideBox: LinearLayout? = null
    private var guideKey = ""
    private var recording: LinearLayout? = null
    private var inGame = false
    private var updatePopup: TextView? = null
    private val debug = DebugOverlay(service)
    fun debugVisible() = debug.visible
    private var biomeBusy = false
    private var lang = ""
    private val dictionary = mutableMapOf<String, String>()
    private val categories = listOf("낚시", "조이스틱", "스폰", "길", "판매", "서버 체크", "아이템 사용")
    private val params = WindowManager.LayoutParams(
        WindowManager.LayoutParams.WRAP_CONTENT, WindowManager.LayoutParams.WRAP_CONTENT,
        WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL,
        PixelFormat.TRANSLUCENT,
    ).apply { gravity = Gravity.TOP or Gravity.START }

    private fun dp(n: Int) = (n * service.resources.displayMetrics.density).roundToInt()
    private fun t(s: String) = dictionary[s] ?: s

    private fun readLang() {
        lang = prefs.getString("lang", "ko") ?: "ko"
        dictionary.clear()
        val column = when (lang) {
            "en" -> 1
            "ja" -> 2
            else -> return
        }
        for (name in listOf("pc.tsv", "mobile.tsv")) {
            service.assets.open("i18n/$name").bufferedReader().useLines { lines ->
                lines.filter { it.isNotBlank() && !it.startsWith("#") }.forEach {
                    val columns = it.split('\t')
                    columns.getOrNull(column)?.takeIf(String::isNotBlank)?.let { translated ->
                        dictionary[columns[0]] = translated.replace("\\n", "\n")
                    }
                }
            }
        }
    }

    fun update(gameVisible: Boolean, appVisible: Boolean, reset: Boolean) {
        inGame = gameVisible
        if (!inGame) {
            dismissUpdate()
            debug.update(null)
        }
        val visible = prefs.getBoolean("visible", true) && (gameVisible || appVisible && !prefs.getBoolean("hideOnApp", true))
        if (!visible || lang != prefs.getString("lang", "ko")) remove()
        if (!visible) return
        if (panel == null) show()
        panel?.let { view ->
            view.alpha = prefs.getInt("alpha", 90) / 100f
            if (reset) {
                params.x = dp(12)
                params.y = dp(12)
                wm.updateViewLayout(view, params)
            }
        }
        refresh()
    }

    fun refresh() {
        if (!inGame && panel == null) return
        if (inGame && AlphaUpdates.pings.pending && updatePopup == null) showUpdate()
        debug.update(if (inGame) Native.debugGeometry(prefs.getBoolean("debug", false)) else null)
        val phase = Native.overlayPhase()
        updateGuide(phase)
        if (recording != null && (phase != 3 || !service.routes.isRecording(Native.generation()))) {
            service.routes.stop()
            recording?.let { panel?.removeView(it) }
            recording = null
        }
        if (phase == 3 && recording == null && inGame) showRecorder()
        panel?.sync(phase)
    }

    // A separate, touch-through window never changes the control panel bounds
    // or steals a gesture aimed at Roblox, even when the panel is hidden.
    private fun showUpdate() {
        val view = text(AlphaUpdates.message(service), 13, WHITE, true).apply {
            maxWidth = dp(340)
            gravity = Gravity.CENTER
            setPadding(dp(14), dp(9), dp(14), dp(9))
            background = Deco()
        }
        val layout = WindowManager.LayoutParams(
            WindowManager.LayoutParams.WRAP_CONTENT, WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE,
            PixelFormat.TRANSLUCENT,
        ).apply { gravity = Gravity.TOP or Gravity.CENTER_HORIZONTAL; y = dp(12) }
        try {
            wm.addView(view, layout)
        } catch (_: RuntimeException) { return }
        AlphaUpdates.pings.shown()
        updatePopup = view
        view.postDelayed({ if (updatePopup === view) dismissUpdate() }, 10_000L)
    }

    fun dismissUpdate() {
        val view = updatePopup ?: return
        updatePopup = null
        runCatching { wm.removeView(view) }
    }

    private fun updateGuide(phase: Int) {
        val view = panel ?: return
        val step = guideSteps.optJSONObject(guideIndex)
        if (step == null || !inGame || phase != 0 || menu != null || picker != null) {
            guideBox?.let { view.removeView(it) }
            guideBox = null
            guideKey = ""
            return
        }
        val ready = when (step.optString("check")) {
            "inputReady" -> true
            "captureReady" -> Native.captureReady()
            "quiet" -> Quiet.granted(service)
            "calibrated" -> Native.calibrated()
            "movement" -> {
                val nav = JSONObject(Native.navigation())
                val points = nav.getJSONObject("positions")
                when {
                    step.optString("position") == "stick_edge" -> points.has("stick_center") && points.has("stick_edge")
                    step.has("position") -> points.has(step.getString("position"))
                    step.has("route") -> nav.optInt(step.getString("route")) > 0
                    else -> listOf("dialog_pos","sell_fish_pos","first_fish_pos","sell_all_pos","confirm_sell_pos","shop_close_pos").all { points.has(it) }
                }
            }
            else -> true
        }
        val key = "$guideId/$guideIndex/$ready/${step.optString("title")}"
        if (key == guideKey) return
        guideBox?.let { view.removeView(it) }
        guideKey = key
        val group = LinearLayout(service).apply { orientation = LinearLayout.VERTICAL }
        val title = step.getString("title")
        val heading = LinearLayout(service).apply { gravity = Gravity.CENTER_VERTICAL }
        heading.addView(text("${guideIndex + 1}/${guideSteps.length()}  $title", 12, FG, true),
            LinearLayout.LayoutParams(0, -2, 1f))
        group.addView(heading, LinearLayout.LayoutParams(-1, -2))
        group.addView(ScrollView(service).apply {
            addView(text(step.getString("body"), 12, MUTED))
        }, LinearLayout.LayoutParams(dp(230), dp(75)))
        val buttons = LinearLayout(service)
        fun move(next: Int) {
            val id = guideId
            guideIndex = next
            MainActivity.guideIndex(id, next)
            refresh()
        }
        heading.addView(button("닫기", MUTED) { move(-1) })
        buttons.addView(button(if (guideIndex == 0) "나중에" else "이전", MUTED) { move(guideIndex - 1) })
        if (step.optBoolean("optional") && !ready) buttons.addView(button("건너뛰기", MUTED) { move(guideIndex + 1) })
        buttons.addView(button(if (guideIndex == guideSteps.length() - 1) "완료" else "다음", ACCENT) { move(guideIndex + 1) }.apply {
            isEnabled = ready
            alpha = if (ready) 1f else .45f
        })
        group.addView(buttons)
        guideBox = group
        view.addView(group, rowParams(6))
    }

    private fun TextView.setTextIfChanged(value: String) {
        if (text.toString() != value) text = value
    }

    private fun TextView.enabledState(available: Boolean) {
        isEnabled = available
        alpha = if (available) 1f else .42f
    }

    private fun setBiome(enabled: Boolean) {
        if (biomeBusy) return
        biomeBusy = true
        refresh()
        // A private-server join posts an intent on the UI thread.
        Thread({
            val error = Native.biomeSet(enabled)
            android.os.Handler(service.mainLooper).post {
                biomeBusy = false
                feedback(error)
                refresh()
            }
        }, "acrux-biome-control").start()
    }

    private fun show() {
        readLang()
        val view = Panel()
        view.background = Deco()
        params.x = prefs.getInt("x", dp(12))
        params.y = prefs.getInt("y", dp(12))
        view.alpha = prefs.getInt("alpha", 90) / 100f
        panel = view
        try {
            wm.addView(view, params)
        } catch (error: RuntimeException) {
            panel = null
        }
    }

    fun remove() {
        debug.update(null)
        guideBox = null
        guideKey = ""
        picker?.remove()
        picker = null
        recording = null
        panel?.let { wm.removeView(it) }
        panel = null
        menu = null
    }

    fun contains(x: Float, y: Float): Boolean {
        val view = panel ?: return false
        if (picker != null) return true
        val origin = IntArray(2)
        view.getLocationOnScreen(origin)
        return x >= origin[0] && x < origin[0] + view.width && y >= origin[1] && y < origin[1] + view.height
    }

    // Move the controls out of a game tap's way without disabling the Stop
    // button or overwriting the user's saved panel location.
    fun makeRoom(packet: IntArray, end: Int): Boolean {
        val view = panel ?: return false
        if (picker != null || recording != null || menu != null) return false
        val screen = service.resources.displayMetrics
        val pad = dp(8)
        val corners = freeCorner(screen.widthPixels, screen.heightPixels, view.width, view.height, pad,
            (2 until end step 2).map { packet[it] to packet[it+1] }) ?: return false
        params.x = corners.first
        params.y = corners.second
        return runCatching { wm.updateViewLayout(view, params) }.isSuccess
    }

    private fun readyToRun(needsCapture: Boolean = true): Boolean {
        val error = when {
            !inGame -> "Roblox에서 실행하세요."
            needsCapture && !Native.captureReady() -> "화면 캡처 꺼짐 · 앱에서 시작"
            !Quiet.granted(service) -> Quiet.NEED
            else -> return true
        }
        actionError(error)
        Native.platformLog(error, 'y')
        return false
    }

    private fun operation(operation: Int) {
        if (operation != 0 && !readyToRun()) {
            refresh()
            return
        }
        actionError(Native.control(operation))
        CaptureService.refresh()
        refresh()
    }

    private fun rowParams(top: Int = 0) = LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(top) }
    private fun text(label: String, size: Int, color: Int, bold: Boolean = false) = TextView(service).apply {
        text = t(label)
        textSize = size.toFloat()
        setTextColor(color)
        if (bold) typeface = Typeface.DEFAULT_BOLD
    }

    private fun button(label: String, color: Int, click: () -> Unit) = text(
        label, 12, if (color == ACCENT) WHITE else if (color == MUTED) FG else color, true,
    ).apply {
        gravity = Gravity.CENTER
        setPadding(dp(10), dp(6), dp(10), dp(6))
        setBackgroundColor(when (color) {
            ACCENT -> ACCENT
            MUTED -> FIELD
            else -> (color and 0x00ffffff) or 0x2e000000
        })
        setOnClickListener { click() }
    }

    private fun toggleMenu() {
        if (menu != null) {
            closeMenu()
            refresh()
            return
        }
        val step = guideSteps.optJSONObject(guideIndex)
        val category = step?.let { guideCategory(it.optString("check"), it.optString("position"), it.optString("route")) }
        showMenu(category ?: prefs.getInt("category", 0).coerceIn(categories.indices))
    }

    fun showRequestedMenu(name: String) = showMenu(categories.indexOf(name).coerceAtLeast(0))

    private fun showMenu(category: Int) {
        val view = panel ?: return
        view.clearIssue()
        menu?.let { view.removeView(it) }
        val step = guideSteps.optJSONObject(guideIndex)
        val target = step?.takeIf {
            category == guideCategory(it.optString("check"), it.optString("position"), it.optString("route"))
        }
        prefs.edit().putInt("category", category).apply()
        val wrapper = LinearLayout(service).apply { orientation = LinearLayout.VERTICAL }
        categories.withIndex().chunked(4).forEach { row ->
            val tabs = LinearLayout(service)
            for ((index, label) in row) {
                val chip = button(label, MUTED) { showMenu(index) }.apply {
                    setPadding(dp(3), dp(5), dp(3), dp(5))
                    minimumHeight = dp(36)
                    isSelected = category == index
                    setTextColor(if (isSelected) WHITE else FG)
                    background = android.graphics.drawable.GradientDrawable().apply {
                        setColor(if (isSelected) 0x445865f2 else PANEL)
                        setStroke(dp(1), if (isSelected) ACCENT else LINE)
                    }
                }
                tabs.addView(chip, LinearLayout.LayoutParams(0, -1, 1f).apply {
                    if (tabs.childCount > 0) leftMargin = dp(3)
                })
            }
            wrapper.addView(tabs, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(3) })
        }
        val body = LinearLayout(service).apply { orientation = LinearLayout.VERTICAL }
        val data = JSONObject(Native.navigation())
        val points = data.optJSONObject("positions") ?: JSONObject()
        fun heading(label: String) = body.addView(text(label, 11, MUTED, true), rowParams(7))
        var highlight: TextView? = null
        fun mark(entry: TextView) {
            entry.setBackgroundColor(ACCENT)
            entry.setTextColor(WHITE)
            highlight = entry
        }
        fun item(label: String, selected: Boolean = false, action: (() -> Unit)? = null) {
            val entry = text(label, 12, FG).apply {
                setPadding(dp(6), dp(6), dp(6), dp(6))
                if (action != null) {
                    minimumHeight = dp(36)
                    gravity = Gravity.CENTER_VERTICAL
                    setOnClickListener { action() }
                }
            }
            if (selected) mark(entry)
            body.addView(entry, LinearLayout.LayoutParams(-1, -2))
        }
        fun position(key: String, label: String) {
            item((if (points.has(key)) "✓ " else "· ") + t(label), target?.optString("position") == key) { pick(key, label) }
        }
        fun route(sell: Boolean) {
            heading(if (sell) "물고기 판매 장소" else "낚시 장소")
            val count = data.optInt(if (sell) "sell" else "fish")
            item(if (count > 0) "✓ " + t("스폰 경로 · {0}구간").replace("{0}", count.toString()) else "· " + t("스폰 경로를 지정하세요"))
            val row = LinearLayout(service)
            val chosen = target?.optString("route") == (if (sell) "sell" else "fish")
            val record = button("길 기록", if (target == null || chosen) ACCENT else MUTED) {
                task(if (sell) "recordSell" else "recordFish")
            }
            if (chosen) mark(record)
            row.addView(record)
            row.addView(button("지우기", MUTED) {
                feedback(Native.clearRoute(sell))
                showMenu(category)
            }, rowParams().apply { leftMargin = dp(4) })
            body.addView(row, rowParams(4))
            item(if (sell) "스폰 → 판매 장소" else "스폰 → 낚시 장소") { task(if (sell) "shop" else "fish") }
        }
        when (category) {
            0 -> {
                heading("낚시")
                item("낚시 자동 보정", target != null) { closeMenu(); operation(1) }
                item("낚시 테스트") { closeMenu(); operation(3) }
                item("보정 · 테스트 · 길 기록 중에는 [정지] 로 멈춤")
            }
            1 -> {
                heading("조이스틱 (W · A · S · D)")
                item(if (points.has("stick_edge")) "✓ " + t("조이스틱 저장됨") else "· " + t("조이스틱 없음 — 로블록스 설정 → 이동 방식: 조이스틱"))
                item("조이스틱 찾기 (화면에서 자동으로)", target?.optString("position") == "stick_edge") {
                    val error = service.findStick()
                    if (error == null) {
                        closeMenu()
                        refresh()
                    } else feedback(error)
                }
                item("조이스틱 직접 지정 (가운데 → 가장자리)") {
                    pick("stick_center", "조이스틱 가운데") { pick("stick_edge", "조이스틱 가장자리") }
                }
                heading("점프")
                position("jump_btn", "점프 버튼 (오른쪽 아래)")
                heading("테스트")
                item("조이스틱 테스트 (W · A · S · D 0.8초씩)") { task("stickTest") }
                item("점프 테스트 (제자리 → 걸으면서)") { task("jumpTest") }
            }
            2 -> {
                heading("스폰 재설정 버튼")
                SPAWN.forEach { (key, label) -> position(key, label) }
            }
            3 -> {
                route(false)
                route(true)
                item("스폰 재설정 후 패드로 이동하세요. 기록할 때와 같은 방향과 이동 속도를 유지하세요.")
                item("목적지에서 ■로 멈춘 뒤 [도착]을 누르세요. 이전 지형 경로는 한 번 다시 기록하세요.")
                item("W 위 · A 왼쪽 · S 아래 · D 오른쪽. 한 번 눌러 이동하고 다시 눌러 멈춥니다. 가운데 ■는 이동 정지입니다.")
            }
            4 -> {
                heading("대화")
                position("talk_btn", "대화 버튼 (E) (판매 장소에 서서)")
                position("dialog_pos", "대화창")
                position("sell_fish_pos", "Sell Fish 버튼")
                heading("상점")
                item("판매 자동 보정 (NPC 앞에서 시작 → 대화 버튼은 직접)", target != null && !target.has("position")) { task("calibrateSale") }
                item(t("판매 위치 {0} / 6 저장됨").replace("{0}", SELL.count { points.has(it.first) }.toString()))
                SELL.drop(2).forEach { (key, label) -> position(key, label) }
                heading("테스트")
                item("판매 한 번 해 보기") { task("sell") }
            }
            6 -> {
                heading("아이템 사용")
                listOf("inventory_pos" to "Inventory 버튼", "items_pos" to "Items 버튼",
                    "search_pos" to "Search 버튼", "item_pos" to "아이템 칸", "amount_pos" to "수량 입력칸",
                    "use_pos" to "Use 버튼", "item_ocr_a" to "이름 읽는 칸 왼쪽 위", "item_ocr_b" to "이름 읽는 칸 오른쪽 아래")
                    .forEach { (key, label) -> position(key, label) }
            }
            5 -> {
                heading("재설정 버튼")
                SPAWN.forEach { (key, label) -> position(key, label) }
                heading("서버 체크")
                position("game_menu", "게임 메뉴 버튼 (왼쪽 줄 세 개)")
                position("private_server_commands", "Private Server Commands")
                position("ps_menu_close", "게임 메뉴 X")
                position("ps_panel_close", "내 서버 관리창 X")
            }
        }
        val scroller = ScrollView(service).apply { addView(body) }
        val available = (service.resources.displayMetrics.heightPixels - dp(184)).coerceAtLeast(dp(64))
        wrapper.addView(scroller, LinearLayout.LayoutParams(-1, minOf(dp(215), available)))
        menu = wrapper
        view.addView(wrapper, LinearLayout.LayoutParams(dp(268), -2))
        highlight?.let { focus ->
            scroller.post {
                if (menu === wrapper) {
                    val rect = android.graphics.Rect()
                    focus.getDrawingRect(rect)
                    body.offsetDescendantRectToMyCoords(focus, rect)
                    scroller.scrollTo(0, (rect.top - scroller.height / 3).coerceAtLeast(0))
                }
            }
        }
        refresh()
    }

    private fun closeMenu() {
        menu?.let { panel?.removeView(it) }
        menu = null
    }

    private fun feedback(error: String?) {
        error?.let { Toast.makeText(service, t(it), Toast.LENGTH_SHORT).show() }
    }

    private fun actionError(error: String?) {
        val view = panel
        view?.clearIssue()
        if (error == null) return
        if (view == null || !inGame || menu != null || guideBox != null || recording != null) {
            Toast.makeText(service, t(error), Toast.LENGTH_LONG).show()
            return
        }
        val cause = error.removePrefix("자동 낚시를 시작하려면 이동과 판매 설정을 마쳐 주세요. ")
        view.showIssue(cause, recoveryCategory(cause))
    }

    private fun task(name: String) {
        if (!readyToRun(name == "sell" || name == "calibrateSale")) return
        val error = Native.task(name)
        if (error == null && Native.routeOnly()) service.scheduleRoute()
        CaptureService.refresh()
        actionError(error)
        if (error == null) closeMenu()
        refresh()
    }

    private fun pick(key: String, label: String, saved: (() -> Unit)? = null) {
        if (!inGame || Native.active() || picker != null) {
            feedback("Roblox에서 실행 중인 작업을 멈춘 뒤 위치를 지정하세요.")
            return
        }
        val view = panel ?: return
        val points = JSONObject(Native.navigation()).optJSONObject("positions")
        val at = points?.optJSONArray(key)?.let { Pair(it.getDouble(0), it.getDouble(1)) }
        view.visibility = View.GONE
        try {
            picker = PositionPicker(service, t(label) + " — " + t("화면을 끌어서 포인터를 옮기세요"), at) { point ->
                picker = null
                view.visibility = View.VISIBLE
                if (point != null) {
                    val error = Native.setPoint(key, point.first, point.second)
                    feedback(error)
                    when {
                        error == null && saved != null -> saved()
                        error == null && guideSteps.optJSONObject(guideIndex)?.optString("position") == key -> {
                            closeMenu()
                            refresh()
                        }
                        else -> showMenu(prefs.getInt("category", 0))
                    }
                }
            }
        } catch (error: RuntimeException) {
            view.visibility = View.VISIBLE
            feedback("위치 지정 창을 띄우지 못했습니다.")
        }
    }

    private fun showRecorder() {
        val view = panel ?: return
        closeMenu()
        val pad = LinearLayout(service).apply { orientation = LinearLayout.VERTICAL }
        val generation = Native.generation()
        try {
            if (!service.routes.beginRecord(generation)) return
        } catch (_: org.json.JSONException) {
            service.routes.stop()
            Native.inputRejected(generation, 3)
            feedback("터치 경로를 만들 수 없습니다. 조이스틱과 점프 위치를 확인하세요.")
            return
        } catch (_: RuntimeException) {
            service.routes.stop()
            Native.inputRejected(generation, 4)
            feedback("길 기록 패드를 열지 못했습니다. 조작 창을 다시 켜 주세요.")
            return
        }
        pad.addView(button("도착", ACCENT) { service.routes.arrive(generation) }, rowParams(6))
        view.addView(pad, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
        recording = pad
    }

    private inner class Panel : LinearLayout(service) {
        private val slop = ViewConfiguration.get(service).scaledTouchSlop
        private var startX = 0f
        private var startY = 0f
        private var x = 0
        private var y = 0
        private var moving = false
        private var inMenu = false
        private var collapsed = prefs.getBoolean("collapsed", false)
        private var mode: PanelMode? = null
        private val details = LinearLayout(service).apply { orientation = VERTICAL }
        private val status = text("대기", 11, MUTED).apply { maxWidth = dp(184); maxLines = 3 }
        private val bio = text("바이옴", 12, MUTED, true)
        private val begin = button("시작", MUTED) { setBiome(true) }
        private val end = button("정지", MUTED) { setBiome(false) }
        private val controls = LinearLayout(service)
        private var issue: LinearLayout? = null
        private val run = button("시작", ACCENT) { operation(if (Native.overlayPhase() > 0) 0 else 2) }
        private val miniStop = button("바이옴 정지", MUTED) { setBiome(false) }
        private val settings = button("⚙", MUTED, ::toggleMenu)
        private val fold = button("접기", MUTED) {
            clearIssue()
            collapsed = !collapsed
            prefs.edit().putBoolean("collapsed", collapsed).apply()
            refresh()
        }

        init {
            orientation = VERTICAL
            isClickable = true
            val title = text("ACRUX MACRO", 12, FG, true)
            title.letterSpacing = 0.12f
            details.addView(title)
            details.addView(status, rowParams(2))
            val buttons = LinearLayout(service).apply { gravity = Gravity.CENTER_VERTICAL }
            buttons.addView(bio)
            buttons.addView(begin, rowParams().apply { leftMargin = dp(6) })
            buttons.addView(end, rowParams().apply { leftMargin = dp(4) })
            details.addView(buttons, rowParams(6))
            addView(details)
            for (control in listOf(run, miniStop, settings, fold)) {
                control.minimumHeight = dp(40)
                control.minimumWidth = dp(44)
                controls.addView(control, rowParams().apply { if (control !== run) leftMargin = dp(4) })
            }
            addView(controls)
        }

        fun clearIssue() {
            issue?.let { removeView(it) }
            issue = null
        }

        fun showIssue(error: String, category: Int?) {
            val box = LinearLayout(service).apply { orientation = VERTICAL }
            box.addView(text(error, 12, YELLOW).apply { maxWidth = dp(218) })
            val actions = LinearLayout(service)
            if (category != null) actions.addView(button("⚙ " + t(categories[category]), MUTED) { showMenu(category) })
            actions.addView(button("닫기", MUTED, ::clearIssue), rowParams().apply { leftMargin = dp(4) })
            box.addView(actions, rowParams(4))
            issue = box
            addView(box, rowParams(6))
        }

        fun sync(phase: Int) {
            if (issue != null && (phase > 0 || guideBox != null)) clearIssue()
            val indicator = Native.biomeIndicator()
            val active = indicator != Native.BIOME_OFF
            val next = panelMode(collapsed, phase, menu != null, guideBox != null)
            if (mode != next) {
                mode = next
                val compact = next == PanelMode.COMPACT
                val normal = next == PanelMode.FULL
                val padding = dp(if (compact) 5 else 9)
                setPadding(padding, padding, padding, padding)
                details.visibility = if (normal) VISIBLE else GONE
                fold.visibility = if (normal || compact) VISIBLE else GONE
                fold.setTextIfChanged(t(if (compact) "펼치기" else "접기"))
                settings.visibility = if (compact || next == PanelMode.RECORDING) GONE else VISIBLE
                settings.setTextIfChanged(if (next == PanelMode.MENU) t("닫기") else "⚙")
                settings.contentDescription = t(if (next == PanelMode.MENU) "닫기" else "설정")
                controls.layoutParams = LinearLayout.LayoutParams(if (compact) -2 else -1, -2).apply {
                    if (normal) topMargin = dp(6)
                }
                run.layoutParams = if (compact || next == PanelMode.RECORDING) rowParams()
                    else LinearLayout.LayoutParams(0, -2, 1f)
            }
            run.setTextIfChanged(t(if (phase > 0) "정지" else "시작"))
            miniStop.visibility = if (active && next != PanelMode.FULL) VISIBLE else GONE
            if (miniStop.visibility == VISIBLE) miniStop.enabledState(!biomeBusy)
            if (next != PanelMode.FULL) return
            val message = if (Native.captureReady() || phase > 0) Native.message() else "화면 캡처 꺼짐 · 앱에서 시작"
            status.setTextIfChanged(t(if (message == "대기 중") "대기" else message))
            begin.enabledState(!biomeBusy && !active)
            end.enabledState(!biomeBusy && active)
            val color = when (indicator) {
                Native.BIOME_OFF -> MUTED
                Native.BIOME_WATCHING -> GREEN
                else -> YELLOW
            }
            if (bio.currentTextColor != color) bio.setTextColor(color)
        }

        // Expanding near the right or bottom edge must keep the controls reachable.
        override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
            super.onSizeChanged(w, h, oldw, oldh)
            val metrics = resources.displayMetrics
            val left = clampPosition(params.x, w, metrics.widthPixels)
            val top = clampPosition(params.y, h, metrics.heightPixels)
            if (left == params.x && top == params.y) return
            params.x = left
            params.y = top
            post { if (panel === this && isAttachedToWindow) wm.updateViewLayout(this, params) }
        }

        override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
            if (event.actionMasked == MotionEvent.ACTION_DOWN) {
                startX = event.rawX
                startY = event.rawY
                x = params.x
                y = params.y
                moving = false
                inMenu = recording != null || menu?.let { event.y >= it.top } == true ||
                    guideBox?.let { event.y >= it.top } == true
            }
            if (!inMenu && event.actionMasked == MotionEvent.ACTION_MOVE && dragged(event)) {
                moving = true
                move(event)
                return true
            }
            return false
        }

        private fun dragged(event: MotionEvent) = abs(event.rawX - startX) > slop || abs(event.rawY - startY) > slop

        private fun move(event: MotionEvent) {
            val metrics = resources.displayMetrics
            params.x = clampPosition(x + (event.rawX - startX).toInt(), width, metrics.widthPixels)
            params.y = clampPosition(y + (event.rawY - startY).toInt(), height, metrics.heightPixels)
            wm.updateViewLayout(this, params)
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (!inMenu && event.actionMasked == MotionEvent.ACTION_MOVE && (moving || dragged(event))) {
                moving = true
                move(event)
                return true
            }
            if (moving && event.actionMasked in listOf(MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL)) {
                prefs.edit().putInt("x", params.x).putInt("y", params.y).apply()
                moving = false
                return true
            }
            return super.onTouchEvent(event)
        }
    }

    private inner class Deco : Drawable() {
        private val paint = Paint()
        override fun draw(canvas: Canvas) {
            val left = bounds.left.toFloat()
            val top = bounds.top.toFloat()
            val right = bounds.right.toFloat()
            val bottom = bounds.bottom.toFloat()
            paint.color = 0xf22b2d31.toInt()
            canvas.drawRect(left, top, right, bottom, paint)
            paint.color = LINE
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = dp(1).toFloat()
            canvas.drawRect(left + .5f, top + .5f, right - .5f, bottom - .5f, paint)
            paint.style = Paint.Style.FILL
            paint.color = WHITE
            val arm = dp(10).toFloat()
            val stroke = dp(2).toFloat()
            for (y in listOf(top, bottom - stroke)) {
                canvas.drawRect(left, y, left + arm, y + stroke, paint)
                canvas.drawRect(right - arm, y, right, y + stroke, paint)
            }
            for (x in listOf(left, right - stroke)) {
                canvas.drawRect(x, top, x + stroke, top + arm, paint)
                canvas.drawRect(x, bottom - arm, x + stroke, bottom, paint)
            }
        }
        override fun setAlpha(alpha: Int) = Unit
        override fun setColorFilter(filter: ColorFilter?) = Unit
        @Deprecated("Required by Drawable")
        override fun getOpacity() = PixelFormat.TRANSLUCENT
    }

    internal enum class PanelMode { FULL, COMPACT, GUIDE, MENU, RECORDING }

    companion object {
        internal fun guideCategory(check: String, position: String, route: String): Int? = when {
            check == "calibrated" -> 0
            check != "movement" -> null
            position == "jump_btn" || position == "stick_edge" -> 1
            SPAWN.any { it.first == position } -> 2
            route == "fish" || route == "sell" -> 3
            else -> 4
        }

        internal fun recoveryCategory(error: String): Int? = when {
            "조이스틱" in error || "점프 버튼" in error -> 1
            "스폰 재설정" in error -> 2
            "길을" in error || "경로" in error -> 3
            "판매 위치" in error || "대화 버튼" in error -> 4
            "낚시 자동 보정" in error -> 0
            else -> null
        }

        internal fun panelMode(collapsed: Boolean, phase: Int, menu: Boolean, guide: Boolean): PanelMode = when {
            phase == 3 -> PanelMode.RECORDING
            menu -> PanelMode.MENU
            guide -> PanelMode.GUIDE
            collapsed -> PanelMode.COMPACT
            else -> PanelMode.FULL
        }

        internal fun clampPosition(value: Int, size: Int, screen: Int) =
            value.coerceIn(0, (screen - size).coerceAtLeast(0))

        internal fun freeCorner(width: Int, height: Int, w: Int, h: Int, pad: Int, points: List<Pair<Int,Int>>): Pair<Int,Int>? {
            if (w <= 0 || h <= 0 || width < w + 2*pad || height < h + 2*pad) return null
            for (y in listOf(pad, height - h - pad)) {
                for (x in listOf(width - w - pad, pad)) {
                    if (points.none { (px, py) -> px in x-pad..x+w+pad && py in y-pad..y+h+pad }) return x to y
                }
            }
            return null
        }
        internal var guideId = ""
        internal var guideIndex = -1
        internal var guideSteps = org.json.JSONArray()

        const val PANEL = 0xff2b2d31.toInt()
        const val FIELD = 0xff383a40.toInt()
        const val LINE = 0xff3f4147.toInt()
        const val FG = 0xffdbdee1.toInt()
        const val MUTED = 0xff949ba4.toInt()
        const val ACCENT = 0xff5865f2.toInt()
        const val GREEN = 0xff3ba55d.toInt()
        const val YELLOW = 0xfff0b232.toInt()
        const val WHITE = 0xffffffff.toInt()
        val SPAWN = listOf(
            "menu_btn" to "로블록스 메뉴 버튼 (왼쪽 위)", "reset_btn" to "캐릭터 재설정 버튼 (메뉴 안)",
            "reset_confirm" to "재설정 확인 버튼",
        )
        val SELL = listOf(
            "dialog_pos" to "대화창", "sell_fish_pos" to "Sell Fish 버튼",
            "first_fish_pos" to "첫 번째 물고기 칸", "sell_all_pos" to "Sell All 버튼",
            "confirm_sell_pos" to "확인 Sell 버튼", "shop_close_pos" to "상점 닫기 X",
        )
    }
}
