package com.fc.rustpe

import android.os.Bundle
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import com.fc.rustpe.bridge.NativeCore

class MainActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val view = TextView(this).apply {
            text = "${NativeCore.version}\nready=${NativeCore.isReady}\n${NativeCore.status}"
            textSize = 16f
            setPadding(32, 32, 32, 32)
        }
        setContentView(view)
    }
}
