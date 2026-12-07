package app.lumen.companion

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.database.ContentObserver
import android.net.Uri
import android.os.Binder
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.MediaStore
import androidx.core.app.NotificationCompat
import java.util.concurrent.atomic.AtomicInteger

class CompanionService : Service() {
    inner class LocalBinder : Binder() {
        fun service(): CompanionService = this@CompanionService
    }

    private val binder = LocalBinder()
    private val transferNotifSeq = AtomicInteger(2000)
    lateinit var pairing: PairingStore
        private set
    private lateinit var actions: DeviceActions
    private var server: CompanionHttpServer? = null
    private var beacon: LanBeacon? = null
    private var mediaObserver: ContentObserver? = null
    private var mediaDebounceHandler: Handler? = null
    private var mediaBumpRunnable: Runnable? = null

    @Volatile
    var activePort: Int = HTTP_PORT
        private set

    var onStateChange: (() -> Unit)? = null

    override fun onCreate() {
        super.onCreate()
        isServiceRunning = true
        pairing = PairingStore(this)
        actions = DeviceActions(this)
        val telemetry = TelemetryProvider(this, actions)
        val media = MediaProvider(this)
        val outbox = OutboxStore.get(this)

        createNotificationChannels()
        startForeground(NOTIF_ID, buildNotification())

        val srv = CompanionHttpServer(
            port = HTTP_PORT,
            pairing = pairing,
            telemetry = telemetry,
            media = media,
            actions = actions,
            outbox = outbox,
            onStateChanged = { onStateChange?.invoke() },
            onFileReceivedFromPc = { saved -> handleFileReceivedFromPc(saved) },
        )
        srv.start()
        server = srv

        val b = LanBeacon(pairing, HTTP_PORT)
        b.start()
        beacon = b

        val handler = Handler(Looper.getMainLooper())
        val bumpTask = Runnable { outbox.bumpMediaVersion() }
        val observer = object : ContentObserver(handler) {
            override fun onChange(selfChange: Boolean, uri: Uri?) {
                handler.removeCallbacks(bumpTask)
                handler.postDelayed(bumpTask, 400L)
            }
        }
        mediaDebounceHandler = handler
        mediaBumpRunnable = bumpTask
        mediaObserver = observer
        runCatching {
            contentResolver.registerContentObserver(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                true,
                observer,
            )
            contentResolver.registerContentObserver(
                MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
                true,
                observer,
            )
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onDestroy() {
        isServiceRunning = false
        mediaObserver?.let { obs -> runCatching { contentResolver.unregisterContentObserver(obs) } }
        mediaObserver = null
        mediaBumpRunnable?.let { r -> mediaDebounceHandler?.removeCallbacks(r) }
        mediaBumpRunnable = null
        mediaDebounceHandler = null
        beacon?.stop()
        beacon = null
        server?.stop()
        server = null
        actions.stopFindPhone()
        onStateChange?.invoke()
        super.onDestroy()
    }

    private fun createNotificationChannels() {
        val nm = getSystemService(NotificationManager::class.java)
        val serviceChannel = NotificationChannel(
            CHANNEL_ID,
            "Lumen Companion",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Связь с Lumen на ПК по локальной сети"
        }
        val transferChannel = NotificationChannel(
            CHANNEL_TRANSFERS,
            "Передача файлов",
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = "Уведомления о файлах, полученных с ПК"
        }
        nm?.createNotificationChannel(serviceChannel)
        nm?.createNotificationChannel(transferChannel)
    }

    private fun handleFileReceivedFromPc(saved: MediaProvider.SavedUpload) {
        val viewIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(saved.uri, saved.mimeType.ifBlank { "*/*" })
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        val openPending = PendingIntent.getActivity(
            this,
            transferNotifSeq.incrementAndGet(),
            Intent.createChooser(viewIntent, saved.savedName).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        val nm = getSystemService(NotificationManager::class.java)
        val notif = NotificationCompat.Builder(this, CHANNEL_TRANSFERS)
            .setSmallIcon(R.drawable.ic_stat_lumen)
            .setContentTitle("Получено с ПК")
            .setContentText(saved.savedName)
            .setAutoCancel(true)
            .setContentIntent(openPending)
            .build()
        runCatching {
            nm?.notify(transferNotifSeq.incrementAndGet(), notif)
        }

        if (pairing.autoOpenReceived()) {
            runCatching { startActivity(viewIntent) }
        }
    }

    private fun buildNotification(): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            1,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val stopIntent = PendingIntent.getService(
            this,
            2,
            Intent(this, CompanionService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_lumen)
            .setContentTitle("Lumen Companion активен")
            .setContentText("Порт $HTTP_PORT · ожидает запросы от ПК")
            .setOngoing(true)
            .setContentIntent(openIntent)
            .addAction(0, "Остановить", stopIntent)
            .build()
    }

    companion object {
        const val HTTP_PORT = 18765
        const val CHANNEL_ID = "lumen_companion_service"
        const val CHANNEL_TRANSFERS = "lumen_companion_transfers"
        const val NOTIF_ID = 1001
        const val ACTION_STOP = "app.lumen.companion.STOP"

        @Volatile
        var isServiceRunning = false
            private set
    }
}
