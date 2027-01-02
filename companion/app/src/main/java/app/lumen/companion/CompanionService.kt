package app.lumen.companion

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.database.ContentObserver
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Binder
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.provider.MediaStore
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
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
    private lateinit var audioBridge: PhoneAudioBridge
    private lateinit var cameraStreamer: PhoneCameraStreamer
    private var server: CompanionHttpServer? = null
    private var beacon: LanBeacon? = null
    private var wifiLock: WifiManager.WifiLock? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private var usbPowerReceiver: BroadcastReceiver? = null
    private var powerSyncThread: Thread? = null
    private val powerSyncLock = Object()
    @Volatile
    private var powerSyncRunning = false
    @Volatile
    private var pcSeenOnline = false
    @Volatile
    private var sleptForCurrentOffline = false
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
        audioBridge = PhoneAudioBridge(this)
        cameraStreamer = PhoneCameraStreamer(this)
        val telemetry = TelemetryProvider(this, actions)
        val media = MediaProvider(this)
        val outbox = OutboxStore.get(this)

        createNotificationChannels()
        startForegroundSafe()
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

        val b = LanBeacon(this, pairing, HTTP_PORT)
        b.start()
        beacon = b

        val srv = CompanionHttpServer(
            port = HTTP_PORT,
            pairing = pairing,
            telemetry = telemetry,
            media = media,
            actions = actions,
            audioBridge = audioBridge,
            cameraStreamer = cameraStreamer,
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
        registerUsbPowerReceiver()
        startPowerSyncMonitor()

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
        wakePowerSyncMonitor()
        onStateChange?.invoke()
    }

    fun notePcPowerSleep() {
        sleptForCurrentOffline = true
        pcSeenOnline = false
        wakePowerSyncMonitor()
    }

    fun notePcPanelWoken() {
        sleptForCurrentOffline = false
        pcSeenOnline = true
        if (UsbPowerDetector.isUsbConnectedToPc(this)) {
            pairing.setUsbDockedToPc(true)
        }
        wakePowerSyncMonitor()
    }

    private fun registerUsbPowerReceiver() {
        if (usbPowerReceiver != null) return
        val rx = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                val usbNow = UsbPowerDetector.isUsbConnectedToPc(this@CompanionService)
                if (usbNow) {
                    pairing.setUsbDockedToPc(true)
                }
                beacon?.burstNow()
                wakePowerSyncMonitor()
                onStateChange?.invoke()
            }
        }
        usbPowerReceiver = rx
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_POWER_CONNECTED)
            addAction(Intent.ACTION_POWER_DISCONNECTED)
            addAction("android.hardware.usb.action.USB_STATE")
        }
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(rx, filter, Context.RECEIVER_EXPORTED)
            } else {
                registerReceiver(rx, filter)
            }
        }
    }

    private fun unregisterUsbPowerReceiver() {
        val rx = usbPowerReceiver ?: return
        usbPowerReceiver = null
        runCatching { unregisterReceiver(rx) }
    }

    private fun wakePowerSyncMonitor() {
        synchronized(powerSyncLock) {
            powerSyncLock.notifyAll()
        }
    }

    private fun startPowerSyncMonitor() {
        if (powerSyncRunning) return
        powerSyncRunning = true
        powerSyncThread = Thread({
            var initialized = false
            var offlineStrikes = 0
            var unpluggedOnlineStrikes = 0

            while (powerSyncRunning) {
                var waitMs = 4000L
                try {
                    if (!pairing.isPaired() || !pairing.usbPowerSyncEnabled()) {
                        offlineStrikes = 0
                        unpluggedOnlineStrikes = 0
                        waitMs = 5000L
                    } else {
                        val usbNow = UsbPowerDetector.isUsbConnectedToPc(this)
                        if (usbNow) {
                            pairing.setUsbDockedToPc(true)
                            unpluggedOnlineStrikes = 0
                        }
                        val docked = pairing.usbDockedToPc()
                        if (!usbNow && !docked) {
                            pcSeenOnline = false
                            sleptForCurrentOffline = false
                            offlineStrikes = 0
                            unpluggedOnlineStrikes = 0
                            initialized = false
                            waitMs = 4500L
                        } else {
                            val pcHost = resolvePcHost()
                            if (pcHost.isNullOrBlank()) {
                                waitMs = 4000L
                            } else {
                                val online = probePcPanelOnline(pcHost)
                                if (online) {
                                    offlineStrikes = 0
                                    if (!usbNow && docked) {
                                        unpluggedOnlineStrikes++
                                        if (unpluggedOnlineStrikes >= 2) {
                                            pairing.setUsbDockedToPc(false)
                                            sleptForCurrentOffline = false
                                        }
                                        waitMs = 2000L
                                    } else {
                                        unpluggedOnlineStrikes = 0
                                        if (usbNow && (sleptForCurrentOffline || (initialized && !pcSeenOnline))) {
                                            sleptForCurrentOffline = false
                                            actions.wakePanelIfUsb("", usbOnly = true)
                                        }
                                        pcSeenOnline = true
                                        initialized = true
                                        waitMs = 4000L
                                    }
                                } else {
                                    unpluggedOnlineStrikes = 0
                                    offlineStrikes++
                                    if ((pcSeenOnline || PanelWebActivity.isVisibleNow) &&
                                        offlineStrikes >= 2 &&
                                        !sleptForCurrentOffline
                                    ) {
                                        sleptForCurrentOffline = true
                                        pcSeenOnline = false
                                        initialized = true
                                        actions.sleepPanel(usbOnly = true)
                                        waitMs = 3500L
                                    } else if (!initialized && offlineStrikes >= 2) {
                                        pcSeenOnline = false
                                        initialized = true
                                        waitMs = 3500L
                                    } else {
                                        waitMs = if (offlineStrikes == 1) 1800L else 3500L
                                    }
                                }
                            }
                        }
                    }
                } catch (_: Throwable) {
                    waitMs = 4000L
                }

                synchronized(powerSyncLock) {
                    if (!powerSyncRunning) return@Thread
                    try {
                        powerSyncLock.wait(waitMs)
                    } catch (_: InterruptedException) {
                        return@Thread
                    }
                }
            }
        }, "lumen-pc-power-sync").apply {
            isDaemon = true
            start()
        }
    }

    private fun stopPowerSyncMonitor() {
        powerSyncRunning = false
        wakePowerSyncMonitor()
        powerSyncThread?.interrupt()
        powerSyncThread = null
    }

    private fun resolvePcHost(): String? {
        pairing.lastPanelUrl()?.let { raw ->
            val host = runCatching { Uri.parse(raw).host }.getOrNull()?.trim()
            if (!host.isNullOrBlank() && host != "127.0.0.1") {
                return host
            }
        }
        return pairing.lastPcHost()?.trim()?.takeIf { it.isNotBlank() && it != "127.0.0.1" }
    }

    private fun probePcPanelOnline(host: String): Boolean {
        val port = pairing.lastPanelUrl()?.let { raw ->
            runCatching { Uri.parse(raw).port }.getOrNull()?.takeIf { it > 0 }
        } ?: 18768
        return runCatching {
            val url = java.net.URL("http://$host:$port/api/ping")
            val conn = (url.openConnection() as java.net.HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 1500
                readTimeout = 1500
                useCaches = false
            }
            try {
                conn.responseCode in 200..299
            } finally {
                conn.disconnect()
            }
        }.getOrDefault(false)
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

    private fun startForegroundSafe() {
        val notif = buildNotification()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            var types = ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
            if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED
            ) {
                types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
            }
            if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED
            ) {
                types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            }
            runCatching { startForeground(NOTIF_ID, notif, types) }
                .onFailure {
                    startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
                }
        } else {
            startForeground(NOTIF_ID, notif)
        }
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onDestroy() {
        val shouldRestart = !explicitlyStopped && pairing.serviceEnabled()
        isServiceRunning = false
        if (activeInstance === this) {
            activeInstance = null
        }
        runCatching { audioBridge.stopAll() }
        runCatching { cameraStreamer.stop() }
        stopPowerSyncMonitor()
        unregisterUsbPowerReceiver()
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
        val isApk = saved.mimeType.equals("application/vnd.android.package-archive", ignoreCase = true) ||
            saved.savedName.endsWith(".apk", ignoreCase = true)
        val viewIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(
                saved.uri,
                if (isApk) "application/vnd.android.package-archive" else saved.mimeType.ifBlank { "*/*" },
            )
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        val launchIntent = if (isApk) {
            viewIntent
        } else {
            Intent.createChooser(viewIntent, saved.savedName).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
        }
        val openPending = PendingIntent.getActivity(
            this,
            transferNotifSeq.incrementAndGet(),
            launchIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        val nm = getSystemService(NotificationManager::class.java)
        val notif = NotificationCompat.Builder(this, CHANNEL_TRANSFERS)
            .setSmallIcon(R.drawable.ic_stat_lumen)
            .setContentTitle(if (isApk) "Обновление Lumen Companion" else "Получено с ПК")
            .setContentText(if (isApk) "Нажми, чтобы установить ${saved.savedName}" else saved.savedName)
            .setPriority(if (isApk) NotificationCompat.PRIORITY_HIGH else NotificationCompat.PRIORITY_DEFAULT)
            .setAutoCancel(true)
            .setContentIntent(openPending)
            .build()
        runCatching {
            nm?.notify(transferNotifSeq.incrementAndGet(), notif)
        }

        if (isApk || pairing.autoOpenReceived()) {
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
