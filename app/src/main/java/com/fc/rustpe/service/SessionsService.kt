package com.fc.rustpe.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.os.Binder
import android.os.IBinder
import androidx.core.app.NotificationCompat
import com.fc.rustpe.bridge.NativeCore
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * M2: foreground service yang menyiapkan aset `proot`, menjalankan session
 * PTY di `librustpe_core.so`, dan tetap hidup saat Activity ditutup.
 */
class SessionsService : Service() {
    private val binder = LocalBinder()
    private val channelId = "rustpe_sessions"
    private var ready = false
    val rootfsInstaller = RootfsInstaller()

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
        channel.description = "Terminal sessions RustPE"
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        startForeground(1, notification())
        prepareAssets()
        rootfsInstaller.listener = { state -> updateNotification(state.message) }
        rootfsInstaller.ensureInstalled()
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        updateNotification()
        return START_STICKY
    }

    override fun onDestroy() {
        for (s in runCatching { NativeCore.ptyList() }.getOrDefault(emptyList())) {
            runCatching { NativeCore.ptyClose(s.id) }
        }
        super.onDestroy()
    }

    private fun notification(text: String = "Terminal session aktif"): Notification =
        NotificationCompat.Builder(this, channelId)
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle("RustPE")
            .setContentText(text)
            .setOngoing(true)
            .build()

    private fun updateNotification(text: String? = null) {
        val msg = text ?: when (rootfsInstaller.state.status) {
            RootfsInstaller.Status.READY -> "Ubuntu rootfs siap"
            RootfsInstaller.Status.DOWNLOADING,
            RootfsInstaller.Status.VERIFYING,
            RootfsInstaller.Status.EXTRACTING -> rootfsInstaller.state.message
            RootfsInstaller.Status.FAILED -> "rootfs gagal, memakai Android shell"
            else -> "Terminal session aktif"
        }
        getSystemService(NotificationManager::class.java).notify(1, notification(msg))
    }

    /** Salin `proot` + `libtalloc.so.2` dari APK ke `filesDir/usr` sekali saja. */
    private fun prepareAssets() {
        if (ready) return
        val bin = File(filesDir, "usr/bin")
        val lib = File(filesDir, "usr/lib")
        bin.mkdirs()
        lib.mkdirs()
        copyAssetIfNeeded("terminal/root/proot", File(bin, "proot"), executable = true)
        copyAssetIfNeeded("terminal/root/libtalloc.so.2", File(lib, "libtalloc.so.2"), executable = false)
        ready = true
    }

    private fun copyAssetIfNeeded(asset: String, target: File, executable: Boolean) {
        if (target.isFile && target.length() > 0) {
            if (executable) target.setExecutable(true)
            return
        }
        assets.open(asset).use { input ->
            FileOutputStream(target).use { output ->
                input.copyTo(output)
            }
        }
        if (executable) target.setExecutable(true)
    }

    fun rootfsStatus(): NativeCore.RootfsStatus = NativeCore.rootfsStatus()

    fun installState(): RootfsInstaller.State = rootfsInstaller.state

    fun retryRootfsInstall() = rootfsInstaller.retry()

    fun createSession(cwd: String, cols: Int = 80, rows: Int = 24): NativeCore.PtySessionInfo {
        prepareAssets()
        // fork/exec dijalankan di thread khusus agar tidak memblokir main thread.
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
        val info = result[0] ?: throw IllegalStateException("PTY spawn gagal")
        updateNotification()
        return info
    }

    fun write(id: Int, data: String): Int = NativeCore.ptyWrite(id, data)

    fun read(id: Int): String = NativeCore.ptyRead(id)

    fun resize(id: Int, cols: Int, rows: Int): NativeCore.PtySessionInfo =
        NativeCore.ptyResize(id, cols, rows)

    fun status(id: Int): NativeCore.PtySessionInfo = NativeCore.ptyStatus(id)

    fun list(): List<NativeCore.PtySessionInfo> = NativeCore.ptyList()

    fun close(id: Int): NativeCore.PtySessionInfo {
        val info = NativeCore.ptyClose(id)
        updateNotification()
        return info
    }
}
