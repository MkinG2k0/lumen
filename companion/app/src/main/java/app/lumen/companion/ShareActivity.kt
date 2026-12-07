package app.lumen.companion

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat

class ShareActivity : AppCompatActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val svcIntent = Intent(this, CompanionService::class.java)
        runCatching { ContextCompat.startForegroundService(this, svcIntent) }

        val pairing = PairingStore(this)
        val incoming = intent
        if (incoming == null) {
            finish()
            return
        }

        val uris = extractUris(incoming)
        val sharedText = incoming.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        val mimeHint = incoming.type

        if (uris.isEmpty() && sharedText.isEmpty()) {
            Toast.makeText(this, "Не удалось получить файл для отправки", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        Thread({
            val outbox = OutboxStore.get(this)
            val queued = mutableListOf<OutboxStore.OutboxItem>()

            for (uri in uris) {
                outbox.enqueueFromUri(uri, mimeHint)?.let { queued += it }
            }
            if (queued.isEmpty() && sharedText.isNotEmpty()) {
                outbox.enqueueText(sharedText)?.let { queued += it }
            }

            if (queued.isEmpty()) {
                runOnUiThread {
                    Toast.makeText(this, "Не удалось подготовить данные для ПК", Toast.LENGTH_SHORT).show()
                    finish()
                }
                return@Thread
            }

            val paired = pairing.isPaired()
            val delivered = if (paired) {
                outbox.waitForAck(queued.map { it.id }, 4_000L)
            } else {
                false
            }

            val message = when {
                !paired -> "Сначала свяжи телефон с Lumen на ПК"
                delivered && queued.size == 1 -> "Отправлено на ПК: ${queued.first().filename}"
                delivered -> "Отправлено на ПК (${queued.size})"
                queued.size == 1 -> "В очереди на отправку на ПК: ${queued.first().filename}"
                else -> "В очереди на отправку на ПК (${queued.size})"
            }

            runOnUiThread {
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                finish()
            }
        }, "lumen-share-enqueue").start()
    }

    private fun extractUris(incoming: Intent): List<Uri> {
        val result = mutableListOf<Uri>()
        when (incoming.action) {
            Intent.ACTION_SEND -> {
                val single = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    incoming.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    incoming.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                if (single != null) result += single
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    incoming.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    incoming.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                if (list != null) result += list
            }
        }
        return result
    }
}
