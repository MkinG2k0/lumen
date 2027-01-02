package app.lumen.companion

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.ImageFormat
import android.graphics.Rect
import android.graphics.YuvImage
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import androidx.core.content.ContextCompat
import java.io.ByteArrayOutputStream
import java.io.OutputStream
import java.net.Socket
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

class PhoneCameraStreamer(private val context: Context) {
    private val camGen = AtomicInteger(0)

    @Volatile
    private var activeDevice: CameraDevice? = null

    @Volatile
    private var activeSession: CameraCaptureSession? = null

    @Volatile
    private var activeReader: ImageReader? = null

    @Volatile
    private var activeThread: HandlerThread? = null

    fun stop() {
        camGen.incrementAndGet()
        closeResources()
    }

    private fun closeResources() {
        runCatching { activeSession?.close() }
        activeSession = null
        runCatching { activeDevice?.close() }
        activeDevice = null
        runCatching { activeReader?.close() }
        activeReader = null
        runCatching { activeThread?.quitSafely() }
        activeThread = null
    }

    private fun pickCameraId(manager: CameraManager, lens: String): String? {
        val wantFacing = if (lens.equals("front", ignoreCase = true)) {
            CameraCharacteristics.LENS_FACING_FRONT
        } else {
            CameraCharacteristics.LENS_FACING_BACK
        }
        val ids = runCatching { manager.cameraIdList }.getOrDefault(emptyArray())
        for (id in ids) {
            val chars = runCatching { manager.getCameraCharacteristics(id) }.getOrNull() ?: continue
            if (chars.get(CameraCharacteristics.LENS_FACING) == wantFacing) {
                return id
            }
        }
        return ids.firstOrNull()
    }

    @SuppressLint("MissingPermission")
    fun streamMjpeg(
        sock: Socket,
        output: OutputStream,
        lens: String,
        reqW: Int,
        reqH: Int,
        reqQuality: Int,
        reqFps: Int,
        torch: Boolean,
    ) {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            writeJsonErr(output, 403, """{"error":"Нет разрешения на камеру в Lumen Companion"}""")
            return
        }

        val manager = context.getSystemService(CameraManager::class.java)
        if (manager == null) {
            writeJsonErr(output, 500, """{"error":"CameraManager недоступен"}""")
            return
        }
        val camId = pickCameraId(manager, lens)
        if (camId == null) {
            writeJsonErr(output, 404, """{"error":"Камера не найдена"}""")
            return
        }

        val myGen = camGen.incrementAndGet()
        closeResources()

        val width = reqW.coerceIn(320, 1280)
        val height = reqH.coerceIn(240, 960)
        val quality = reqQuality.coerceIn(35, 92)
        val minIntervalMs = (1000L / reqFps.coerceIn(4, 24)).coerceAtLeast(35L)

        val thread = HandlerThread("lumen-cam-stream").apply { start() }
        val handler = Handler(thread.looper)
        activeThread = thread

        val latestFrame = AtomicReference<ByteArray?>(null)
        val frameSignal = Object()
        var lastEncodeMs = 0L

        val reader = ImageReader.newInstance(width, height, ImageFormat.YUV_420_888, 2)
        activeReader = reader
        reader.setOnImageAvailableListener({ r ->
            val img = runCatching { r.acquireLatestImage() }.getOrNull() ?: return@setOnImageAvailableListener
            try {
                val now = System.currentTimeMillis()
                if (now - lastEncodeMs < minIntervalMs) return@setOnImageAvailableListener
                lastEncodeMs = now
                val jpeg = yuvToJpeg(img, quality)
                if (jpeg != null) {
                    latestFrame.set(jpeg)
                    synchronized(frameSignal) { frameSignal.notifyAll() }
                }
            } finally {
                runCatching { img.close() }
            }
        }, handler)

        val openLatch = CountDownLatch(1)
        val openErr = AtomicReference<String?>(null)

        try {
            manager.openCamera(
                camId,
                object : CameraDevice.StateCallback() {
                    override fun onOpened(camera: CameraDevice) {
                        if (camGen.get() != myGen) {
                            runCatching { camera.close() }
                            openLatch.countDown()
                            return
                        }
                        activeDevice = camera
                        try {
                            val reqBuilder = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                                addTarget(reader.surface)
                                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
                                set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON)
                                if (torch && !lens.equals("front", ignoreCase = true)) {
                                    set(CaptureRequest.FLASH_MODE, CaptureRequest.FLASH_MODE_TORCH)
                                }
                            }
                            @Suppress("DEPRECATION")
                            camera.createCaptureSession(
                                listOf(reader.surface),
                                object : CameraCaptureSession.StateCallback() {
                                    override fun onConfigured(session: CameraCaptureSession) {
                                        if (camGen.get() != myGen) {
                                            runCatching { session.close() }
                                            openLatch.countDown()
                                            return
                                        }
                                        activeSession = session
                                        runCatching {
                                            session.setRepeatingRequest(reqBuilder.build(), null, handler)
                                        }.onFailure { e ->
                                            openErr.set(e.message ?: "Ошибка захвата камеры")
                                        }
                                        openLatch.countDown()
                                    }

                                    override fun onConfigureFailed(session: CameraCaptureSession) {
                                        openErr.set("Не удалось настроить сессию камеры")
                                        openLatch.countDown()
                                    }
                                },
                                handler,
                            )
                        } catch (t: Throwable) {
                            openErr.set(t.message ?: "Ошибка открытия камеры")
                            openLatch.countDown()
                        }
                    }

                    override fun onDisconnected(camera: CameraDevice) {
                        runCatching { camera.close() }
                        openErr.set("Камера отключена системой")
                        openLatch.countDown()
                    }

                    override fun onError(camera: CameraDevice, error: Int) {
                        runCatching { camera.close() }
                        openErr.set("Ошибка камеры ($error)")
                        openLatch.countDown()
                    }
                },
                handler,
            )

            if (!openLatch.await(6, TimeUnit.SECONDS)) {
                writeJsonErr(output, 504, """{"error":"Таймаут запуска камеры"}""")
                return
            }
            openErr.get()?.let { err ->
                writeJsonErr(output, 500, """{"error":"${err.replace("\"", "'")}"}""")
                return
            }

            sock.soTimeout = 0
            sock.tcpNoDelay = true
            val header = buildString {
                append("HTTP/1.1 200 OK\r\n")
                append("Content-Type: multipart/x-mixed-replace; boundary=frame\r\n")
                append("Cache-Control: no-store, no-cache\r\n")
                append("Access-Control-Allow-Origin: *\r\n")
                append("Connection: close\r\n\r\n")
            }
            output.write(header.toByteArray(Charsets.US_ASCII))
            output.flush()

            while (camGen.get() == myGen) {
                var frame = latestFrame.getAndSet(null)
                if (frame == null) {
                    synchronized(frameSignal) {
                        frameSignal.wait(1000L)
                    }
                    frame = latestFrame.getAndSet(null)
                }
                if (frame != null) {
                    val partHead = "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: ${frame.size}\r\n\r\n"
                    output.write(partHead.toByteArray(Charsets.US_ASCII))
                    output.write(frame)
                    output.write("\r\n".toByteArray(Charsets.US_ASCII))
                    output.flush()
                }
            }
        } catch (_: Throwable) {
            // Client closed MJPEG stream
        } finally {
            if (camGen.get() == myGen) {
                closeResources()
            }
        }
    }

    private fun yuvToJpeg(image: Image, quality: Int): ByteArray? {
        return try {
            val w = image.width
            val h = image.height
            val yPlane = image.planes[0]
            val uPlane = image.planes[1]
            val vPlane = image.planes[2]

            val yBuf = yPlane.buffer
            val uBuf = uPlane.buffer
            val vBuf = vPlane.buffer

            val nv21 = ByteArray(w * h * 3 / 2)
            val yRowStride = yPlane.rowStride
            var pos = 0
            if (yRowStride == w) {
                yBuf.get(nv21, 0, w * h)
                pos = w * h
            } else {
                for (row in 0 until h) {
                    yBuf.position(row * yRowStride)
                    yBuf.get(nv21, pos, w)
                    pos += w
                }
            }

            val uvRowStride = vPlane.rowStride
            val uvPixelStride = vPlane.pixelStride
            val halfH = h / 2
            val halfW = w / 2
            for (row in 0 until halfH) {
                val rowOff = row * uvRowStride
                for (col in 0 until halfW) {
                    val idx = rowOff + col * uvPixelStride
                    nv21[pos++] = vBuf.get(idx)
                    nv21[pos++] = uBuf.get(idx)
                }
            }

            val baos = ByteArrayOutputStream(32 * 1024)
            YuvImage(nv21, ImageFormat.NV21, w, h, null).compressToJpeg(Rect(0, 0, w, h), quality, baos)
            baos.toByteArray()
        } catch (_: Throwable) {
            null
        }
    }

    private fun writeJsonErr(output: OutputStream, status: Int, json: String) {
        val bytes = json.toByteArray(Charsets.UTF_8)
        val reason = when (status) {
            403 -> "Forbidden"
            404 -> "Not Found"
            504 -> "Gateway Timeout"
            else -> "Internal Server Error"
        }
        val head = "HTTP/1.1 $status $reason\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
        runCatching {
            output.write(head.toByteArray(Charsets.US_ASCII))
            output.write(bytes)
            output.flush()
        }
    }
}
