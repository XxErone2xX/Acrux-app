package com.acrux.next

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File
import java.io.InputStream
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.Executors
import javax.net.ssl.HttpsURLConnection

internal object AlphaUpdates {
    private const val release = "https://github.com/XxErone2xX/Acrux-app/releases/download/alpha/Acrux-Alpha.apk"
    private const val limit = 160L * 1024 * 1024
    private val worker = Executors.newSingleThreadExecutor()
    @Volatile var status = ""
        private set
    @Volatile private var busy = false
    private var checked = false

    fun automatic(activity: Activity) = activity.getSharedPreferences("updates", 0).getBoolean("auto", true)

    fun configure(activity: Activity, enabled: Boolean) {
        activity.getSharedPreferences("updates", 0).edit().putBoolean("auto", enabled).apply()
    }

    @Synchronized fun check(activity: Activity, startup: Boolean) {
        if (busy || startup && (checked || !automatic(activity))) return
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
                        (!startup || automatic(activity) && !Native.active())) {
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
