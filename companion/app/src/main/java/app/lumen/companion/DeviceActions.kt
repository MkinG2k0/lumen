package app.lumen.companion

import android.app.NotificationManager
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
        val uri = Uri.parse(rawUrl)
        val scheme = uri.scheme?.lowercase()
        if (scheme != "http" && scheme != "https") {
            throw IllegalArgumentException("Разрешены только http/https ссылки")
        }
        val intent = Intent(Intent.ACTION_VIEW, uri).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }
}
