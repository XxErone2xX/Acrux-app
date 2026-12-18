package com.acrux.next

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.core.content.FileProvider
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import java.io.File
import java.io.InputStream
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.Executors
import javax.net.ssl.HttpsURLConnection

// Only the tiny, per-platform marker is read during play. The APK and installer
// remain exclusively on the verified startup/manual path below.
internal class UpdatePings(private var lastRun: Int) {
    private val marker = Regex("([1-9][0-9]{0,9}) [0-9a-f]{40}")
    var pending = false
        private set

    fun accept(value: String): Boolean {
        val run = marker.matchEntire(value.trim())?.groupValues?.get(1)?.toIntOrNull() ?: return false
        if (run <= lastRun) return false
        lastRun = run
        pending = true
        return true
    }

    fun shown() { pending = false }
}

internal object AlphaUpdates {
    private const val release = "https://github.com/XxErone2xX/Acrux-app/releases/download/alpha/Acrux-Alpha.apk"
    private const val limit = 160L * 1024 * 1024
    private val worker = Executors.newSingleThreadExecutor()
    @Volatile var status = ""
        private set
    @Volatile private var busy = false
    private var checked = false
    private const val interval = 5 * 60_000L
    private const val channel = "alpha-updates"
    private var watching = false
    val pings = UpdatePings(BuildConfig.VERSION_CODE - 1_000_000)

    // Called on the main thread from either entry point. Keep only the application
    // context, and don't poll while the accessibility service alone is idle.
    fun watch(context: Context) {
        if (watching || BuildConfig.VERSION_CODE <= 1_000_000) return
        watching = true
        val app = context.applicationContext
        val main = Handler(Looper.getMainLooper())
        val timer = object : Runnable {
            override fun run() {
                main.postDelayed(this, interval)
                if (busy || (TapService.current?.gameVisible != true &&
                    !ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED))) return
                worker.execute {
                    val marker = try {
                        fetch("$release.version") { input ->
                            val bytes = ByteArray(96)
                            val size = java.io.DataInputStream(input).readFullyBounded(bytes)
                            String(bytes, 0, size, Charsets.US_ASCII)
                        }
                    } catch (_: Exception) { return@execute }
                    main.post {
                        if (pings.accept(marker)) {
                            val message = message(app)
                            if (!busy) status = message
                            // Notification permission never gates the in-game popup.
                            runCatching { notify(app, message) }
                        }
                    }
                }
            }
        }
        main.postDelayed(timer, interval)
    }

    fun message(context: Context) = when (context.getSharedPreferences("overlay", 0).getString("lang", "ko")) {
        "en" -> "Update available. Check Acrux settings after your session."
        "ja" -> "新しいバージョンがあります。終了後にAcruxの設定をご確認ください。"
        else -> "새 버전이 있습니다. 작업이 끝나면 Acrux 설정에서 확인하세요."
    }

    private fun notify(context: Context, message: String) {
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED) return
        val manager = context.getSystemService(NotificationManager::class.java)
        if (!manager.areNotificationsEnabled()) return
        manager.createNotificationChannel(NotificationChannel(channel, "Acrux Alpha", NotificationManager.IMPORTANCE_LOW))
        if (manager.getNotificationChannel(channel)?.importance == NotificationManager.IMPORTANCE_NONE) return
        manager.notify(418, Notification.Builder(context, channel)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle("Acrux Alpha")
            .setContentText(message)
            .setStyle(Notification.BigTextStyle().bigText(message))
            .setOnlyAlertOnce(true)
            .build())
    }

    fun automatic(activity: Activity) = activity.getSharedPreferences("updates", 0).getBoolean("auto", true)

    fun configure(activity: Activity, enabled: Boolean) {
        activity.getSharedPreferences("updates", 0).edit().putBoolean("auto", enabled).apply()
    }

    @Synchronized fun check(activity: Activity, startup: Boolean) {
        if (busy || startup && (checked || !automatic(activity))) return
        if (startup && Native.active()) return
        checked = true
        busy = true
        status = "업데이트 확인 중…"
        worker.execute {
            try {
                val digest = fetch("$release.sha256") { stream ->
                    val bytes = ByteArray(256)
                    val count = java.io.DataInputStream(stream).readFullyBounded(bytes)
                    String(bytes, 0, count, Charsets.US_ASCII).trim().lowercase()
                }
                require(digest.matches(Regex("[0-9a-f]{64}"))) { "배포된 파일의 확인 값을 읽지 못했습니다." }
                val pm = activity.packageManager
                val installed = pm.getPackageInfo(activity.packageName, signatureFlags())
                val prefs = activity.getSharedPreferences("updates", 0)
                val local = if (prefs.getLong("installedAt", -1) == installed.lastUpdateTime) prefs.getString("digest", null) else null
                val current = local ?: File(activity.applicationInfo.sourceDir).inputStream().use { hash(it) }.also {
                    prefs.edit().putLong("installedAt", installed.lastUpdateTime).putString("digest", it).apply()
                }
                if (current == digest) {
                    status = "최신 버전입니다."
                    return@execute
                }

                val dir = File(activity.cacheDir, "updates").also { it.mkdirs() }
                val apk = File(dir, "Acrux-Alpha.apk")
                if (!apk.isFile || apk.inputStream().use { hash(it) } != digest) {
                    status = "새 버전을 받는 중…"
                    val part = File(dir, "download.part")
                    try {
                        val received = fetch(release) { input -> part.outputStream().use { output -> hash(input, output) } }
                        require(received == digest) { "받은 파일의 확인 값이 다릅니다. 잠시 뒤 다시 확인하세요." }
                        kotlin.check(part.renameTo(apk)) { "업데이트 파일을 저장하지 못했습니다." }
                    } finally { part.delete() }
                }

                val next = pm.getPackageArchiveInfo(apk.absolutePath, signatureFlags())
                require(next != null && next.packageName == installed.packageName &&
                    signers(next).isNotEmpty() && signers(next) == signers(installed)) { "앱의 서명이 일치하지 않습니다." }
                if (versionCode(next) <= versionCode(installed)) {
                    status = "최신 버전입니다."
                    return@execute
                }
                status = "업데이트를 설치할 수 있습니다."
                activity.runOnUiThread {
                    if (!activity.isFinishing && !activity.isDestroyed && activity.hasWindowFocus() &&
                        !Native.active() && (!startup || automatic(activity))) {
                        try { install(activity, apk, startup) } catch (error: RuntimeException) {
                            status = error.localizedMessage ?: "설치 화면을 열지 못했습니다."
                        }
                    }
                }
            } catch (error: Exception) {
                status = "업데이트 확인 실패 · " + (error.localizedMessage ?: "연결을 확인하세요.")
            } finally { busy = false }
        }
    }

    private fun java.io.DataInputStream.readFullyBounded(bytes: ByteArray): Int {
        var used = 0
        while (used < bytes.size) {
            val n = read(bytes, used, bytes.size - used)
            if (n < 0) return used
            used += n
        }
        error("배포 정보를 읽지 못했습니다.")
    }

    private fun <T> fetch(url: String, consume: (InputStream) -> T): T {
        var target = URL(url)
        repeat(5) {
            require(target.protocol == "https" && target.host in setOf("github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"))
            val connection = target.openConnection() as HttpsURLConnection
            connection.instanceFollowRedirects = false
            connection.useCaches = false
            connection.connectTimeout = 10000
            connection.readTimeout = 30000
            try {
                when (connection.responseCode) {
                    200 -> return connection.inputStream.use(consume)
                    301, 302, 303, 307, 308 -> target = URL(target, connection.getHeaderField("Location") ?: error("배포 파일 위치를 읽지 못했습니다."))
                    else -> error("HTTP ${connection.responseCode}")
                }
            } finally { connection.disconnect() }
        }
        error("배포 파일의 위치를 확인하지 못했습니다.")
    }

    private fun hash(input: InputStream, output: java.io.OutputStream? = null): String {
        val digest = MessageDigest.getInstance("SHA-256")
        val bytes = ByteArray(64 * 1024)
        var total = 0L
        while (true) {
            val n = input.read(bytes)
            if (n < 0) break
            total += n
            require(total <= limit) { "업데이트 파일이 너무 큽니다." }
            digest.update(bytes, 0, n)
            output?.write(bytes, 0, n)
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    @Suppress("DEPRECATION")
    private fun signatureFlags() = if (Build.VERSION.SDK_INT >= 28) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES

    @Suppress("DEPRECATION")
    private fun signers(info: PackageInfo) =
        (if (Build.VERSION.SDK_INT >= 28) info.signingInfo?.apkContentsSigners else info.signatures)?.toSet().orEmpty()

    @Suppress("DEPRECATION")
    private fun versionCode(info: PackageInfo) = if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()

    private fun install(activity: Activity, apk: File, startup: Boolean) {
        if (!activity.packageManager.canRequestPackageInstalls()) {
            status = "설치 권한을 허용한 뒤 확인을 눌러주세요."
            if (!startup) activity.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + activity.packageName)))
            return
        }
        val uri = FileProvider.getUriForFile(activity, activity.packageName + ".fileprovider", apk)
        activity.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    }
}
