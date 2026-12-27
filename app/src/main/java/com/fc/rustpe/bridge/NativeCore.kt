package com.fc.rustpe.bridge

import org.json.JSONArray
import org.json.JSONObject

/**
 * JNI bridge ke `librustpe_core.so` (workspace `rust/`).
 * Method didaftarkan di `JNI_OnLoad` sehingga nama Java tidak harus
 * dicocokkan dengan symbol `Java_com_fc_rustpe_...`.
 *
 * Semua method M1 mengembalikan envelope JSON:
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

    data class FsEntry(val path: String, val isDir: Boolean, val size: Long) {
        val name: String get() = path.substringAfterLast('/').ifEmpty { path }
    }

    data class HighlightSpan(val start: Int, val end: Int, val kind: String)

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
}
