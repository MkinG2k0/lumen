package app.lumen.companion

import android.os.Build
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.Inet4Address
import java.net.NetworkInterface
import java.net.URL
import java.net.URLDecoder

object QrPairing {

    data class QrPayload(
        val hosts: List<String>,
        val port: Int,
        val code: String,
        val pcName: String,
    )

    sealed class PairResult {
        data class Success(val pcName: String, val viaFallback: Boolean = false) : PairResult()
        data class Error(val message: String) : PairResult()
    }

    fun parsePayload(raw: String?): QrPayload? {
        val text = raw?.trim().orEmpty()
        if (!text.startsWith("lumen://pair", ignoreCase = true)) return null
        val qIdx = text.indexOf('?')
        if (qIdx < 0 || qIdx >= text.length - 1) return null

        val params = HashMap<String, String>()
        val rawQuery = text.substring(qIdx + 1)
        for (pair in rawQuery.split('&')) {
            if (pair.isEmpty()) continue
            val eq = pair.indexOf('=')
            if (eq > 0) {
                val k = runCatching { URLDecoder.decode(pair.substring(0, eq), "UTF-8") }
                    .getOrDefault(pair.substring(0, eq))
                val v = runCatching { URLDecoder.decode(pair.substring(eq + 1), "UTF-8") }
                    .getOrDefault(pair.substring(eq + 1))
                params[k] = v
            }
        }

        val code = PairingStore.normalizeCode(params["c"].orEmpty())
        if (code.length != 6) return null

        val hosts = params["h"]
            .orEmpty()
            .split(',')
            .map { it.trim() }
            .filter { it.isNotEmpty() }
            .distinct()
        if (hosts.isEmpty()) return null

        val port = params["p"]?.toIntOrNull()?.takeIf { it in 1..65535 }
            ?: PairingStore.DEFAULT_PC_PAIR_PORT
        val pcName = params["n"]?.trim()?.takeIf { it.isNotEmpty() } ?: "Lumen PC"

        return QrPayload(
            hosts = hosts,
            port = port,
            code = code,
            pcName = pcName,
        )
    }

    fun pairWithPc(
        pairing: PairingStore,
        payload: QrPayload,
        onStatus: (String) -> Unit,
        onStartUdpFallback: (code: String, hosts: List<String>) -> Unit,
        onClearUdpFallback: () -> Unit,
        onPairedUiSync: () -> Unit,
    ): PairResult {
        // Запоминаем код сразу на телефоне, чтобы телефон и ПК хранили один и тот же код
        pairing.setPairCode(payload.code)
        val previousToken = pairing.token()
        val candidateToken = pairing.generateToken()
        val phoneHosts = collectLocalIpv4s()
        val bodyJson = JSONObject().apply {
            put("code", payload.code)
            put("token", candidateToken)
            put("deviceName", Build.MODEL ?: "Android")
            put("androidVersion", Build.VERSION.RELEASE ?: "14")
            put("phonePort", CompanionService.HTTP_PORT)
            put("phoneHosts", JSONArray(phoneHosts))
        }.toString().toByteArray(Charsets.UTF_8)

        onStatus("Подключаюсь к ${payload.pcName}…")

        var lastHttpError: String? = null
        for (host in payload.hosts) {
            val outcome = postPairComplete(host, payload.port, bodyJson)
            when (outcome) {
                is DirectAttempt.Ok -> {
                    val resolvedName = outcome.pcName.ifBlank { payload.pcName }
                    pairing.completeQrPairing(
                        token = candidateToken,
                        hostLabel = resolvedName,
                        pairCode = payload.code,
                        pcHost = host,
                        pcPort = payload.port,
                    )
                    onClearUdpFallback()
                    onPairedUiSync()
                    return PairResult.Success(resolvedName, viaFallback = false)
                }
                is DirectAttempt.Rejected -> {
                    return PairResult.Error(outcome.message)
                }
                is DirectAttempt.NetworkError -> {
                    lastHttpError = outcome.message
                }
            }
        }

        // Резервный путь через UDP-маяк (если брандмауэр Windows блокирует входящий TCP к ПК)
        onStatus("Жду подтверждения от ${payload.pcName} по Wi-Fi…")
        onStartUdpFallback(payload.code, payload.hosts)

        val deadline = System.currentTimeMillis() + 10_000L
        while (System.currentTimeMillis() < deadline) {
            val currentToken = pairing.token()
            if (!currentToken.isNullOrBlank() && currentToken != previousToken) {
                onClearUdpFallback()
                onPairedUiSync()
                return PairResult.Success(
                    pairing.pairedHostLabel() ?: payload.pcName,
                    viaFallback = true,
                )
            }
            try {
                Thread.sleep(250L)
            } catch (_: InterruptedException) {
                break
            }
        }

        val detail = lastHttpError?.let { " ($it)" }.orEmpty()
        return PairResult.Error(
            "Код ${PairingStore.formatPairCode(payload.code)} сохранён на телефоне, но ПК не ответил$detail. Проверь, что оба устройства в одной Wi-Fi сети, или нажми «Связать» на ПК.",
        )
    }

    private sealed class DirectAttempt {
        data class Ok(val pcName: String) : DirectAttempt()
        data class Rejected(val message: String) : DirectAttempt()
        data class NetworkError(val message: String) : DirectAttempt()
    }

    private fun postPairComplete(host: String, port: Int, body: ByteArray): DirectAttempt {
        var conn: HttpURLConnection? = null
        return try {
            val url = URL("http://$host:$port/api/pair/complete")
            conn = (url.openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                connectTimeout = 2500
                readTimeout = 3500
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
                setRequestProperty("Content-Length", body.size.toString())
            }
            conn.outputStream.use { os ->
                os.write(body)
                os.flush()
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            if (code in 200..299) {
                val pcName = runCatching { JSONObject(text).optString("pcName", "") }.getOrDefault("")
                DirectAttempt.Ok(pcName)
            } else {
                val errMsg = runCatching { JSONObject(text).optString("error", "") }
                    .getOrDefault("")
                    .ifBlank { "Код отклонён (HTTP $code)" }
                if (code == 403 || code == 400) {
                    DirectAttempt.Rejected(errMsg)
                } else {
                    DirectAttempt.NetworkError(errMsg)
                }
            }
        } catch (t: Throwable) {
            DirectAttempt.NetworkError(t.message ?: "нет связи с $host:$port")
        } finally {
            conn?.disconnect()
        }
    }

    fun collectLocalIpv4s(): List<String> {
        val out = LinkedHashSet<String>()
        runCatching {
            val ifaces = NetworkInterface.getNetworkInterfaces()
            while (ifaces.hasMoreElements()) {
                val iface = ifaces.nextElement()
                if (!iface.isUp || iface.isLoopback) continue
                val addrs = iface.inetAddresses
                while (addrs.hasMoreElements()) {
                    val addr = addrs.nextElement()
                    if (addr is Inet4Address && !addr.isLoopbackAddress && !addr.isLinkLocalAddress) {
                        addr.hostAddress?.let { out.add(it) }
                    }
                }
            }
        }
        return out.toList()
    }
}
