package app.lumen.companion

import android.content.Context
import android.content.SharedPreferences
import java.security.SecureRandom

class PairingStore(context: Context) {
    private val prefs: SharedPreferences =
        context.getSharedPreferences("lumen_companion_pairing", Context.MODE_PRIVATE)
    private val rng = SecureRandom()

    @Volatile
    private var currentPairCode: String = generateSixDigits()

    fun pairCode(): String = currentPairCode

    fun regeneratePairCode(): String {
        val next = generateSixDigits()
        currentPairCode = next
        return next
    }

    fun isPaired(): Boolean = !token().isNullOrBlank()

    fun token(): String? = prefs.getString(KEY_TOKEN, null)

    fun pairedHostLabel(): String? = prefs.getString(KEY_HOST_LABEL, null)

    fun verifyPairCode(input: String): Boolean {
        val clean = normalizeCode(input)
        return clean.length == 6 && clean == currentPairCode
    }

    fun completePairing(hostLabel: String): String {
        val bytes = ByteArray(32)
        rng.nextBytes(bytes)
        val hex = bytes.joinToString("") { "%02x".format(it) }
        prefs.edit()
            .putString(KEY_TOKEN, hex)
            .putString(KEY_HOST_LABEL, hostLabel.ifBlank { "Lumen PC" })
            .apply()
        regeneratePairCode()
        return hex
    }

    fun isAuthorized(authHeader: String?): Boolean {
        val saved = token() ?: return false
        val header = authHeader?.trim() ?: return false
        if (!header.startsWith("Bearer ", ignoreCase = true)) return false
        val incoming = header.substring(7).trim()
        return constantTimeEquals(saved, incoming)
    }

    fun unpair() {
        prefs.edit()
            .remove(KEY_TOKEN)
            .remove(KEY_HOST_LABEL)
            .apply()
    }

    fun autoOpenReceived(): Boolean = prefs.getBoolean(KEY_AUTO_OPEN_RECEIVED, false)

    fun setAutoOpenReceived(enabled: Boolean) {
        prefs.edit()
            .putBoolean(KEY_AUTO_OPEN_RECEIVED, enabled)
            .apply()
    }

    fun serviceEnabled(): Boolean = prefs.getBoolean(KEY_SERVICE_ENABLED, true)

    fun setServiceEnabled(enabled: Boolean) {
        prefs.edit()
            .putBoolean(KEY_SERVICE_ENABLED, enabled)
            .apply()
    }

    fun batteryPromptShown(): Boolean = prefs.getBoolean(KEY_BATTERY_PROMPT_SHOWN, false)

    fun markBatteryPromptShown() {
        prefs.edit()
            .putBoolean(KEY_BATTERY_PROMPT_SHOWN, true)
            .apply()
    }

    private fun generateSixDigits(): String {
        val num = rng.nextInt(1_000_000)
        return "%06d".format(num)
    }

    companion object {
        private const val KEY_TOKEN = "auth_token"
        private const val KEY_HOST_LABEL = "host_label"
        private const val KEY_AUTO_OPEN_RECEIVED = "auto_open_received"
        private const val KEY_SERVICE_ENABLED = "service_enabled"
        private const val KEY_BATTERY_PROMPT_SHOWN = "battery_prompt_shown"

        fun normalizeCode(raw: String): String = raw.filter { it.isDigit() }

        fun formatPairCode(sixDigits: String): String {
            val clean = normalizeCode(sixDigits)
            return if (clean.length == 6) "${clean.substring(0, 3)} ${clean.substring(3, 6)}" else clean
        }

        fun constantTimeEquals(a: String, b: String): Boolean {
            if (a.length != b.length) return false
            var diff = 0
            for (i in a.indices) {
                diff = diff or (a[i].code xor b[i].code)
            }
            return diff == 0
        }
    }
}
