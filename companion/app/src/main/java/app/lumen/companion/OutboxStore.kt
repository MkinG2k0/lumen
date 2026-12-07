package app.lumen.companion

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.UUID

class OutboxStore private constructor(private val context: Context) {

    data class OutboxItem(
        val id: String,
        val filename: String,
        val mimeType: String,
        val sizeBytes: Long,
        val createdAtMs: Long,
        val cacheFileName: String,
    )

    data class WaitResult(
        val items: List<OutboxItem>,
        val mediaVersion: Long,
    )

    private val lock = Object()
    private val outboxDir = File(context.cacheDir, "outbox").apply { mkdirs() }
    private val indexFile = File(outboxDir, "index.json")
    private val items = mutableListOf<OutboxItem>()
    private var mediaVersion: Long = 1L

    init {
        loadFromDisk()
    }

    fun enqueueFromUri(uri: Uri, mimeHint: String?): OutboxItem? {
        val resolver = context.contentResolver
        var displayName: String? = null
        var size = -1L
        runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val nameIdx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIdx >= 0) displayName = c.getString(nameIdx)
                    val sizeIdx = c.getColumnIndex(OpenableColumns.SIZE)
                    if (sizeIdx >= 0 && !c.isNull(sizeIdx)) size = c.getLong(sizeIdx)
                }
            }
        }

        val resolvedMime = resolver.getType(uri)
            ?.takeIf { it.isNotBlank() }
            ?: mimeHint?.takeIf { it.isNotBlank() && it != "*/*" }
            ?: "application/octet-stream"

        val fallbackExt = extensionFromMime(resolvedMime)
        val rawName = displayName?.takeIf { it.isNotBlank() }
            ?: uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() }
            ?: "lumen_${System.currentTimeMillis()}$fallbackExt"
        val safeName = ensureExtension(MediaProvider.sanitizeFilename(rawName), fallbackExt)

        val id = UUID.randomUUID().toString().replace("-", "").take(16)
        val cacheName = "$id.bin"
        val target = File(outboxDir, cacheName)

        val written = try {
            resolver.openInputStream(uri)?.use { input ->
                target.outputStream().use { output ->
                    val buf = ByteArray(32 * 1024)
                    var total = 0L
                    while (true) {
                        val read = input.read(buf)
                        if (read <= 0) break
                        output.write(buf, 0, read)
                        total += read
                    }
                    output.flush()
                    total
                }
            } ?: return null
        } catch (_: Throwable) {
            target.delete()
            return null
        }

        if (written <= 0L) {
            target.delete()
            return null
        }

        val entry = OutboxItem(
            id = id,
            filename = safeName,
            mimeType = resolvedMime,
            sizeBytes = if (written > 0L) written else size.coerceAtLeast(0L),
            createdAtMs = System.currentTimeMillis(),
            cacheFileName = cacheName,
        )

        synchronized(lock) {
            items += entry
            saveToDiskLocked()
            lock.notifyAll()
        }
        return entry
    }

    fun enqueueText(text: String): OutboxItem? {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return null
        val id = UUID.randomUUID().toString().replace("-", "").take(16)
        val cacheName = "$id.bin"
        val safeName = "Lumen_note_${System.currentTimeMillis()}.txt"
        val bytes = trimmed.toByteArray(Charsets.UTF_8)
        val target = File(outboxDir, cacheName)
        try {
            target.writeBytes(bytes)
        } catch (_: Throwable) {
            target.delete()
            return null
        }
        val entry = OutboxItem(
            id = id,
            filename = safeName,
            mimeType = "text/plain; charset=utf-8",
            sizeBytes = bytes.size.toLong(),
            createdAtMs = System.currentTimeMillis(),
            cacheFileName = cacheName,
        )
        synchronized(lock) {
            items += entry
            saveToDiskLocked()
            lock.notifyAll()
        }
        return entry
    }

    fun listPending(): List<OutboxItem> = synchronized(lock) { items.toList() }

    fun currentMediaVersion(): Long = synchronized(lock) { mediaVersion }

    fun bumpMediaVersion(): Long = synchronized(lock) {
        mediaVersion += 1L
        lock.notifyAll()
        mediaVersion
    }

    fun waitForPending(timeoutMs: Long, knownMediaVersion: Long? = null): WaitResult {
        val deadline = System.currentTimeMillis() + timeoutMs.coerceIn(500L, 25_000L)
        synchronized(lock) {
            while (items.isEmpty() && (knownMediaVersion == null || mediaVersion == knownMediaVersion)) {
                val left = deadline - System.currentTimeMillis()
                if (left <= 0L) break
                try {
                    lock.wait(left)
                } catch (_: InterruptedException) {
                    break
                }
            }
            return WaitResult(items.toList(), mediaVersion)
        }
    }

    fun openFile(id: String): Pair<OutboxItem, File>? = synchronized(lock) {
        val item = items.firstOrNull { it.id == id } ?: return null
        val file = File(outboxDir, item.cacheFileName)
        if (!file.isFile) return null
        item to file
    }

    fun ack(id: String): Boolean = synchronized(lock) {
        val idx = items.indexOfFirst { it.id == id }
        if (idx < 0) return false
        val removed = items.removeAt(idx)
        File(outboxDir, removed.cacheFileName).delete()
        saveToDiskLocked()
        lock.notifyAll()
        true
    }

    fun waitForAck(ids: Collection<String>, timeoutMs: Long): Boolean {
        if (ids.isEmpty()) return true
        val targetIds = ids.toSet()
        val deadline = System.currentTimeMillis() + timeoutMs.coerceIn(200L, 10_000L)
        synchronized(lock) {
            while (items.any { it.id in targetIds }) {
                val left = deadline - System.currentTimeMillis()
                if (left <= 0L) return false
                try {
                    lock.wait(left)
                } catch (_: InterruptedException) {
                    return false
                }
            }
            return true
        }
    }

    private fun loadFromDisk() {
        synchronized(lock) {
            items.clear()
            if (!indexFile.isFile) return
            val raw = runCatching { indexFile.readText(Charsets.UTF_8) }.getOrNull() ?: return
            val arr = runCatching { JSONArray(raw) }.getOrNull() ?: return
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                val cacheName = obj.optString("cacheFileName", "")
                if (cacheName.isBlank() || !File(outboxDir, cacheName).isFile) continue
                items += OutboxItem(
                    id = obj.optString("id", ""),
                    filename = obj.optString("filename", "file.bin"),
                    mimeType = obj.optString("mimeType", "application/octet-stream"),
                    sizeBytes = obj.optLong("sizeBytes", 0L),
                    createdAtMs = obj.optLong("createdAtMs", 0L),
                    cacheFileName = cacheName,
                )
            }
        }
    }

    private fun saveToDiskLocked() {
        val arr = JSONArray()
        for (item in items) {
            arr.put(
                JSONObject()
                    .put("id", item.id)
                    .put("filename", item.filename)
                    .put("mimeType", item.mimeType)
                    .put("sizeBytes", item.sizeBytes)
                    .put("createdAtMs", item.createdAtMs)
                    .put("cacheFileName", item.cacheFileName),
            )
        }
        runCatching { indexFile.writeText(arr.toString(), Charsets.UTF_8) }
    }

    companion object {
        @Volatile
        private var instance: OutboxStore? = null

        fun get(context: Context): OutboxStore {
            return instance ?: synchronized(this) {
                instance ?: OutboxStore(context.applicationContext).also { instance = it }
            }
        }

        private fun ensureExtension(name: String, fallbackExt: String): String {
            if (name.contains('.') || fallbackExt.isEmpty()) return name
            return "$name$fallbackExt"
        }

        private fun extensionFromMime(mime: String): String {
            val clean = mime.lowercase()
            return when {
                clean.startsWith("image/jpeg") -> ".jpg"
                clean.startsWith("image/png") -> ".png"
                clean.startsWith("image/webp") -> ".webp"
                clean.startsWith("video/mp4") -> ".mp4"
                clean.startsWith("video/x-matroska") -> ".mkv"
                clean.startsWith("audio/mpeg") -> ".mp3"
                clean.startsWith("application/pdf") -> ".pdf"
                clean.startsWith("text/plain") -> ".txt"
                clean.startsWith("application/zip") -> ".zip"
                else -> ""
            }
        }
    }
}
