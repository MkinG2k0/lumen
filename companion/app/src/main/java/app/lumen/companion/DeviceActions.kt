package app.lumen.companion

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.core.app.NotificationCompat

class DeviceActions(private val context: Context) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val lock = Any()

    @Volatile
    private var finding = false
    private var player: MediaPlayer? = null
    private val autoStopRunnable = Runnable { stopFindPhone() }

    fun isFinding(): Boolean = finding

    fun setRinger(mode: String) {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
            ?: throw IllegalStateException("AudioManager недоступен")
        val target = when (mode) {
            "sound" -> AudioManager.RINGER_MODE_NORMAL
            "vibrate" -> AudioManager.RINGER_MODE_VIBRATE
            "silent" -> AudioManager.RINGER_MODE_SILENT
            else -> throw IllegalArgumentException("Неизвестный режим звонка: $mode")
        }
        try {
            am.ringerMode = target
        } catch (_: SecurityException) {
            throw IllegalStateException("Нужно разрешение «Не беспокоить» для смены режима звука")
        }
    }

    fun setDnd(enabled: Boolean) {
        val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            ?: throw IllegalStateException("NotificationManager недоступен")
        if (!nm.isNotificationPolicyAccessGranted) {
            throw IllegalStateException("Выдай доступ к режиму «Не беспокоить» в приложении Lumen Companion")
        }
        val filter = if (enabled) {
            NotificationManager.INTERRUPTION_FILTER_PRIORITY
        } else {
            NotificationManager.INTERRUPTION_FILTER_ALL
        }
        nm.setInterruptionFilter(filter)
    }

    fun startFindPhone() {
        synchronized(lock) {
            stopPlayerInternal()
            val alarmUri: Uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
                ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
                ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
                ?: throw IllegalStateException("Рингтон не найден")

            val mp = MediaPlayer()
            mp.setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_ALARM)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build(),
            )
            mp.setDataSource(context, alarmUri)
            mp.isLooping = true
            mp.prepare()
            mp.start()
            player = mp
            finding = true
            mainHandler.removeCallbacks(autoStopRunnable)
            mainHandler.postDelayed(autoStopRunnable, 60_000L)
        }
    }

    fun stopFindPhone() {
        synchronized(lock) {
            mainHandler.removeCallbacks(autoStopRunnable)
            stopPlayerInternal()
        }
    }

    private fun stopPlayerInternal() {
        finding = false
        val current = player
        player = null
        if (current != null) {
            try {
                if (current.isPlaying) current.stop()
            } catch (_: Throwable) {
            }
            try {
                current.release()
            } catch (_: Throwable) {
            }
        }
    }

    fun setClipboard(text: String) {
        mainHandler.post {
            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(ClipData.newPlainText("Lumen", text))
        }
    }

    fun openUrl(rawUrl: String) {
        val clean = rawUrl.trim()
        val uri = Uri.parse(clean)
        val scheme = uri.scheme?.lowercase()
        if (scheme != "http" && scheme != "https") {
            throw IllegalArgumentException("Разрешены только http/https ссылки")
        }
        // Ссылки панели Lumen всегда открываем внутри встроенного полноэкранного WebView
        if (uri.port == 18768) {
            openPanel(clean)
            return
        }
        val intent = Intent(Intent.ACTION_VIEW, uri).apply {
            addCategory(Intent.CATEGORY_BROWSABLE)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        try {
            context.startActivity(intent)
        } catch (_: Throwable) {
            openPanel(clean)
        }
    }

    @Suppress("DEPRECATION")
    private fun pulseScreenWakeLock() {
        runCatching {
            val pm = context.getSystemService(PowerManager::class.java) ?: return
            val wl = pm.newWakeLock(
                PowerManager.SCREEN_BRIGHT_WAKE_LOCK or
                    PowerManager.ACQUIRE_CAUSES_WAKEUP or
                    PowerManager.ON_AFTER_RELEASE,
                "lumen:panel-wake",
            )
            wl.acquire(10_000L)
        }
    }

    fun openPanel(rawUrl: String, wakeScreen: Boolean = true) {
        val clean = rawUrl.trim()
        if (!PanelWebActivity.isAllowedHttpUrl(clean)) {
            throw IllegalArgumentException("Разрешены только http/https ссылки панели")
        }
        PairingStore(context).setLastPanelUrl(clean)
        if (wakeScreen) {
            pulseScreenWakeLock()
        }
        if (PanelWebActivity.isVisibleNow && PanelWebActivity.wakeCurrent(clean)) {
            return
        }
        val intent = Intent(context, PanelWebActivity::class.java).apply {
            putExtra(PanelWebActivity.EXTRA_URL, clean)
            addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_SINGLE_TOP or
                    Intent.FLAG_ACTIVITY_CLEAR_TOP or
                    Intent.FLAG_ACTIVITY_REORDER_TO_FRONT,
            )
        }
        mainHandler.post {
            runCatching { context.startActivity(intent) }
        }
        postPanelLaunchNotification(intent, fullScreen = wakeScreen)
    }

    fun wakePanelIfUsb(rawUrl: String, usbOnly: Boolean): Boolean {
        val pairing = PairingStore(context)
        val usbNow = UsbPowerDetector.isUsbConnectedToPc(context)
        if (usbOnly) {
            if (!pairing.usbPowerSyncEnabled()) return false
            if (!usbNow) return false
        }
        if (usbNow) {
            pairing.setUsbDockedToPc(true)
        }
        val target = rawUrl.trim().ifBlank {
            pairing.lastPanelUrl().orEmpty().ifBlank {
                pairing.lastPcHost()?.let { "http://$it:18768/" }.orEmpty()
            }
        }
        if (target.isBlank() || !PanelWebActivity.isAllowedHttpUrl(target)) {
            return false
        }
        openPanel(target, wakeScreen = true)
        return true
    }

    fun sleepPanel(usbOnly: Boolean): Boolean {
        val pairing = PairingStore(context)
        val usbNow = UsbPowerDetector.isUsbConnectedToPc(context)
        if (usbOnly) {
            if (!pairing.usbPowerSyncEnabled()) return false
            if (!usbNow && !pairing.usbDockedToPc()) return false
        }
        val locked = UsbPowerDetector.lockScreenNow(context)
        PanelWebActivity.sleepCurrent(locked)
        runCatching {
            context.getSystemService(NotificationManager::class.java)?.cancel(PANEL_OPEN_NOTIF_ID)
        }
        return true
    }

    private fun postPanelLaunchNotification(panelIntent: Intent, fullScreen: Boolean = false) {
        runCatching {
            val nm = context.getSystemService(NotificationManager::class.java) ?: return
            val channelId = "lumen_panel_open"
            val ch = NotificationChannel(
                channelId,
                "Запуск экрана ПК",
                NotificationManager.IMPORTANCE_HIGH,
            )
            nm.createNotificationChannel(ch)
            val pi = PendingIntent.getActivity(
                context,
                PANEL_OPEN_NOTIF_ID,
                panelIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val builder = NotificationCompat.Builder(context, channelId)
                .setSmallIcon(R.drawable.ic_stat_lumen)
                .setContentTitle("Экран Lumen готов")
                .setContentText("Нажми, чтобы открыть второй экран ПК")
                .setCategory(NotificationCompat.CATEGORY_ALARM)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
                .setAutoCancel(true)
                .setContentIntent(pi)
            if (fullScreen) {
                builder.setFullScreenIntent(pi, true)
            }
            nm.notify(PANEL_OPEN_NOTIF_ID, builder.build())
        }
    }

    fun showPcNotification(
        title: String,
        body: String,
        source: String,
        tone: String,
        priority: Boolean,
    ) {
        runCatching {
            val nm = context.getSystemService(NotificationManager::class.java) ?: return
            val channelId = if (priority) "lumen_pc_notices_prio" else "lumen_pc_notices"
            val ch = NotificationChannel(
                channelId,
                if (priority) "Важные уведомления ПК" else "Уведомления Lumen с ПК",
                if (priority) NotificationManager.IMPORTANCE_HIGH else NotificationManager.IMPORTANCE_DEFAULT,
            )
            nm.createNotificationChannel(ch)

            val prefix = when (tone.lowercase()) {
                "error" -> "⚠ "
                "warning" -> "⚡ "
                "success" -> "✓ "
                else -> ""
            }
            val head = if (source.isNotBlank()) "$prefix$title · $source" else "$prefix$title"
            val openMain = PendingIntent.getActivity(
                context,
                5000 + (System.currentTimeMillis() % 1000).toInt(),
                Intent(context, MainActivity::class.java).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                },
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val builder = NotificationCompat.Builder(context, channelId)
                .setSmallIcon(R.drawable.ic_stat_lumen)
                .setContentTitle(head.ifBlank { "Lumen PC" })
                .setContentText(body.ifBlank { title })
                .setStyle(NotificationCompat.BigTextStyle().bigText(body.ifBlank { title }))
                .setPriority(if (priority) NotificationCompat.PRIORITY_HIGH else NotificationCompat.PRIORITY_DEFAULT)
                .setAutoCancel(true)
                .setContentIntent(openMain)
            val notifId = 5100 + ((System.currentTimeMillis() / 100) % 400).toInt()
            nm.notify(notifId, builder.build())
        }
    }

    companion object {
        const val PANEL_OPEN_NOTIF_ID = 4041
    }
}
