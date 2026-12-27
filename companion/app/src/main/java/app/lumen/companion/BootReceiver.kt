package app.lumen.companion

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent?) {
        val action = intent?.action ?: return
        val allowed = action == Intent.ACTION_BOOT_COMPLETED ||
            action == Intent.ACTION_LOCKED_BOOT_COMPLETED ||
            action == Intent.ACTION_MY_PACKAGE_REPLACED ||
            action == "android.intent.action.QUICKBOOT_POWERON" ||
            action == "com.htc.intent.action.QUICKBOOT_POWERON"
        if (!allowed) {
            return
        }
        val pairing = PairingStore(context)
        if (!pairing.serviceEnabled()) {
            return
        }
        CompanionKeepAliveWorker.schedule(context)
        runCatching {
            ContextCompat.startForegroundService(
                context,
                Intent(context, CompanionService::class.java),
            )
        }
    }
}
