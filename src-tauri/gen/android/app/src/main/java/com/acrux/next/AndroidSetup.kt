package com.acrux.next

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.nio.ByteBuffer

@InvokeArg
class OverlayOptions {
    var visible = true
    var hideOnApp = true
    var alpha = 90
    var debug = false
    var lang = "ko"
    var reset = false
}

@InvokeArg
class BiomeAction { var action = "refresh" }

@InvokeArg
class OpenUrlOptions { var url = ""; var generation = 0 }

@InvokeArg
class ReportOptions { var action = ""; var enabled = false; var clip = true; var wifiOnly = true; var quality = 0; var fps = 0 }

@InvokeArg
class GuideOptions { var guideId = ""; var index = -1; var steps = "[]" }

@InvokeArg
class ClipboardOptions { var action = ""; var text = "" }

@InvokeArg
class PackageOptions { var packageName = "" }

@TauriPlugin
class AndroidSetup(private val activity: Activity) : Plugin(activity) {
    @Command
    fun biome(invoke: Invoke) {
        val args = invoke.parseArgs(BiomeAction::class.java)
        activity.runOnUiThread {
            try { LogService.action(activity, args.action); invoke.resolve() }
            catch (error: RuntimeException) { invoke.reject(error.toString()) }
        }
    }
    // This check is informational. Only a bound service makes input ready.
    private fun inputStatus(): String {
        if (TapService.current != null) return "connected"
        return try {
            val manager = activity.getSystemService(android.view.accessibility.AccessibilityManager::class.java)
            val apps = manager.getEnabledAccessibilityServiceList(
                android.accessibilityservice.AccessibilityServiceInfo.FEEDBACK_ALL_MASK
            ).map { it.resolveInfo.serviceInfo.packageName }
            when {
                activity.packageName in apps -> "connecting"
                "com.acrux.mobile" in apps -> "stable"
                else -> "off"
            }
        } catch (_: RuntimeException) { "unknown" }
    }

    @Command
    fun biomeTransport(invoke: Invoke) {
        invoke.resolve(app.tauri.plugin.JSObject().apply {
            put("access", inputStatus())
            put("quiet", Quiet.granted(activity))
            put("connection", LogService.adbState)
            put("testOutput", LogService.testOutput)
            put("testUntil", LogService.testUntil)
        })
    }

    @Command
    fun accessibility(invoke: Invoke) {
        activity.runOnUiThread {
            try {
                activity.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
                invoke.resolve()
            } catch (error: RuntimeException) {
                invoke.reject(error.toString())
            }
        }
    }

    @Command
    fun capture(invoke: Invoke) {
        activity.runOnUiThread {
            try {
                (activity as MainActivity).requestCapture()
                invoke.resolve()
            } catch (error: RuntimeException) {
                invoke.reject(error.toString())
            }
        }
    }

    @Command
    fun stopCapture(invoke: Invoke) {
        activity.stopService(Intent(activity, CaptureService::class.java))
        invoke.resolve()
    }

    @Command
    fun appInfo(invoke: Invoke) = open(invoke, Intent(
        Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null),
    ))

    @Command
    fun donate(invoke: Invoke) = open(invoke, Intent(Intent.ACTION_VIEW, Uri.parse("https://ko-fi.com/acrux_")))

    @Command
    fun openUrl(invoke: Invoke) {
        val args = invoke.parseArgs(OpenUrlOptions::class.java)
        open(invoke, Intent(Intent.ACTION_VIEW, Uri.parse(args.url)))
    }

    @Command
    fun guide(invoke: Invoke) {
        val args = invoke.parseArgs(GuideOptions::class.java)
        activity.runOnUiThread {
            try {
                val steps = org.json.JSONArray(args.steps)
                require(steps.length() <= 64 && (args.index == -1 || args.index in 0 until steps.length()))
                Overlay.guideId = args.guideId
                Overlay.guideSteps = steps
                Overlay.guideIndex = args.index
                TapService.refresh()
                invoke.resolve()
            } catch (error: Exception) { invoke.reject("안내 단계를 열지 못했습니다.") }
        }
    }

    @Command
    fun updateApp(invoke: Invoke) {
        when (invoke.parseArgs(BiomeAction::class.java).action) {
            "check" -> AlphaUpdates.check(activity, startup = false)
            "autoOn" -> AlphaUpdates.configure(activity, true)
            "autoOff" -> AlphaUpdates.configure(activity, false)
            else -> return invoke.reject("알 수 없는 업데이트 요청입니다.")
        }
        invoke.resolve()
    }

    @Command
    fun reportOptions(invoke: Invoke) {
        val args = invoke.parseArgs(ReportOptions::class.java)
        activity.runOnUiThread {
            try {
                when (args.action) {
                    "set" -> {
                        if(args.quality !in HdClip.QUALITY_NAMES.indices || args.fps !in HdClip.FPS_CHOICES) return@runOnUiThread invoke.reject("클립 설정을 확인하세요.")
                        HdClip.quality=args.quality; HdClip.fps=args.fps; HdClip.wifiOnly=args.wifiOnly
                        if (BugReport.clip && !args.clip && BugReport.on) BugReport.enabled(false)
                        BugReport.clip = args.clip
                        BugReport.prefs().edit().putInt("quality",args.quality).putInt("fps",args.fps).putBoolean("wifiOnly",args.wifiOnly).putBoolean("clip",args.clip).apply()
                        BugReport.enabled(args.enabled)
                    }
                    "send" -> if (!BugReport.manual()) return@runOnUiThread invoke.reject("보고를 켜고 이전 신고 후 1분이 지나면 보낼 수 있습니다.")
                    "quiet" -> Quiet.openSettings(activity)
                    "clearCrash" -> Crash.clear()
                    "get" -> Unit
                    else -> return@runOnUiThread invoke.reject("알 수 없는 요청입니다.")
                }
                invoke.resolve(app.tauri.plugin.JSObject().apply {
                    put("autoUpdate", AlphaUpdates.automatic(activity)); put("updateStatus", AlphaUpdates.status)
                    put("enabled", BugReport.on); put("clip",BugReport.clip); put("quality",HdClip.quality); put("fps",HdClip.fps)
                    put("wifiOnly",HdClip.wifiOnly);put("result",BugReport.lastResult);put("quiet",Quiet.granted(activity))
                    put("windowCapture", android.os.Build.VERSION.SDK_INT>=34);put("crash",Crash.read() ?: "")
                })
            } catch (error: RuntimeException) {invoke.reject(error.toString())}
        }
    }

    @Command
    fun routeClipboard(invoke: Invoke) {
        val args = invoke.parseArgs(ClipboardOptions::class.java)
        activity.runOnUiThread {
            val cb = activity.getSystemService(android.content.ClipboardManager::class.java)
                ?: return@runOnUiThread invoke.reject("클립보드를 사용할 수 없습니다.")
            try {
                val out = app.tauri.plugin.JSObject()
                if (args.action == "copy") cb.setPrimaryClip(android.content.ClipData.newPlainText("Acrux routes", args.text))
                else {
                    val clip = cb.primaryClip
                    val text = if (clip != null && clip.itemCount > 0) clip.getItemAt(0).text else null
                    if (text == null || text.length > 2000000) return@runOnUiThread invoke.reject("클립보드에 Acrux 길이 없습니다.")
                    out.put("text", text.toString())
                }
                invoke.resolve(out)
            } catch (error: RuntimeException) { invoke.reject(error.toString()) }
        }
    }

    @Command
    fun serverMenu(invoke: Invoke) = openGameMenu(invoke, "서버 체크")

    @Command
    fun itemMenu(invoke: Invoke) = openGameMenu(invoke, "아이템 사용")

    private fun openGameMenu(invoke: Invoke, menu: String) {
        val service = TapService.current ?: return invoke.reject("접근성 권한을 켜 주세요.")
        val game = activity.packageManager.getLaunchIntentForPackage("com.roblox.client")
            ?: return invoke.reject("Roblox를 찾지 못했습니다.")
        activity.runOnUiThread {
            try {
                service.startActivity(game.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                service.requestMenu(menu)
                invoke.resolve()
            } catch (error: RuntimeException) { invoke.reject(error.toString()) }
        }
    }

    @Command
    fun bringGameForward(invoke: Invoke) {
        val tapper = TapService.current ?: return invoke.reject("접근성 권한이 필요합니다.")
        val previous = tapper.foregroundPackage
        activity.runOnUiThread {
            val target = activity.packageManager.getLaunchIntentForPackage("com.roblox.client")
            if (target == null) {
                invoke.reject("Roblox를 찾지 못했습니다.")
                return@runOnUiThread
            }
            try {
                tapper.startActivity(target.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                invoke.resolve(app.tauri.plugin.JSObject().apply { put("previous", previous ?: "") })
            } catch (error: RuntimeException) {
                invoke.reject(error.toString())
            }
        }
    }

    @Command
    fun restorePackage(invoke: Invoke) {
        val args = invoke.parseArgs(PackageOptions::class.java)
        val target = activity.packageManager.getLaunchIntentForPackage(args.packageName)
        if (target == null || TapService.current?.gameVisible != true) return invoke.resolve()
        open(invoke, target.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    @Command
    fun biomeJoin(invoke: Invoke) {
        val args = invoke.parseArgs(OpenUrlOptions::class.java)
        val url = Uri.parse(args.url)
        if (url.scheme != "roblox") return invoke.reject("비공개 서버 링크를 확인하세요.")
        activity.runOnUiThread {
            try {
                // Do not interrupt the current game or require the recovery service.
                val from = BiomeLog.timestamp()
                (TapService.current ?: activity).startActivity(
                    Intent(Intent.ACTION_VIEW, url).setPackage("com.roblox.client")
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                )
                LogService.joinFrom = from
                invoke.resolve()
            } catch (_: RuntimeException) {
                invoke.reject("Roblox 비공개 서버를 열지 못했습니다.")
            }
        }
    }

    @Command
    fun rejoin(invoke: Invoke) {
        val args = invoke.parseArgs(OpenUrlOptions::class.java)
        val tapper = TapService.current ?: return invoke.reject("접근성 권한이 필요합니다.")
        fun cancelled() = !Native.inputCurrent(args.generation) || TapService.current !== tapper
        Thread {
            if (cancelled()) return@Thread invoke.reject("서버 복귀가 취소됐습니다.")
            if (Adb.connected) {
                try {
                    Adb.shell(activity, "am force-stop com.roblox.client", 5000) {}
                    Thread.sleep(1000)
                } catch (_: Exception) {
                    Native.platformLog("ADB에서 Roblox를 종료하지 못해 링크를 엽니다.", 'y')
                }
            }
            activity.runOnUiThread {
                if (cancelled()) return@runOnUiThread invoke.reject("서버 복귀가 취소됐습니다.")
                val view = Intent(Intent.ACTION_VIEW, Uri.parse(args.url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                try {
                    try { tapper.startActivity(Intent(view).setPackage("com.roblox.client")) }
                    catch (_: android.content.ActivityNotFoundException) { tapper.startActivity(view) }
                    invoke.resolve()
                } catch (error: RuntimeException) {
                    invoke.reject(error.toString())
                }
            }
        }.start()
    }

    private fun open(invoke: Invoke, intent: Intent) {
        activity.runOnUiThread {
            try {
                activity.startActivity(intent)
                invoke.resolve()
            } catch (error: RuntimeException) {
                invoke.reject(error.toString())
            }
        }
    }

    @Command
    fun overlay(invoke: Invoke) {
        val args = invoke.parseArgs(OverlayOptions::class.java)
        activity.runOnUiThread {
            val prefs = activity.getSharedPreferences("overlay", Activity.MODE_PRIVATE)
            val editor = prefs.edit()
                .putBoolean("visible", args.visible)
                .putBoolean("hideOnApp", args.hideOnApp)
                .putInt("alpha", args.alpha.coerceIn(40, 100))
                .putBoolean("debug", args.debug)
                .putString("lang", args.lang)
            if (args.reset) editor.remove("x").remove("y")
            editor.apply()
            if (!args.visible && Native.active()) Native.control(0)
            TapService.refresh(args.reset)
            invoke.resolve()
        }
    }

}

object Native {
    init {
        System.loadLibrary("acrux_lib")
    }

    // No log, history or webhook data crosses JNI to paint the indicator.
    const val BIOME_OFF = 0
    const val BIOME_WATCHING = 2
    @JvmStatic external fun biomeIndicator(): Int
    @JvmStatic external fun biomeSet(enabled: Boolean): String?
    @JvmStatic external fun biomeLine(line: String, source: Int, snapshot: Boolean): Boolean
    @JvmStatic external fun biomeConnection(ready: Boolean, message: String)
    @JvmStatic external fun reportEvents(after: Long, since: Long): String
    @JvmStatic external fun reportLog(since: Long): String
    @JvmStatic external fun platformLog(message: String, color: Char)
    @JvmStatic external fun capture(ready: Boolean)
    @JvmStatic external fun accessibility(ready: Boolean)
    @JvmStatic external fun active(): Boolean
    @JvmStatic external fun frameIntervalMs(): Int
    @JvmStatic external fun inputCurrent(generation: Int): Boolean
    @JvmStatic external fun overlayPhase(): Int
    @JvmStatic external fun calibrated(): Boolean
    @JvmStatic external fun captureReady(): Boolean
    @JvmStatic external fun debugGeometry(enabled: Boolean): String?
    @JvmStatic external fun gameVisible(visible: Boolean)
    @JvmStatic external fun gestureAck(generation: Int, ok: Boolean)
    @JvmStatic external fun noTarget()
    @JvmStatic external fun inputRejected(generation: Int, reason: Int)
    @JvmStatic external fun message(): String
    @JvmStatic external fun task(task: String): String?
    @JvmStatic external fun saveStick(x: Double, y: Double, edgeX: Double): String?
    @JvmStatic external fun setPoint(key: String, x: Double, y: Double): String?
    @JvmStatic external fun navigation(): String
    @JvmStatic external fun recordPad(generation: Int, x: Int, y: Int, jump: Boolean, micros: Long)
    @JvmStatic external fun routeStep(generation: Int, index: Int, nowNanos: Long)
    @JvmStatic external fun routeVisualId(captureNanos: Long): Long
    @JvmStatic external fun routeAdjust(generation: Int, index: Int): Int
    @JvmStatic external fun routeOnly(): Boolean
    @JvmStatic external fun routeTick(width: Int, height: Int): IntArray?
    @JvmStatic external fun finishRoute(generation: Int): String?
    @JvmStatic external fun generation(): Int
    @JvmStatic external fun clearRoute(sell: Boolean): String?
    @JvmStatic external fun control(operation: Int): String?
    @JvmStatic external fun frame(buffer: ByteBuffer, width: Int, height: Int, rowStride: Int, pixelStride: Int, debugMask: Boolean, routeId: Long, captureNanos: Long): IntArray?
}
