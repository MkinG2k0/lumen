package app.lumen.companion

import android.content.Context
import android.os.Build
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface

class LanBeacon(
    private val context: Context,
    private val pairing: PairingStore,
    private val httpPort: Int,
) {
    @Volatile
    private var running = false
    private var thread: Thread? = null
    private val wakeLock = Object()

    @Volatile
    private var qrPairHash: String? = null

    @Volatile
    private var qrTargetHosts: List<String> = emptyList()

    @Volatile
    private var qrExpiresAtMs: Long = 0L

    fun start() {
        if (running) return
        running = true
        thread = Thread({
            DatagramSocket().use { sock ->
                sock.broadcast = true
                while (running) {
                    val now = System.currentTimeMillis()
                    val activeQrHash = qrPairHash?.takeIf { now < qrExpiresAtMs }
                    val activeTargets = if (activeQrHash != null) qrTargetHosts else emptyList()
                    if (activeQrHash == null && qrPairHash != null) {
                        qrPairHash = null
                        qrTargetHosts = emptyList()
                    }

                    try {
                        val payload = JSONObject().apply {
                            put("app", "lumen-companion")
                            put("version", 1)
                            put("deviceName", Build.MODEL ?: "Android")
                            put("androidVersion", Build.VERSION.RELEASE ?: "14")
                            put("port", httpPort)
                            put("paired", pairing.isPaired())
                            put("usbToPc", UsbPowerDetector.isUsbConnectedToPc(context))
                            if (activeQrHash != null) {
                                put("qrPairHash", activeQrHash)
                            }
                        }.toString().toByteArray(Charsets.UTF_8)

                        val targets = LinkedHashSet<InetAddress>()
                        for (host in activeTargets) {
                            runCatching { targets.add(InetAddress.getByName(host)) }
                        }
                        targets.addAll(broadcastTargets())

                        for (addr in targets) {
                            try {
                                val pkt = DatagramPacket(payload, payload.size, addr, BEACON_PORT)
                                sock.send(pkt)
                            } catch (_: Throwable) {
                            }
                        }
                    } catch (_: Throwable) {
                    }

                    val sleepMs = if (activeQrHash != null) 700L else 2000L
                    synchronized(wakeLock) {
                        if (!running) return@use
                        try {
                            wakeLock.wait(sleepMs)
                        } catch (_: InterruptedException) {
                            return@use
                        }
                    }
                }
            }
        }, "lumen-lan-beacon").apply {
            isDaemon = true
            start()
        }
    }

    fun announceQrPairing(code: String, targetHosts: List<String>, durationMs: Long = 25_000L) {
        val hash = PairingStore.qrPairHash(code)
        qrPairHash = hash
        qrTargetHosts = targetHosts
        qrExpiresAtMs = System.currentTimeMillis() + durationMs
        burstNow()
    }

    fun clearQrPairing() {
        qrPairHash = null
        qrTargetHosts = emptyList()
        qrExpiresAtMs = 0L
    }

    fun burstNow() {
        synchronized(wakeLock) {
            wakeLock.notifyAll()
        }
    }

    fun stop() {
        running = false
        clearQrPairing()
        synchronized(wakeLock) {
            wakeLock.notifyAll()
        }
        thread?.interrupt()
        thread = null
    }

    private fun broadcastTargets(): List<InetAddress> {
        val out = LinkedHashSet<InetAddress>()
        try {
            val ifaces = NetworkInterface.getNetworkInterfaces()
            while (ifaces.hasMoreElements()) {
                val iface = ifaces.nextElement()
                if (!iface.isUp || iface.isLoopback) continue
                for (ifAddr in iface.interfaceAddresses) {
                    val bcast = ifAddr.broadcast
                    if (bcast is Inet4Address) {
                        out.add(bcast)
                    }
                }
            }
        } catch (_: Throwable) {
        }
        try {
            out.add(InetAddress.getByName("255.255.255.255"))
        } catch (_: Throwable) {
        }
        return out.toList()
    }

    companion object {
        const val BEACON_PORT = 18766
    }
}
