package com.fc.rustpe.service

import android.app.Service
import android.content.Intent
import android.os.IBinder

/**
 * Placeholder M0. Pada M2 service ini menjadi foreground service yang
 * menjalankan `proot`/rootfs dan meneruskan PTY ke `rustpe_terminal`.
 */
class SessionsService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        return START_NOT_STICKY
    }
}
