package app.lumen.companion

import android.os.Build
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface

class LanBeacon(
    private val pairing: PairingStore,
    private val httpPort: Int,
) {
    @Volatile
    private var running = false
    private var thread: Thread? = null

    fun start() {
        if (running) return
        running = true
        thread = Thread({
            DatagramSocket().use { sock ->
                sock.broadcast = true
                while (running) {
                    try {
                        val payload = JSONObject().apply {
                            put("app", "lumen-companion")
                            put("version", 1)
                            put("deviceName", Build.MODEL ?: "Android")
                            put("androidVersion", Build.VERSION.RELEASE ?: "14")
                            put("port", httpPort)
                            put("paired", pairing.isPaired())
                        }.toString().toByteArray(Charsets.UTF_8)

                        for (addr in broadcastTargets()) {
                            try {
                                val pkt = DatagramPacket(payload, payload.size, addr, BEACON_PORT)
                                sock.send(pkt)
                            } catch (_: Throwable) {
                            }
                        }
                    } catch (_: Throwable) {
                    }
                    try {
                        Thread.sleep(2000L)
                    } catch (_: InterruptedException) {
                        break
                    }
                }
            }
        }, "lumen-lan-beacon").apply {
            isDaemon = true
            start()
        }
    }

    fun stop() {
        running = false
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
