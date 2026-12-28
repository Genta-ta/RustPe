package com.fc.rustpe.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.os.Binder
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import com.fc.rustpe.bridge.NativeCore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * M2: foreground service yang menjalankan jembatan socket loopback ke satu
 * sesi live Termux (`mirror`) dan tetap hidup saat Activity ditutup.
 * Tidak memakai proot, root, atau menyalin filesystem Termux.
 */
class SessionsService : Service() {
    private val binder = LocalBinder()
    private val channelId = "rustpe_sessions"
    private var mirrorStarted = false

    inner class LocalBinder : Binder() {
        fun getService(): SessionsService = this@SessionsService
    }

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(
            channelId,
            "RustPE Sessions",
            NotificationManager.IMPORTANCE_LOW,
        )
        channel.description = "Mirror sesi Termux RustPE"
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        startForeground(1, notification("Menyiapkan mirror Termux..."))
        Thread({ startMirror() }, "rustpe-mirror-start").start()
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        updateNotification()
        return START_STICKY
    }

    override fun onDestroy() {
        runCatching { NativeCore.mirrorStop() }
        for (s in runCatching { NativeCore.ptyList() }.getOrDefault(emptyList())) {
            runCatching { NativeCore.ptyClose(s.id) }
        }
        super.onDestroy()
    }

    private fun notification(text: String): Notification =
        NotificationCompat.Builder(this, channelId)
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle("RustPE")
            .setContentText(text)
            .setOngoing(true)
            .build()

    private fun updateNotification() {
        val text = runCatching { mirrorStatus() }.getOrNull()?.let { info ->
            if (info.connected) "Mirror Termux aktif (1 sesi)" else "Menunggu Termux · port ${info.port}"
        } ?: "Mirror Termux belum siap"
        getSystemService(NotificationManager::class.java).notify(1, notification(text))
    }

    @Synchronized
    fun startMirror(): NativeCore.MirrorInfo {
        if (mirrorStarted) return NativeCore.mirrorStatus()
        val info = NativeCore.mirrorStart()
        mirrorStarted = true
        Log.i(TAG, "mirror listener 127.0.0.1:${info.port} token=${info.token}")
        updateNotification()
        return info
    }

    fun mirrorStatus(): NativeCore.MirrorInfo =
        if (mirrorStarted) NativeCore.mirrorStatus() else startMirror()

    fun mirrorScript(): String = NativeCore.mirrorScript()

    fun mirrorRead(): String = NativeCore.mirrorRead()

    fun mirrorWrite(data: String): Int = NativeCore.mirrorWrite(data)

    fun mirrorResize(cols: Int, rows: Int): Boolean = NativeCore.mirrorResize(cols, rows)

    fun mirrorStop(): Boolean {
        val ok = NativeCore.mirrorStop()
        mirrorStarted = false
        updateNotification()
        return ok
    }

    // PTY fallback (/system/bin/sh) tetap tersedia untuk pengujian dan penggunaan lokal.
    fun createSession(cwd: String, cols: Int = 80, rows: Int = 24): NativeCore.PtySessionInfo {
        val result = arrayOf<NativeCore.PtySessionInfo?>(null)
        val failure = arrayOf<Throwable?>(null)
        val latch = CountDownLatch(1)
        Thread {
            try {
                result[0] = NativeCore.ptySpawn(cwd, cols, rows)
            } catch (t: Throwable) {
                failure[0] = t
            } finally {
                latch.countDown()
            }
        }.start()
        if (!latch.await(10, TimeUnit.SECONDS)) {
            throw IllegalStateException("PTY spawn timeout")
        }
        failure[0]?.let { throw it }
        return result[0] ?: throw IllegalStateException("PTY spawn gagal")
    }

    fun write(id: Int, data: String): Int = NativeCore.ptyWrite(id, data)

    fun read(id: Int): String = NativeCore.ptyRead(id)

    fun resize(id: Int, cols: Int, rows: Int): NativeCore.PtySessionInfo =
        NativeCore.ptyResize(id, cols, rows)

    fun status(id: Int): NativeCore.PtySessionInfo = NativeCore.ptyStatus(id)

    fun list(): List<NativeCore.PtySessionInfo> = NativeCore.ptyList()

    fun close(id: Int): NativeCore.PtySessionInfo = NativeCore.ptyClose(id)

    companion object {
        private const val TAG = "RustPE-Mirror"
    }
}
