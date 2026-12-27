package com.fc.rustpe.bridge

/**
 * JNI bridge ke `librustpe_core.so` (workspace `rust/`).
 * Method didaftarkan di `JNI_OnLoad` sehingga nama Java tidak harus
 * dicocokkan dengan symbol `Java_com_fc_rustpe_...`.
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

    val version: String get() = nativeVersion()
    val isReady: Boolean get() = nativeIsReady()
    val status: String get() = nativeStatus()

    fun init(filesDir: String): Boolean = nativeInit(filesDir)
}
