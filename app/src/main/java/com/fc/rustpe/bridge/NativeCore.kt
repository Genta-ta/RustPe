package com.fc.rustpe.bridge

import org.json.JSONArray
import org.json.JSONObject

/**
 * JNI bridge ke `librustpe_core.so` (workspace `rust/`).
 * Method didaftarkan di `JNI_OnLoad` sehingga nama Java tidak harus
 * dicocokkan dengan symbol `Java_com_fc_rustpe_...`.
 *
 * Semua method kompleks mengembalikan envelope JSON:
 * `{"ok":true,"data":...}` atau `{"ok":false,"error":"..."}`.
 */
object NativeCore {
    init {
        System.loadLibrary("rustpe_core")
    }

    external fun nativeVersion(): String
    external fun nativeInit(filesDir: String): Boolean
    external fun nativeIsReady(): Boolean
    external fun nativeStatus(): String
    external fun nativeShutdown()

    external fun nativeListDir(path: String): String
    external fun nativeReadText(path: String): String
    external fun nativeWriteText(path: String, content: String): String
    external fun nativeMkdir(path: String): String
    external fun nativeHighlight(path: String, text: String): String
    external fun nativeLanguageName(path: String): String

    // M2: PTY + proot/rootfs
    external fun nativePtySpawn(cwd: String, cols: Int, rows: Int): String
    external fun nativePtyWrite(id: Int, data: String): String
    external fun nativePtyRead(id: Int): String
    external fun nativePtyResize(id: Int, cols: Int, rows: Int): String
    external fun nativePtyClose(id: Int): String
    external fun nativePtyStatus(id: Int): String
    external fun nativePtyList(): String
    external fun nativeRootfsStatus(): String
    external fun nativeRootfsInstallInfo(): String
    external fun nativeRootfsVerify(archive: String): String
    external fun nativeRootfsInstall(archive: String): String

    data class FsEntry(val path: String, val isDir: Boolean, val size: Long) {
        val name: String get() = path.substringAfterLast('/').ifEmpty { path }
    }

    data class HighlightSpan(val start: Int, val end: Int, val kind: String)

    data class PtySessionInfo(
        val id: Int,
        val pid: Int,
        val shell: String,
        val cwd: String,
        val cols: Int,
        val rows: Int,
        val running: Boolean,
        val exitCode: Int?,
        val rootfs: Boolean,
        val bytesRead: Long,
    )

    data class RootfsStatus(
        val rootfs: String,
        val rootfsReady: Boolean,
        val proot: String,
        val prootReady: Boolean,
        val useProot: Boolean,
        val fallbackShell: String,
    )

    data class RootfsInstallInfo(
        val url: String,
        val sha256: String,
        val size: Long,
        val archive: String,
        val rootfs: String,
        val installed: Boolean,
    )

    class CoreException(message: String) : RuntimeException(message)

    val version: String get() = nativeVersion()
    val isReady: Boolean get() = nativeIsReady()
    val status: String get() = nativeStatus()

    fun init(filesDir: String): Boolean = nativeInit(filesDir)

    private fun unwrap(json: String): Any {
        val obj = JSONObject(json)
        if (!obj.optBoolean("ok")) {
            throw CoreException(obj.optString("error", "error Rust tidak diketahui"))
        }
        return obj.get("data")
    }

    private fun ptyInfo(value: Any): PtySessionInfo {
        val o = value as JSONObject
        val code = if (o.isNull("exit_code")) null else o.getInt("exit_code")
        return PtySessionInfo(
            id = o.getInt("id"),
            pid = o.getInt("pid"),
            shell = o.getString("shell"),
            cwd = o.getString("cwd"),
            cols = o.getInt("cols"),
            rows = o.getInt("rows"),
            running = o.getBoolean("running"),
            exitCode = code,
            rootfs = o.getBoolean("rootfs"),
            bytesRead = o.getLong("bytes_read"),
        )
    }

    fun listDir(path: String): List<FsEntry> {
        val arr = unwrap(nativeListDir(path)) as JSONArray
        return (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            FsEntry(
                path = o.getString("path"),
                isDir = o.getBoolean("is_dir"),
                size = o.getLong("size"),
            )
        }
    }

    fun readText(path: String): String = unwrap(nativeReadText(path)) as String

    fun writeText(path: String, content: String): Int {
        val obj = unwrap(nativeWriteText(path, content)) as JSONObject
        return obj.getInt("written")
    }

    fun mkdir(path: String): String = (unwrap(nativeMkdir(path)) as JSONObject).getString("created")

    fun highlight(path: String, text: String): List<HighlightSpan> {
        val arr = unwrap(nativeHighlight(path, text)) as JSONArray
        return (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            HighlightSpan(
                start = o.getInt("start"),
                end = o.getInt("end"),
                kind = o.getString("kind"),
            )
        }
    }

    fun languageName(path: String): String = nativeLanguageName(path)

    fun ptySpawn(cwd: String, cols: Int = 80, rows: Int = 24): PtySessionInfo =
        ptyInfo(unwrap(nativePtySpawn(cwd, cols, rows)))

    fun ptyWrite(id: Int, data: String): Int =
        (unwrap(nativePtyWrite(id, data)) as JSONObject).getInt("written")

    fun ptyRead(id: Int): String =
        (unwrap(nativePtyRead(id)) as JSONObject).getString("output")

    fun ptyResize(id: Int, cols: Int, rows: Int): PtySessionInfo =
        ptyInfo(unwrap(nativePtyResize(id, cols, rows)))

    fun ptyClose(id: Int): PtySessionInfo = ptyInfo(unwrap(nativePtyClose(id)))

    fun ptyStatus(id: Int): PtySessionInfo = ptyInfo(unwrap(nativePtyStatus(id)))

    fun ptyList(): List<PtySessionInfo> {
        val arr = unwrap(nativePtyList()) as JSONArray
        return (0 until arr.length()).map { i -> ptyInfo(arr.getJSONObject(i)) }
    }

    fun rootfsStatus(): RootfsStatus {
        val o = unwrap(nativeRootfsStatus()) as JSONObject
        return RootfsStatus(
            rootfs = o.getString("rootfs"),
            rootfsReady = o.getBoolean("rootfs_ready"),
            proot = o.getString("proot"),
            prootReady = o.getBoolean("proot_ready"),
            useProot = o.getBoolean("use_proot"),
            fallbackShell = o.getString("fallback_shell"),
        )
    }

    fun rootfsInstallInfo(): RootfsInstallInfo {
        val o = unwrap(nativeRootfsInstallInfo()) as JSONObject
        return RootfsInstallInfo(
            url = o.getString("url"),
            sha256 = o.getString("sha256"),
            size = o.getLong("size"),
            archive = o.getString("archive"),
            rootfs = o.getString("rootfs"),
            installed = o.getBoolean("installed"),
        )
    }

    fun rootfsVerify(archive: String): Boolean =
        (unwrap(nativeRootfsVerify(archive)) as JSONObject).getBoolean("verified")

    fun rootfsInstall(archive: String): RootfsStatus {
        val o = unwrap(nativeRootfsInstall(archive)) as JSONObject
        return RootfsStatus(
            rootfs = o.getString("rootfs"),
            rootfsReady = o.getBoolean("rootfs_ready"),
            proot = o.getString("proot"),
            prootReady = o.getBoolean("proot_ready"),
            useProot = o.getBoolean("use_proot"),
            fallbackShell = o.getString("fallback_shell"),
        )
    }
}
