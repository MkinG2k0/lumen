package app.lumen.companion

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat

class ServiceRestartReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        val pairing = PairingStore(context)
        if (!pairing.serviceEnabled() || CompanionService.isServiceRunning) {
            return
        }
        runCatching {
            ContextCompat.startForegroundService(
                context,
                Intent(context, CompanionService::class.java),
            )
        }
    }
}
