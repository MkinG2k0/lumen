package app.lumen.companion

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        val action = intent?.action ?: return
        if (action != Intent.ACTION_BOOT_COMPLETED && action != Intent.ACTION_MY_PACKAGE_REPLACED) {
            return
        }
        val pairing = PairingStore(context)
        if (!pairing.serviceEnabled()) {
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
