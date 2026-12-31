package com.acrux.next

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.util.DisplayMetrics
import android.util.Log
import android.view.Display

class CaptureService : Service() {
    private lateinit var worker: HandlerThread
    private lateinit var handler: Handler
    private val lock = Any()
    private var projection: MediaProjection? = null
    private var display: VirtualDisplay? = null
    private var reader: ImageReader? = null
    private var closing = false
    private var width = 0
    private var height = 0
    private var mode = CaptureMode.READY
    @Volatile private var requested = CaptureMode.READY
    private var previousFrame = 0L
    @Volatile private var guideUnavailable = false

    private val resizeListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit
        override fun onDisplayChanged(id: Int) {
            if (id != Display.DEFAULT_DISPLAY) return
            val metrics = metrics()
            updateDisplay(metrics.widthPixels, metrics.heightPixels)
        }
    }

    private val projectionCallback = object : MediaProjection.Callback() {
        override fun onStop() {
            stopSelf()
        }

        override fun onCapturedContentResize(width: Int, height: Int) {
            updateDisplay(width, height)
        }
    }

    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (intent?.action == STOP_MACRO) {
            if (projection == null) {
                stopSelf()
            } else {
                Native.control(0)
                TapService.current?.routes?.stop()
                Quiet.off(this)
                refresh()
                TapService.refresh()
            }
            return START_NOT_STICKY
        }
        if (projection != null) return START_NOT_STICKY
        val token = if (Build.VERSION.SDK_INT >= 33) {
            intent?.getParcelableExtra("projection", Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra<Intent>("projection")
        }
        if (token == null) {
            stopSelf()
            return START_NOT_STICKY
        }

        try {
            val nm = getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Acrux 화면 캡처", NotificationManager.IMPORTANCE_LOW))
            val notification = notification(CaptureMode.READY)
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
            } else {
                startForeground(1, notification)
            }

            worker = HandlerThread("acrux-capture").also { it.start() }
            handler = Handler(worker.looper)
            val active = getSystemService(MediaProjectionManager::class.java)
                .getMediaProjection(RESULT_OK, token) ?: error("No screen capture permission")
            synchronized(lock) {
                projection = active
                active.registerCallback(projectionCallback, handler)
                val metrics = metrics()
                width = metrics.widthPixels
                height = metrics.heightPixels
                // Reuse this one projection and display across idle periods and rotations.
                display = checkNotNull(active.createVirtualDisplay(
                    "Acrux", width, height, metrics.densityDpi,
                    DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, null, null, handler,
                ))
                Native.capture(true)
                instance = this
                refresh()
                TapService.refresh()
            }
            if (Build.VERSION.SDK_INT < 34) {
                getSystemService(DisplayManager::class.java).registerDisplayListener(resizeListener, handler)
            }
        } catch (error: RuntimeException) {
            Log.e("Acrux", "Could not start screen capture", error)
            stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun notification(mode: CaptureMode): Notification {
        fun action(label: String, value: String): Notification.Action {
            val pending = PendingIntent.getService(
                this, 0, Intent(this, CaptureService::class.java).setAction(value), PendingIntent.FLAG_IMMUTABLE,
            )
            return Notification.Action.Builder(null, LogService.tr(this, label), pending).build()
        }
        val open = Intent(this, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.mipmap.ic_launcher)
            .setContentTitle("Acrux")
            .setContentText(LogService.tr(this, mode.message))
            .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setOnlyAlertOnce(true)
            .setOngoing(true)
        if (mode.running) builder.addAction(action("매크로 정지", STOP_MACRO))
        return builder.addAction(action("캡처 종료", STOP)).build()
    }

    @Suppress("DEPRECATION")
    private fun metrics(): DisplayMetrics = DisplayMetrics().also {
        getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(it)
    }

    private fun output(width: Int, height: Int): ImageReader =
        ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 2).also { output ->
            output.setOnImageAvailableListener({ source ->
                synchronized(lock) {
                    if (closing || source !== reader) return@synchronized
                    try {
                        read(source)
                    } catch (error: RuntimeException) {
                        if (mode != CaptureMode.GUIDE) throw error
                        Log.w("Acrux", "Route sampling unavailable", error)
                        guideUnavailable = true
                        refresh()
                    }
                }
            }, handler)
        }

    // Runs on the capture handler. Drop the RGBA buffers as soon as they are
    // unnecessary, without invalidating the user's MediaProjection consent.
    private fun updateDisplay(width: Int = this.width, height: Int = this.height) = synchronized(lock) {
        val virtualDisplay = display ?: return@synchronized
        if (closing || width < 1 || height < 1) return@synchronized
        val next = requested
        val resized = width != this.width || height != this.height
        try {
            if (resized) {
                virtualDisplay.resize(width, height, metrics().densityDpi)
                this.width = width
                this.height = height
            }
            if (next.frames != (reader != null) || (resized && next.frames)) {
                val previous = reader
                reader = if (next.frames) output(width, height) else null
                try {
                    virtualDisplay.surface = reader?.surface
                    previousFrame = 0L
                } finally {
                    previous?.close()
                }
            }
            if (mode != next) {
                mode = next
                getSystemService(NotificationManager::class.java).notify(1, notification(next))
            }
        } catch (error: RuntimeException) {
            Log.e("Acrux", "Could not update capture", error)
            if (next == CaptureMode.GUIDE) {
                guideUnavailable = true
                refresh()
            } else stopSelf()
        }
    }

    private fun read(source: ImageReader) {
        source.acquireLatestImage()?.use { image ->
            val tapper = TapService.current
            if (tapper != null && tapper.gameVisible && tapper.stickRequested()) {
                tapper.locateStick(image)
                return
            }
            if (Native.routeOnly()) {
                tapper?.scheduleRoute()
                // Route input is driven by the gesture worker, never by these frames.
                if (mode == CaptureMode.GUIDE && tapper?.gameVisible == true &&
                    (previousFrame == 0L || image.timestamp - previousFrame >= 150_000_000L)) {
                    val id = Native.routeVisualId(image.timestamp)
                    if (id != 0L) {
                        previousFrame = image.timestamp
                        val plane = image.planes[0]
                        Native.frame(plane.buffer, image.width, image.height, plane.rowStride,
                            plane.pixelStride, tapper.debugVisible(), id, image.timestamp)
                    }
                }
                return
            }
            val interval = Native.frameIntervalMs()
            if (interval == 0) return
            if (tapper?.gameVisible != true) {
                Native.noTarget()
                return
            }
            if (tapper.gesturePending) return
            // A display can produce more frames than the reel loop consumes.
            if (image.timestamp > previousFrame && image.timestamp - previousFrame < interval * 1_000_000L) return
            previousFrame = image.timestamp
            val plane = image.planes[0]
            val tap = Native.frame(plane.buffer, image.width, image.height, plane.rowStride, plane.pixelStride, tapper.debugVisible(), 0L, 0L)
            if (tap != null) tapper.input(tap)
            if (Native.routeOnly()) { tapper.scheduleRoute(); refresh() }
        }
    }

    override fun onDestroy() {
        if (instance === this) instance = null
        synchronized(lock) {
            closing = true
            Native.capture(false)
            display?.release()
            display = null
            reader?.close()
            reader = null
            projection?.unregisterCallback(projectionCallback)
            projection?.stop()
            projection = null
        }
        if (Build.VERSION.SDK_INT < 34) {
            getSystemService(DisplayManager::class.java).unregisterDisplayListener(resizeListener)
        }
        if (::worker.isInitialized) worker.quitSafely()
        TapService.refresh()
        super.onDestroy()
    }

    companion object {
        private const val RESULT_OK = -1
        private const val CHANNEL = "acrux-capture"
        private const val STOP = "com.acrux.next.STOP_CAPTURE"
        private const val STOP_MACRO = "com.acrux.next.STOP_MACRO"
        @Volatile private var instance: CaptureService? = null

        fun refresh(running: Boolean? = null) {
            val service = instance ?: return
            val tapper = TapService.current
            val active = running ?: Native.active()
            val route = active && Native.routeOnly()
            val next = CaptureMode.select(tapper?.gameVisible == true, active, tapper?.waitingForStick() == true,
                route, route && !service.guideUnavailable && Native.routeVisualId(0L) != 0L)
            if (service.requested == next) return
            service.requested = next
            service.handler.post { service.updateDisplay() }
        }
    }
}
