package app.lumen.companion

import android.os.Build
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.FileInputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URLDecoder
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

class CompanionHttpServer(
    private val port: Int,
    private val pairing: PairingStore,
    private val telemetry: TelemetryProvider,
    private val media: MediaProvider,
    private val actions: DeviceActions,
    private val audioBridge: PhoneAudioBridge,
    private val cameraStreamer: PhoneCameraStreamer,
    private val outbox: OutboxStore,
    private val onStateChanged: () -> Unit,
    private val onPairedFromPc: () -> Unit = {},
    private val onFileReceivedFromPc: (MediaProvider.SavedUpload) -> Unit,
) {
    @Volatile
    private var running = false
    private var serverSocket: ServerSocket? = null
    private var acceptThread: Thread? = null
    private var pool: ExecutorService? = null

    fun start() {
        if (running) return
        running = true
        val exec = Executors.newFixedThreadPool(16)
        pool = exec

        acceptThread = Thread({
            while (running) {
                try {
                    val ss = ServerSocket().apply {
                        reuseAddress = true
                        bind(InetSocketAddress(port))
                    }
                    serverSocket = ss
                    while (running && !ss.isClosed) {
                        val client = ss.accept()
                        exec.execute { handleClient(client) }
                    }
                } catch (_: Throwable) {
                    if (!running) break
                    runCatching { serverSocket?.close() }
                    serverSocket = null
                    try {
                        Thread.sleep(1000L)
                    } catch (_: InterruptedException) {
                        break
                    }
                }
            }
        }, "lumen-http-accept").apply {
            isDaemon = true
            start()
        }
    }

    fun stop() {
        running = false
        try {
            serverSocket?.close()
        } catch (_: Throwable) {
        }
        serverSocket = null
        acceptThread?.interrupt()
        acceptThread = null
        pool?.shutdownNow()
        pool = null
    }

    private fun handleClient(socket: Socket) {
        socket.use { sock ->
            sock.soTimeout = 30_000
            val input = BufferedInputStream(sock.getInputStream(), 16 * 1024)
            val output = sock.getOutputStream()

            val requestLine = readAsciiLine(input) ?: return
            val parts = requestLine.split(' ')
            if (parts.size < 2) {
                writeJson(output, 400, """{"error":"Bad request"}""")
                return
            }
            val method = parts[0].uppercase()
            val rawTarget = parts[1]

            val headers = HashMap<String, String>()
            while (true) {
                val line = readAsciiLine(input) ?: return
                if (line.isEmpty()) break
                val colon = line.indexOf(':')
                if (colon > 0) {
                    headers[line.substring(0, colon).trim().lowercase()] =
                        line.substring(colon + 1).trim()
                }
            }

            val parsed = parseTarget(rawTarget)
            val path = parsed.path
            val query = parsed.query
            val contentLength = headers["content-length"]?.toLongOrNull() ?: 0L

            if (method == "GET" && path == "/api/ping") {
                val json = JSONObject()
                    .put("app", "lumen-companion")
                    .put("deviceName", Build.MODEL ?: "Android")
                    .put("paired", pairing.isPaired())
                writeJson(output, 200, json.toString())
                return
            }

            if (method == "POST" && path == "/api/pair") {
                val body = readFixedBodyString(input, contentLength, 8 * 1024)
                val req = try {
                    JSONObject(body)
                } catch (_: Throwable) {
                    writeJson(output, 400, """{"error":"Некорректный JSON"}""")
                    return
                }
                val code = req.optString("code", "")
                val hostLabel = req.optString("pcName", "Lumen PC")
                if (!pairing.verifyPairCode(code)) {
                    writeJson(output, 403, """{"error":"Неверный код сопряжения"}""")
                    return
                }
                val token = pairing.completePairing(hostLabel)
                onPairedFromPc()
                onStateChanged()
                val res = JSONObject()
                    .put("token", token)
                    .put("deviceName", Build.MODEL ?: "Android")
                writeJson(output, 200, res.toString())
                return
            }

            if (!pairing.isAuthorized(headers["authorization"])) {
                writeJson(output, 401, """{"error":"Требуется авторизация Lumen"}""")
                return
            }

            sock.inetAddress?.hostAddress?.let { remoteIp ->
                val cleanIp = remoteIp.removePrefix("::ffff:")
                if (cleanIp.isNotBlank() && !cleanIp.contains(':')) {
                    pairing.setLastPcHost(cleanIp)
                }
            }

            try {
                routeAuthenticated(sock, method, path, query, headers, contentLength, input, output)
            } catch (t: Throwable) {
                val err = JSONObject().put("error", t.message ?: "Ошибка сервера")
                runCatching { writeJson(output, 500, err.toString()) }
            }
        }
    }

    private fun routeAuthenticated(
        sock: Socket,
        method: String,
        path: String,
        query: Map<String, String>,
        headers: Map<String, String>,
        contentLength: Long,
        input: InputStream,
        output: OutputStream,
    ) {
        if (method == "GET" && path == "/api/status") {
            writeJson(output, 200, telemetry.buildStatusJson().toString())
            return
        }

        if (method == "GET" && path == "/api/media") {
            val limit = query["limit"]?.toIntOrNull() ?: 0
            val res = JSONObject().put("items", media.listRecent(limit))
            writeJson(output, 200, res.toString())
            return
        }

        if (method == "GET" && path.startsWith("/api/media/") && path.endsWith("/thumb")) {
            val id = path.removePrefix("/api/media/").removeSuffix("/thumb").trim('/')
            val w = query["w"]?.toIntOrNull() ?: 360
            val jpeg = media.loadThumbnailJpeg(id, w)
            if (jpeg == null) {
                writeJson(output, 404, """{"error":"Миниатюра не найдена"}""")
                return
            }
            writeBytes(output, 200, "image/jpeg", jpeg)
            return
        }

        if ((method == "GET" || method == "HEAD") && path.startsWith("/api/media/") && path.endsWith("/file")) {
            val id = path.removePrefix("/api/media/").removeSuffix("/file").trim('/')
            val opened = media.openOriginal(id)
            if (opened == null) {
                writeJson(output, 404, """{"error":"Файл не найден"}""")
                return
            }
            opened.use { orig ->
                val total = orig.sizeBytes
                val byteRange = parseByteRange(headers["range"], total)
                val isPartial = byteRange != null && total > 0L
                val start = byteRange?.first ?: 0L
                val end = byteRange?.last ?: (total - 1L)
                val lenToSend = if (total > 0L) (end - start + 1L) else -1L

                val header = buildString {
                    if (isPartial) {
                        append("HTTP/1.1 206 Partial Content\r\n")
                        append("Content-Range: bytes $start-$end/$total\r\n")
                    } else {
                        append("HTTP/1.1 200 OK\r\n")
                    }
                    append("Content-Type: ${orig.mimeType}\r\n")
                    append("Accept-Ranges: bytes\r\n")
                    if (lenToSend >= 0L) {
                        append("Content-Length: $lenToSend\r\n")
                    }
                    append("Connection: close\r\n\r\n")
                }
                output.write(header.toByteArray(Charsets.US_ASCII))
                if (method == "HEAD") {
                    output.flush()
                    return
                }
                if (orig.parcelFd != null) {
                    FileInputStream(orig.parcelFd.fileDescriptor).use { fis ->
                        if (start > 0L) {
                            fis.channel.position(start)
                        }
                        streamFixed(fis, output, if (lenToSend >= 0L) lenToSend else Long.MAX_VALUE)
                    }
                } else if (orig.fallbackStream != null) {
                    if (start > 0L) {
                        var toSkip = start
                        val skipBuf = ByteArray(16 * 1024)
                        while (toSkip > 0L) {
                            val r = orig.fallbackStream.read(skipBuf, 0, minOf(skipBuf.size.toLong(), toSkip).toInt())
                            if (r <= 0) break
                            toSkip -= r
                        }
                    }
                    streamFixed(orig.fallbackStream, output, if (lenToSend >= 0L) lenToSend else Long.MAX_VALUE)
                }
                output.flush()
            }
            return
        }

        if (method == "GET" && (path == "/api/outbox" || path == "/api/outbox/wait")) {
            val result = if (path.endsWith("/wait")) {
                sock.soTimeout = 35_000
                val timeoutSec = query["timeout"]?.toLongOrNull() ?: 20L
                val knownMedia = query["mediaVersion"]?.toLongOrNull()
                outbox.waitForPending(timeoutSec * 1000L, knownMedia)
            } else {
                OutboxStore.WaitResult(outbox.listPending(), outbox.currentMediaVersion())
            }
            val arr = JSONArray()
            for (item in result.items) {
                arr.put(
                    JSONObject()
                        .put("id", item.id)
                        .put("filename", item.filename)
                        .put("mimeType", item.mimeType)
                        .put("sizeBytes", item.sizeBytes),
                )
            }
            writeJson(
                output,
                200,
                JSONObject()
                    .put("items", arr)
                    .put("mediaVersion", result.mediaVersion)
                    .toString(),
            )
            return
        }

        if (method == "GET" && path.startsWith("/api/outbox/") && path.endsWith("/file")) {
            val id = path.removePrefix("/api/outbox/").removeSuffix("/file").trim('/')
            val found = outbox.openFile(id)
            if (found == null) {
                writeJson(output, 404, """{"error":"Файл очереди не найден"}""")
                return
            }
            val (item, file) = found
            val header = buildString {
                append("HTTP/1.1 200 OK\r\n")
                append("Content-Type: ${item.mimeType}\r\n")
                append("Content-Length: ${file.length()}\r\n")
                append("Connection: close\r\n\r\n")
            }
            output.write(header.toByteArray(Charsets.US_ASCII))
            file.inputStream().use { fis ->
                streamFixed(fis, output, file.length())
            }
            output.flush()
            return
        }

        if (method == "POST" && path.startsWith("/api/outbox/") && path.endsWith("/ack")) {
            val id = path.removePrefix("/api/outbox/").removeSuffix("/ack").trim('/')
            outbox.ack(id)
            writeJson(output, 200, """{"ok":true}""")
            return
        }

        if (method == "POST" && path == "/api/notify") {
            val body = readFixedBodyString(input, contentLength, 32 * 1024)
            val req = JSONObject(body)
            actions.showPcNotification(
                title = req.optString("title", ""),
                body = req.optString("body", ""),
                source = req.optString("source", ""),
                tone = req.optString("tone", "info"),
                priority = req.optBoolean("priority", false),
            )
            writeJson(output, 200, """{"ok":true}""")
            return
        }

        if (method == "GET" && path == "/api/av/mic") {
            val rate = query["rate"]?.toIntOrNull() ?: 48000
            audioBridge.streamMic(sock, output, rate)
            return
        }

        if (method == "POST" && path == "/api/av/speaker") {
            val rate = query["rate"]?.toIntOrNull() ?: 48000
            val ch = query["ch"]?.toIntOrNull() ?: 2
            audioBridge.playSpeakerStream(sock, input, output, rate, ch)
            return
        }

        if (method == "GET" && path == "/api/av/camera.mjpeg") {
            val lens = query["lens"] ?: "back"
            val w = query["w"]?.toIntOrNull() ?: 640
            val h = query["h"]?.toIntOrNull() ?: 480
            val q = query["q"]?.toIntOrNull() ?: 70
            val fps = query["fps"]?.toIntOrNull() ?: 15
            val torch = query["torch"] == "1" || query["torch"] == "true"
            cameraStreamer.streamMjpeg(sock, output, lens, w, h, q, fps, torch)
            return
        }

        if (method == "POST" && path == "/api/av/stop") {
            val target = query["target"] ?: "all"
            when (target) {
                "mic" -> audioBridge.stopMic()
                "speaker" -> audioBridge.stopSpeaker()
                "camera" -> cameraStreamer.stop()
                else -> {
                    audioBridge.stopAll()
                    cameraStreamer.stop()
                }
            }
            writeJson(output, 200, """{"ok":true}""")
            return
        }

        if (method == "POST" && path == "/api/action") {
            val body = readFixedBodyString(input, contentLength, 64 * 1024)
            val req = JSONObject(body)
            val action = req.optString("action", "")
            val value = req.optString("value", "")
            when (action) {
                "ringer" -> actions.setRinger(value)
                "dnd" -> actions.setDnd(value == "true" || value == "1")
                "find_start" -> actions.startFindPhone()
                "find_stop" -> actions.stopFindPhone()
                "clipboard" -> actions.setClipboard(value)
                "open_url" -> actions.openUrl(value)
                "open_panel" -> {
                    actions.openPanel(value, wakeScreen = true)
                    CompanionService.activeInstance?.notePcPanelWoken()
                }
                "wake_panel" -> {
                    val usbOnly = req.optBoolean("usbOnly", false) || value.startsWith("usb:")
                    val cleanUrl = value.removePrefix("usb:")
                    if (actions.wakePanelIfUsb(cleanUrl, usbOnly)) {
                        CompanionService.activeInstance?.notePcPanelWoken()
                    }
                }
                "panel_sleep" -> {
                    val usbOnly = req.optBoolean("usbOnly", false) || value == "usb_only"
                    if (actions.sleepPanel(usbOnly)) {
                        CompanionService.activeInstance?.notePcPowerSleep()
                    }
                }
                else -> {
                    writeJson(output, 400, """{"error":"Неизвестное действие"}""")
                    return
                }
            }
            onStateChanged()
            writeJson(output, 200, telemetry.buildStatusJson().toString())
            return
        }

        if (method == "POST" && path == "/api/upload") {
            if (contentLength <= 0 || contentLength > 512L * 1024 * 1024) {
                writeJson(output, 400, """{"error":"Некорректный размер файла"}""")
                return
            }
            val rawName = query["name"] ?: "file_${System.currentTimeMillis()}.bin"
            val mime = query["mime"] ?: "application/octet-stream"
            val saved = media.saveUploadedFile(rawName, mime, input, contentLength)
            onFileReceivedFromPc(saved)
            val res = JSONObject()
                .put("savedName", saved.savedName)
                .put("folder", "Download/Lumen")
            writeJson(output, 200, res.toString())
            return
        }

        writeJson(output, 404, """{"error":"Маршрут не найден"}""")
    }

    private fun streamFixed(input: InputStream, output: OutputStream, maxBytes: Long) {
        val buf = ByteArray(64 * 1024)
        var remaining = maxBytes
        while (remaining > 0L) {
            val toRead = minOf(buf.size.toLong(), remaining).toInt()
            val read = input.read(buf, 0, toRead)
            if (read <= 0) break
            output.write(buf, 0, read)
            remaining -= read
        }
    }

    private fun readAsciiLine(input: InputStream): String? {
        val sb = StringBuilder()
        var prev = -1
        while (true) {
            val b = input.read()
            if (b == -1) return if (sb.isEmpty()) null else sb.toString()
            if (b == '\n'.code) {
                if (prev == '\r'.code && sb.isNotEmpty()) {
                    sb.setLength(sb.length - 1)
                }
                return sb.toString()
            }
            sb.append(b.toChar())
            prev = b
            if (sb.length > 8192) return sb.toString()
        }
    }

    private fun readFixedBodyString(input: InputStream, length: Long, maxBytes: Int): String {
        if (length <= 0) return ""
        val cap = minOf(length, maxBytes.toLong()).toInt()
        val buf = ByteArray(cap)
        var offset = 0
        while (offset < cap) {
            val read = input.read(buf, offset, cap - offset)
            if (read <= 0) break
            offset += read
        }
        return String(buf, 0, offset, Charsets.UTF_8)
    }

    private fun writeJson(output: OutputStream, status: Int, json: String) {
        writeBytes(output, status, "application/json; charset=utf-8", json.toByteArray(Charsets.UTF_8))
    }

    private fun writeBytes(output: OutputStream, status: Int, contentType: String, bytes: ByteArray) {
        val reason = when (status) {
            200 -> "OK"
            400 -> "Bad Request"
            401 -> "Unauthorized"
            403 -> "Forbidden"
            404 -> "Not Found"
            else -> "Internal Server Error"
        }
        val header = buildString {
            append("HTTP/1.1 $status $reason\r\n")
            append("Content-Type: $contentType\r\n")
            append("Content-Length: ${bytes.size}\r\n")
            append("Connection: close\r\n\r\n")
        }
        output.write(header.toByteArray(Charsets.US_ASCII))
        output.write(bytes)
        output.flush()
    }

    data class ParsedTarget(val path: String, val query: Map<String, String>)

    companion object {
        fun parseByteRange(rangeHeader: String?, totalSize: Long): LongRange? {
            if (rangeHeader.isNullOrBlank() || totalSize <= 0L) return null
            val spec = rangeHeader.trim()
            if (!spec.startsWith("bytes=", ignoreCase = true)) return null
            val firstPart = spec.substring(6).substringBefore(',').trim()
            val dash = firstPart.indexOf('-')
            if (dash < 0) return null
            val startStr = firstPart.substring(0, dash).trim()
            val endStr = firstPart.substring(dash + 1).trim()
            val (start, end) = if (startStr.isEmpty()) {
                val suffix = endStr.toLongOrNull() ?: return null
                if (suffix <= 0L) return null
                maxOf(0L, totalSize - suffix) to (totalSize - 1L)
            } else {
                val s = startStr.toLongOrNull() ?: return null
                val e = if (endStr.isEmpty()) totalSize - 1L else (endStr.toLongOrNull() ?: return null)
                s to minOf(e, totalSize - 1L)
            }
            if (start < 0L || start > end || start >= totalSize) return null
            return start..end
        }

        fun parseTarget(rawTarget: String): ParsedTarget {
            val qIdx = rawTarget.indexOf('?')
            if (qIdx < 0) return ParsedTarget(rawTarget, emptyMap())
            val path = rawTarget.substring(0, qIdx)
            val rawQuery = rawTarget.substring(qIdx + 1)
            val query = HashMap<String, String>()
            for (pair in rawQuery.split('&')) {
                if (pair.isEmpty()) continue
                val eq = pair.indexOf('=')
                if (eq > 0) {
                    val k = URLDecoder.decode(pair.substring(0, eq), "UTF-8")
                    val v = URLDecoder.decode(pair.substring(eq + 1), "UTF-8")
                    query[k] = v
                }
            }
            return ParsedTarget(path, query)
        }
    }
}
