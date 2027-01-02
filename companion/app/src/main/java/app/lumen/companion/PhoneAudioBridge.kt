package app.lumen.companion

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import androidx.core.content.ContextCompat
import java.io.InputStream
import java.io.OutputStream
import java.net.Socket
import java.util.concurrent.atomic.AtomicInteger

class PhoneAudioBridge(private val context: Context) {
    private val micGen = AtomicInteger(0)
    private val speakerGen = AtomicInteger(0)

    @Volatile
    private var activeMicRecord: AudioRecord? = null

    @Volatile
    private var activeSpeakerTrack: AudioTrack? = null

    fun stopAll() {
        stopMic()
        stopSpeaker()
    }

    fun stopMic() {
        micGen.incrementAndGet()
        val rec = activeMicRecord
        activeMicRecord = null
        runCatching { rec?.stop() }
        runCatching { rec?.release() }
    }

    fun stopSpeaker() {
        speakerGen.incrementAndGet()
        val tr = activeSpeakerTrack
        activeSpeakerTrack = null
        runCatching { tr?.pause() }
        runCatching { tr?.flush() }
        runCatching { tr?.stop() }
        runCatching { tr?.release() }
    }

    @SuppressLint("MissingPermission")
    fun streamMic(sock: Socket, output: OutputStream, requestedRate: Int) {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            val err = """{"error":"Нет разрешения на микрофон в Lumen Companion — выдай права в приложении"}"""
            writeJsonErr(output, 403, err)
            return
        }

        val rate = when (requestedRate) {
            16000, 24000, 44100, 48000 -> requestedRate
            else -> 48000
        }
        val channelConfig = AudioFormat.CHANNEL_IN_MONO
        val encoding = AudioFormat.ENCODING_PCM_16BIT
        val minBuf = AudioRecord.getMinBufferSize(rate, channelConfig, encoding)
        if (minBuf <= 0) {
            writeJsonErr(output, 500, """{"error":"Микрофон не поддерживает формат $rate Гц"}""")
            return
        }

        val myGen = micGen.incrementAndGet()
        runCatching { activeMicRecord?.stop(); activeMicRecord?.release() }

        val bufSize = maxOf(minBuf * 2, (rate * 2 / 25))
        val recorder = try {
            AudioRecord(
                MediaRecorder.AudioSource.VOICE_COMMUNICATION,
                rate,
                channelConfig,
                encoding,
                bufSize,
            )
        } catch (_: Throwable) {
            AudioRecord(
                MediaRecorder.AudioSource.MIC,
                rate,
                channelConfig,
                encoding,
                bufSize,
            )
        }

        if (recorder.state != AudioRecord.STATE_INITIALIZED) {
            runCatching { recorder.release() }
            writeJsonErr(output, 500, """{"error":"Не удалось открыть микрофон телефона"}""")
            return
        }

        activeMicRecord = recorder
        try {
            sock.soTimeout = 0
            sock.tcpNoDelay = true
            val header = buildString {
                append("HTTP/1.1 200 OK\r\n")
                append("Content-Type: application/octet-stream\r\n")
                append("X-Audio-Rate: $rate\r\n")
                append("X-Audio-Channels: 1\r\n")
                append("Cache-Control: no-store\r\n")
                append("Connection: close\r\n\r\n")
            }
            output.write(header.toByteArray(Charsets.US_ASCII))
            output.flush()

            recorder.startRecording()
            // ~20 ms chunk: rate * 2 bytes / 50
            val chunk = ByteArray(maxOf(640, (rate * 2) / 50))
            while (micGen.get() == myGen) {
                val read = recorder.read(chunk, 0, chunk.size)
                if (read > 0) {
                    output.write(chunk, 0, read)
                    output.flush()
                } else if (read < 0) {
                    break
                }
            }
        } catch (_: Throwable) {
            // Client disconnected
        } finally {
            if (activeMicRecord === recorder) {
                activeMicRecord = null
            }
            runCatching { recorder.stop() }
            runCatching { recorder.release() }
        }
    }

    fun playSpeakerStream(
        sock: Socket,
        input: InputStream,
        output: OutputStream,
        requestedRate: Int,
        requestedChannels: Int,
    ) {
        val rate = when (requestedRate) {
            16000, 24000, 44100, 48000 -> requestedRate
            else -> 48000
        }
        val channels = if (requestedChannels == 1) 1 else 2
        val channelMask = if (channels == 1) {
            AudioFormat.CHANNEL_OUT_MONO
        } else {
            AudioFormat.CHANNEL_OUT_STEREO
        }
        val encoding = AudioFormat.ENCODING_PCM_16BIT
        val minBuf = AudioTrack.getMinBufferSize(rate, channelMask, encoding)
        if (minBuf <= 0) {
            writeJsonErr(output, 500, """{"error":"Динамик не поддерживает формат $rate Гц"}""")
            return
        }

        val myGen = speakerGen.incrementAndGet()
        runCatching {
            activeSpeakerTrack?.pause()
            activeSpeakerTrack?.flush()
            activeSpeakerTrack?.stop()
            activeSpeakerTrack?.release()
        }

        val bufSize = maxOf(minBuf * 2, rate * channels * 2 / 15)
        val track = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setSampleRate(rate)
                    .setEncoding(encoding)
                    .setChannelMask(channelMask)
                    .build(),
            )
            .setBufferSizeInBytes(bufSize)
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build()

        if (track.state != AudioTrack.STATE_INITIALIZED) {
            runCatching { track.release() }
            writeJsonErr(output, 500, """{"error":"Не удалось запустить AudioTrack"}""")
            return
        }

        activeSpeakerTrack = track
        try {
            sock.soTimeout = 15_000
            sock.tcpNoDelay = true
            track.play()
            val frameAlign = channels * 2
            val buf = ByteArray(4096)
            while (speakerGen.get() == myGen) {
                val read = input.read(buf)
                if (read <= 0) break
                val aligned = (read / frameAlign) * frameAlign
                if (aligned > 0) {
                    track.write(buf, 0, aligned)
                }
            }
            val ok = """{"ok":true}"""
            val head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ${ok.length}\r\nConnection: close\r\n\r\n$ok"
            runCatching {
                output.write(head.toByteArray(Charsets.US_ASCII))
                output.flush()
            }
        } catch (_: Throwable) {
            // Stream closed by PC
        } finally {
            if (activeSpeakerTrack === track) {
                activeSpeakerTrack = null
            }
            runCatching { track.pause() }
            runCatching { track.flush() }
            runCatching { track.stop() }
            runCatching { track.release() }
        }
    }

    private fun writeJsonErr(output: OutputStream, status: Int, json: String) {
        val bytes = json.toByteArray(Charsets.UTF_8)
        val reason = if (status == 403) "Forbidden" else "Internal Server Error"
        val head = "HTTP/1.1 $status $reason\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
        runCatching {
            output.write(head.toByteArray(Charsets.US_ASCII))
            output.write(bytes)
            output.flush()
        }
    }
}
