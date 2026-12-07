package app.lumen.companion

import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.util.Size
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.FileInputStream
import java.io.InputStream

class MediaProvider(private val context: Context) {

    data class RawMediaMeta(
        val id: String,
        val kind: String,
        val filename: String,
        val takenAtSec: Long,
        val width: Int,
        val height: Int,
        val sizeBytes: Long,
        val durationSec: Int?,
    )

    data class OpenedOriginal(
        val uri: Uri,
        val mimeType: String,
        val filename: String,
        val sizeBytes: Long,
        val parcelFd: ParcelFileDescriptor?,
        val fallbackStream: InputStream?,
    ) : Closeable {
        override fun close() {
            runCatching { parcelFd?.close() }
            runCatching { fallbackStream?.close() }
        }
    }

    data class SavedUpload(
        val savedName: String,
        val uri: Uri,
        val mimeType: String,
    )

    fun listRecent(limit: Int): JSONArray {
        val clamped = if (limit <= 0) 5000 else limit.coerceIn(1, 5000)
        val items = mutableListOf<RawMediaMeta>()
        items += queryImages(clamped)
        items += queryVideos(clamped)
        items.sortByDescending { it.takenAtSec }

        val arr = JSONArray()
        for (item in items.take(clamped)) {
            val obj = JSONObject()
            obj.put("id", item.id)
            obj.put("kind", item.kind)
            obj.put("filename", item.filename)
            obj.put("takenAtMs", item.takenAtSec * 1000L)
            obj.put("width", item.width)
            obj.put("height", item.height)
            obj.put("sizeBytes", item.sizeBytes)
            if (item.durationSec != null) {
                obj.put("durationSec", item.durationSec)
            } else {
                obj.put("durationSec", JSONObject.NULL)
            }
            arr.put(obj)
        }
        return arr
    }

    private fun queryImages(limit: Int): List<RawMediaMeta> {
        val out = mutableListOf<RawMediaMeta>()
        val projection = arrayOf(
            MediaStore.Images.Media._ID,
            MediaStore.Images.Media.DISPLAY_NAME,
            MediaStore.Images.Media.DATE_ADDED,
            MediaStore.Images.Media.WIDTH,
            MediaStore.Images.Media.HEIGHT,
            MediaStore.Images.Media.SIZE,
            MediaStore.Images.Media.RELATIVE_PATH,
            MediaStore.Images.Media.BUCKET_DISPLAY_NAME,
        )
        val cursor = try {
            context.contentResolver.query(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                projection,
                "${MediaStore.MediaColumns.IS_PENDING} = 0",
                null,
                "${MediaStore.Images.Media.DATE_ADDED} DESC",
            )
        } catch (_: Throwable) {
            null
        } ?: return out

        cursor.use { c ->
            val idIdx = c.getColumnIndexOrThrow(MediaStore.Images.Media._ID)
            val nameIdx = c.getColumnIndexOrThrow(MediaStore.Images.Media.DISPLAY_NAME)
            val dateIdx = c.getColumnIndexOrThrow(MediaStore.Images.Media.DATE_ADDED)
            val wIdx = c.getColumnIndexOrThrow(MediaStore.Images.Media.WIDTH)
            val hIdx = c.getColumnIndexOrThrow(MediaStore.Images.Media.HEIGHT)
            val sizeIdx = c.getColumnIndexOrThrow(MediaStore.Images.Media.SIZE)
            val relIdx = c.getColumnIndex(MediaStore.Images.Media.RELATIVE_PATH)
            val bucketIdx = c.getColumnIndex(MediaStore.Images.Media.BUCKET_DISPLAY_NAME)

            while (c.moveToNext() && out.size < limit) {
                val id = c.getLong(idIdx)
                val name = c.getString(nameIdx) ?: "IMG_$id.jpg"
                val rel = if (relIdx >= 0) c.getString(relIdx) ?: "" else ""
                val bucket = if (bucketIdx >= 0) c.getString(bucketIdx) ?: "" else ""
                val isScreenshot =
                    rel.contains("screenshot", ignoreCase = true) ||
                        bucket.contains("screenshot", ignoreCase = true) ||
                        name.startsWith("Screenshot", ignoreCase = true)

                out += RawMediaMeta(
                    id = "img_$id",
                    kind = if (isScreenshot) "screenshot" else "photo",
                    filename = name,
                    takenAtSec = c.getLong(dateIdx),
                    width = c.getInt(wIdx),
                    height = c.getInt(hIdx),
                    sizeBytes = c.getLong(sizeIdx),
                    durationSec = null,
                )
            }
        }
        return out
    }

    private fun queryVideos(limit: Int): List<RawMediaMeta> {
        val out = mutableListOf<RawMediaMeta>()
        val projection = arrayOf(
            MediaStore.Video.Media._ID,
            MediaStore.Video.Media.DISPLAY_NAME,
            MediaStore.Video.Media.DATE_ADDED,
            MediaStore.Video.Media.WIDTH,
            MediaStore.Video.Media.HEIGHT,
            MediaStore.Video.Media.SIZE,
            MediaStore.Video.Media.DURATION,
        )
        val cursor = try {
            context.contentResolver.query(
                MediaStore.Video.Media.EXTERNAL_CONTENT_URI,
                projection,
                "${MediaStore.MediaColumns.IS_PENDING} = 0",
                null,
                "${MediaStore.Video.Media.DATE_ADDED} DESC",
            )
        } catch (_: Throwable) {
            null
        } ?: return out

        cursor.use { c ->
            val idIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media._ID)
            val nameIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media.DISPLAY_NAME)
            val dateIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media.DATE_ADDED)
            val wIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media.WIDTH)
            val hIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media.HEIGHT)
            val sizeIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media.SIZE)
            val durIdx = c.getColumnIndexOrThrow(MediaStore.Video.Media.DURATION)

            while (c.moveToNext() && out.size < limit) {
                val id = c.getLong(idIdx)
                val name = c.getString(nameIdx) ?: "VID_$id.mp4"
                val durMs = c.getLong(durIdx)
                out += RawMediaMeta(
                    id = "vid_$id",
                    kind = "video",
                    filename = name,
                    takenAtSec = c.getLong(dateIdx),
                    width = c.getInt(wIdx),
                    height = c.getInt(hIdx),
                    sizeBytes = c.getLong(sizeIdx),
                    durationSec = ((durMs / 1000L).toInt()).coerceAtLeast(1),
                )
            }
        }
        return out
    }

    fun loadThumbnailJpeg(mediaId: String, maxSize: Int): ByteArray? {
        val uri = resolveUri(mediaId) ?: return null
        val side = maxSize.coerceIn(96, 720)
        val bitmap: Bitmap = try {
            context.contentResolver.loadThumbnail(uri, Size(side, side), null)
        } catch (_: Throwable) {
            return null
        }
        return try {
            val baos = ByteArrayOutputStream()
            bitmap.compress(Bitmap.CompressFormat.JPEG, 82, baos)
            baos.toByteArray()
        } finally {
            bitmap.recycle()
        }
    }

    fun openOriginal(mediaId: String): OpenedOriginal? {
        val uri = resolveUri(mediaId) ?: return null
        val isVideo = mediaId.startsWith("vid_")
        val proj = if (isVideo) {
            arrayOf(MediaStore.Video.Media.DISPLAY_NAME, MediaStore.Video.Media.MIME_TYPE, MediaStore.Video.Media.SIZE)
        } else {
            arrayOf(MediaStore.Images.Media.DISPLAY_NAME, MediaStore.Images.Media.MIME_TYPE, MediaStore.Images.Media.SIZE)
        }

        var name = if (isVideo) "$mediaId.mp4" else "$mediaId.jpg"
        var mime = if (isVideo) "video/mp4" else "image/jpeg"
        var size = -1L

        context.contentResolver.query(uri, proj, null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                name = c.getString(0) ?: name
                mime = c.getString(1) ?: mime
                size = c.getLong(2)
            }
        }

        val parcelFd = runCatching { context.contentResolver.openFileDescriptor(uri, "r") }.getOrNull()
        val resolvedSize = if (size > 0L) size else (parcelFd?.statSize ?: -1L)
        if (parcelFd != null) {
            return OpenedOriginal(uri, mime, name, resolvedSize, parcelFd, null)
        }
        val stream = context.contentResolver.openInputStream(uri) ?: return null
        return OpenedOriginal(uri, mime, name, resolvedSize, null, stream)
    }

    fun saveUploadedFile(
        rawFilename: String,
        mimeType: String,
        input: InputStream,
        contentLength: Long,
    ): SavedUpload {
        val safeName = sanitizeFilename(rawFilename)
        val effectiveMime = mimeType.ifBlank { "application/octet-stream" }
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, safeName)
            put(MediaStore.Downloads.MIME_TYPE, effectiveMime)
            put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Lumen")
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        val resolver = context.contentResolver
        val itemUri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            ?: throw IllegalStateException("Не удалось создать файл в Download/Lumen")

        try {
            resolver.openOutputStream(itemUri)?.use { out ->
                val buf = ByteArray(16 * 1024)
                var remaining = contentLength
                while (remaining > 0) {
                    val toRead = minOf(buf.size.toLong(), remaining).toInt()
                    val read = input.read(buf, 0, toRead)
                    if (read <= 0) break
                    out.write(buf, 0, read)
                    remaining -= read
                }
                out.flush()
            } ?: throw IllegalStateException("Не удалось открыть поток записи")

            values.clear()
            values.put(MediaStore.Downloads.IS_PENDING, 0)
            resolver.update(itemUri, values, null, null)
            return SavedUpload(safeName, itemUri, effectiveMime)
        } catch (t: Throwable) {
            resolver.delete(itemUri, null, null)
            throw t
        }
    }

    private fun resolveUri(mediaId: String): Uri? {
        return when {
            mediaId.startsWith("img_") -> {
                val id = mediaId.removePrefix("img_").toLongOrNull() ?: return null
                ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id)
            }
            mediaId.startsWith("vid_") -> {
                val id = mediaId.removePrefix("vid_").toLongOrNull() ?: return null
                ContentUris.withAppendedId(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, id)
            }
            else -> null
        }
    }

    companion object {
        fun sanitizeFilename(raw: String): String {
            val base = raw.substringAfterLast('/').substringAfterLast('\\').trim()
            val cleaned = base.replace(Regex("[<>:\"/\\\\|?*\\x00-\\x1F]"), "_")
            return if (cleaned.isBlank() || cleaned == "." || cleaned == "..") {
                "lumen_${System.currentTimeMillis()}.bin"
            } else {
                cleaned
            }
        }
    }
}
