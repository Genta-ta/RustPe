package com.fc.rustpe.service

import android.util.Log
import com.fc.rustpe.bridge.NativeCore
import java.io.BufferedInputStream
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Instalasi otomatis rootfs Ubuntu arm64 sekali saja saat pertama kali app dipakai.
 * Arsip diunduh dari URL yang dipin, diverifikasi ukuran + SHA-256 oleh Rust,
 * lalu diekstraksi secara atomik ke `filesDir/distros/rootfs`.
 * Kegagalan tidak mematikan service: terminal tetap memakai `/system/bin/sh`.
 */
class RootfsInstaller {
    enum class Status { IDLE, DOWNLOADING, VERIFYING, EXTRACTING, READY, FAILED }

    data class State(val status: Status, val progress: Int = 0, val message: String = "")

    @Volatile
    var state: State = State(Status.IDLE)
        private set

    @Volatile
    var listener: ((State) -> Unit)? = null

    private val running = AtomicBoolean(false)

    private fun publish(next: State) {
        state = next
        listener?.invoke(next)
    }

    /** Dipanggil dari `SessionsService.onCreate`; tidak memblokir main thread. */
    fun ensureInstalled() {
        if (running.get()) return
        val info = runCatching { NativeCore.rootfsInstallInfo() }.getOrNull()
        if (info?.installed == true) {
            publish(State(Status.READY, 100, "Ubuntu rootfs siap"))
            return
        }
        if (!running.compareAndSet(false, true)) return
        Thread({ install(info) }, "rustpe-rootfs-install").start()
    }

    fun retry() {
        if (running.get()) return
        publish(State(Status.IDLE))
        ensureInstalled()
    }

    private fun install(cachedInfo: NativeCore.RootfsInstallInfo?) {
        try {
            val info = cachedInfo ?: NativeCore.rootfsInstallInfo()
            if (info.installed) {
                publish(State(Status.READY, 100, "Ubuntu rootfs siap"))
                return
            }
            val archive = File(info.archive)
            val part = File(info.archive + ".part")
            archive.parentFile?.mkdirs()
            part.delete()
            publish(State(Status.DOWNLOADING, 0, "Mengunduh Ubuntu rootfs..."))
            download(info.url, info.size, part)
            publish(State(Status.VERIFYING, 100, "Memverifikasi SHA-256..."))
            if (!NativeCore.rootfsVerify(part.absolutePath)) {
                throw IllegalStateException("verifikasi SHA-256 gagal")
            }
            if (archive.exists() && !archive.delete()) {
                throw IllegalStateException("gagal mengganti arsip lama")
            }
            if (!part.renameTo(archive)) {
                throw IllegalStateException("gagal memindahkan arsip terverifikasi")
            }
            publish(State(Status.EXTRACTING, 100, "Memasang Ubuntu rootfs..."))
            val status = NativeCore.rootfsInstall(archive.absolutePath)
            archive.delete()
            if (!status.rootfsReady) {
                throw IllegalStateException("ekstraksi rootfs tidak menghasilkan /etc/passwd")
            }
            publish(State(Status.READY, 100, "Ubuntu rootfs siap"))
            Log.i(TAG, "rootfs Ubuntu berhasil dipasang di ${info.rootfs}")
        } catch (e: Exception) {
            Log.e(TAG, "instalasi rootfs gagal", e)
            publish(State(Status.FAILED, 0, e.message ?: "gagal memasang rootfs"))
        } finally {
            running.set(false)
        }
    }

    private fun download(urlString: String, expectedBytes: Long, target: File) {
        val conn = URL(urlString).openConnection() as HttpURLConnection
        conn.instanceFollowRedirects = true
        conn.connectTimeout = 15_000
        conn.readTimeout = 30_000
        conn.setRequestProperty("User-Agent", "RustPE/0.1")
        try {
            if (conn.responseCode != HttpURLConnection.HTTP_OK) {
                throw IllegalStateException("HTTP ${conn.responseCode} saat mengunduh rootfs")
            }
            val len = conn.contentLengthLong
            if (len > 0 && len != expectedBytes) {
                throw IllegalStateException("ukuran unduhan $len tidak cocok dengan $expectedBytes")
            }
            var downloaded = 0L
            var lastBucket = -1
            BufferedInputStream(conn.inputStream, 64 * 1024).use { input ->
                FileOutputStream(target).use { output ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        output.write(buf, 0, n)
                        downloaded += n
                        if (expectedBytes > 0) {
                            val pct = (downloaded * 100 / expectedBytes).toInt().coerceIn(0, 99)
                            val bucket = pct / 5
                            if (bucket != lastBucket) {
                                lastBucket = bucket
                                publish(State(Status.DOWNLOADING, pct, "Mengunduh Ubuntu rootfs $pct%"))
                            }
                        }
                    }
                }
            }
            if (expectedBytes > 0 && downloaded != expectedBytes) {
                target.delete()
                throw IllegalStateException("unduhan terpotong: $downloaded / $expectedBytes byte")
            }
        } finally {
            conn.disconnect()
        }
    }

    companion object {
        private const val TAG = "RustPE-Rootfs"
    }
}
