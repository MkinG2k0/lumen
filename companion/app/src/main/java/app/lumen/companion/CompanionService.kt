package app.lumen.companion

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.database.ContentObserver
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Binder
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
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
    private var wifiLock: WifiManager.WifiLock? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private var mediaObserver: ContentObserver? = null
    private var mediaDebounceHandler: Handler? = null
    private var mediaBumpRunnable: Runnable? = null

    @Volatile
    private var explicitlyStopped = false

    @Volatile
    var activePort: Int = HTTP_PORT
        private set

    var onStateChange: (() -> Unit)? = null

    @SuppressLint("WakelockTimeout")
    override fun onCreate() {
        super.onCreate()
        isServiceRunning = true
        activeInstance = this
        pairing = PairingStore(this)
        actions = DeviceActions(this)
        val telemetry = TelemetryProvider(this, actions)
        val media = MediaProvider(this)
        val outbox = OutboxStore.get(this)

        createNotificationChannels()
        startForeground(NOTIF_ID, buildNotification())
        CompanionKeepAliveWorker.schedule(this)

        runCatching {
            val wm = applicationContext.getSystemService(WifiManager::class.java)
            @Suppress("DEPRECATION")
            val lock = wm?.createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "lumen:companion-wifi")
            lock?.setReferenceCounted(false)
            lock?.acquire()
            wifiLock = lock
        }

        runCatching {
            val pm = applicationContext.getSystemService(PowerManager::class.java)
            val lock = pm?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lumen:companion-cpu")
            lock?.setReferenceCounted(false)
            lock?.acquire()
            wakeLock = lock
        }

        val b = LanBeacon(pairing, HTTP_PORT)
        b.start()
        beacon = b

        val srv = CompanionHttpServer(
            port = HTTP_PORT,
            pairing = pairing,
            telemetry = telemetry,
            media = media,
            actions = actions,
            outbox = outbox,
            onStateChanged = {
                refreshNotification()
                onStateChange?.invoke()
            },
            onPairedFromPc = {
                beacon?.clearQrPairing()
                refreshNotification()
            },
            onFileReceivedFromPc = { saved -> handleFileReceivedFromPc(saved) },
        )
        srv.start()
        server = srv

        registerWifiCallback()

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
            explicitlyStopped = true
            pairing.setServiceEnabled(false)
            CompanionKeepAliveWorker.cancel(this)
            stopSelf()
            return START_NOT_STICKY
        }
        explicitlyStopped = false
        pairing.setServiceEnabled(true)
        CompanionKeepAliveWorker.schedule(this)
        refreshNotification()
        beacon?.burstNow()
        return START_STICKY
    }

    fun startQrUdpFallback(code: String, targetHosts: List<String>) {
        beacon?.announceQrPairing(code, targetHosts)
    }

    fun clearQrUdpFallback() {
        beacon?.clearQrPairing()
    }

    fun notifyPairingChanged() {
        refreshNotification()
        beacon?.burstNow()
        onStateChange?.invoke()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        if (!explicitlyStopped && pairing.serviceEnabled()) {
            scheduleRestart(1200L)
        }
        super.onTaskRemoved(rootIntent)
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        if (!explicitlyStopped && pairing.serviceEnabled()) {
            scheduleRestart(2000L)
        }
        stopSelf()
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onDestroy() {
        val shouldRestart = !explicitlyStopped && pairing.serviceEnabled()
        isServiceRunning = false
        if (activeInstance === this) {
            activeInstance = null
        }
        unregisterWifiCallback()
        runCatching {
            if (wakeLock?.isHeld == true) {
                wakeLock?.release()
            }
        }
        wakeLock = null
        runCatching {
            if (wifiLock?.isHeld == true) {
                wifiLock?.release()
            }
        }
        wifiLock = null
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
        if (shouldRestart) {
            scheduleRestart(2000L)
        }
        super.onDestroy()
    }

    private fun registerWifiCallback() {
        runCatching {
            val cm = getSystemService(ConnectivityManager::class.java) ?: return
            val req = NetworkRequest.Builder()
                .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                .build()
            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    beacon?.burstNow()
                    refreshNotification()
                    onStateChange?.invoke()
                }

                override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) {
                    beacon?.burstNow()
                    refreshNotification()
                    onStateChange?.invoke()
                }

                override fun onLost(network: Network) {
                    refreshNotification()
                    onStateChange?.invoke()
                }
            }
            cm.registerNetworkCallback(req, cb)
            networkCallback = cb
        }
    }

    private fun unregisterWifiCallback() {
        val cb = networkCallback ?: return
        networkCallback = null
        runCatching {
            val cm = getSystemService(ConnectivityManager::class.java)
            cm?.unregisterNetworkCallback(cb)
        }
    }

    private fun scheduleRestart(delayMs: Long) {
        runCatching {
            val restartIntent = Intent(applicationContext, ServiceRestartReceiver::class.java)
            val pending = PendingIntent.getBroadcast(
                applicationContext,
                1002,
                restartIntent,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            val am = getSystemService(AlarmManager::class.java)
            am?.setAndAllowWhileIdle(
                AlarmManager.ELAPSED_REALTIME_WAKEUP,
                SystemClock.elapsedRealtime() + delayMs,
                pending,
            )
        }
    }

    private fun refreshNotification() {
        runCatching {
            val nm = getSystemService(NotificationManager::class.java)
            nm?.notify(NOTIF_ID, buildNotification())
        }
    }

    private fun createNotificationChannels() {
        val nm = getSystemService(NotificationManager::class.java)
        val serviceChannel = NotificationChannel(
            CHANNEL_ID,
            "Lumen Companion",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Постоянная связь с Lumen на ПК по локальной сети"
            setShowBadge(false)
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

        val ip = QrPairing.collectLocalIpv4s().firstOrNull()
        val hostPart = if (ip != null) "$ip:$HTTP_PORT" else "порт $HTTP_PORT"
        val title = if (pairing.isPaired()) {
            "Lumen · ${pairing.pairedHostLabel() ?: "ПК"}"
        } else {
            "Lumen Companion работает в фоне"
        }
        val text = if (pairing.isPaired()) {
            "Связь активна · $hostPart"
        } else {
            "Готов к подключению · $hostPart"
        }

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_lumen)
            .setContentTitle(title)
            .setContentText(text)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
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

        @Volatile
        var activeInstance: CompanionService? = null
            private set
    }
}
