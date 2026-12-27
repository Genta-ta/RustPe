package com.fc.rustpe

import android.app.Application
import com.fc.rustpe.bridge.NativeCore

class RustPEApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        NativeCore.init(filesDir.absolutePath)
    }
}
