package app.lumen.companion

import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

class CompanionKeepAliveWorker(
    appContext: Context,
    params: WorkerParameters,
) : Worker(appContext, params) {

    override fun doWork(): Result {
        val pairing = PairingStore(applicationContext)
        if (!pairing.serviceEnabled()) {
            return Result.success()
        }
        if (!CompanionService.isServiceRunning) {
            runCatching {
                ContextCompat.startForegroundService(
                    applicationContext,
                    Intent(applicationContext, CompanionService::class.java),
                )
            }
        }
        return Result.success()
    }

    companion object {
        private const val WORK_NAME = "lumen_companion_keepalive"

        fun schedule(context: Context) {
            runCatching {
                val req = PeriodicWorkRequestBuilder<CompanionKeepAliveWorker>(
                    15L,
                    TimeUnit.MINUTES,
                ).build()
                WorkManager.getInstance(context.applicationContext).enqueueUniquePeriodicWork(
                    WORK_NAME,
                    ExistingPeriodicWorkPolicy.KEEP,
                    req,
                )
            }
        }

        fun cancel(context: Context) {
            runCatching {
                WorkManager.getInstance(context.applicationContext).cancelUniqueWork(WORK_NAME)
            }
        }
    }
}
