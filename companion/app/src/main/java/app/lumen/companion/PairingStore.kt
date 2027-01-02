package app.lumen.companion

import android.content.Context
import android.content.SharedPreferences
import java.security.MessageDigest
import java.security.SecureRandom

class PairingStore(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences("lumen_companion_pairing", Context.MODE_PRIVATE)
    private val rng = SecureRandom()

    init {
        ensurePairCode()
    }

    private fun ensurePairCode(): String {
        val saved = prefs.getString(KEY_PAIR_CODE, null)?.let { normalizeCode(it) }
        if (saved != null && saved.length == 6) {
            return saved
        }
        val generated = generateSixDigits()
        prefs.edit().putString(KEY_PAIR_CODE, generated).apply()
        return generated
    }

    fun pairCode(): String = ensurePairCode()

    fun setPairCode(raw: String): Boolean {
        val clean = normalizeCode(raw)
        if (clean.length != 6) return false
        prefs.edit().putString(KEY_PAIR_CODE, clean).apply()
        return true
    }

    fun regeneratePairCode(): String {
        val next = generateSixDigits()
        prefs.edit().putString(KEY_PAIR_CODE, next).apply()
        return next
    }

    fun generateToken(): String {
        val bytes = ByteArray(32)
        rng.nextBytes(bytes)
        return bytes.joinToString("") { "%02x".format(it) }
    }

    fun isPaired(): Boolean = !token().isNullOrBlank()

    fun token(): String? = prefs.getString(KEY_TOKEN, null)

    fun pairedHostLabel(): String? = prefs.getString(KEY_HOST_LABEL, null)

    fun lastPcHost(): String? = prefs.getString(KEY_LAST_PC_HOST, null)

    fun setLastPcHost(host: String) {
        val clean = host.trim()
        if (clean.isNotEmpty() && clean != "127.0.0.1" && clean != "::1") {
            prefs.edit().putString(KEY_LAST_PC_HOST, clean).apply()
        }
    }

    fun lastPcPort(): Int = prefs.getInt(KEY_LAST_PC_PORT, DEFAULT_PC_PAIR_PORT)

    fun lastPanelUrl(): String? = prefs.getString(KEY_LAST_PANEL_URL, null)

    fun setLastPanelUrl(url: String) {
        prefs.edit().putString(KEY_LAST_PANEL_URL, url.trim()).apply()
    }

    fun verifyPairCode(input: String): Boolean {
        val clean = normalizeCode(input)
        return clean.length == 6 && constantTimeEquals(clean, pairCode())
    }

    fun completePairing(hostLabel: String): String {
        val hex = generateToken()
        prefs.edit()
            .putString(KEY_TOKEN, hex)
            .putString(KEY_HOST_LABEL, hostLabel.ifBlank { "Lumen PC" })
            .apply()
        return hex
    }

    fun completeQrPairing(
        token: String,
        hostLabel: String,
        pairCode: String,
        pcHost: String?,
        pcPort: Int,
    ) {
        val cleanCode = normalizeCode(pairCode)
        val editor = prefs.edit()
            .putString(KEY_TOKEN, token)
            .putString(KEY_HOST_LABEL, hostLabel.ifBlank { "Lumen PC" })
        if (cleanCode.length == 6) {
            editor.putString(KEY_PAIR_CODE, cleanCode)
        }
        if (!pcHost.isNullOrBlank()) {
            editor.putString(KEY_LAST_PC_HOST, pcHost.trim())
            editor.putInt(KEY_LAST_PC_PORT, if (pcPort > 0) pcPort else DEFAULT_PC_PAIR_PORT)
        }
        editor.apply()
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

    fun usbPowerSyncEnabled(): Boolean = prefs.getBoolean(KEY_USB_POWER_SYNC, true)

    fun setUsbPowerSyncEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_USB_POWER_SYNC, enabled).apply()
    }

    fun usbDockedToPc(): Boolean = prefs.getBoolean(KEY_USB_DOCKED_TO_PC, false)

    fun setUsbDockedToPc(docked: Boolean) {
        if (prefs.getBoolean(KEY_USB_DOCKED_TO_PC, false) != docked) {
            prefs.edit().putBoolean(KEY_USB_DOCKED_TO_PC, docked).apply()
        }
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
        private const val KEY_PAIR_CODE = "pair_code"
        private const val KEY_LAST_PC_HOST = "last_pc_host"
        private const val KEY_LAST_PC_PORT = "last_pc_port"
        private const val KEY_LAST_PANEL_URL = "last_panel_url"
        private const val KEY_AUTO_OPEN_RECEIVED = "auto_open_received"
        private const val KEY_SERVICE_ENABLED = "service_enabled"
        private const val KEY_BATTERY_PROMPT_SHOWN = "battery_prompt_shown"
        private const val KEY_USB_POWER_SYNC = "usb_power_sync"
        private const val KEY_USB_DOCKED_TO_PC = "usb_docked_to_pc"
        const val DEFAULT_PC_PAIR_PORT = 18767

        fun normalizeCode(raw: String): String = raw.filter { it.isDigit() }

        fun formatPairCode(sixDigits: String): String {
            val clean = normalizeCode(sixDigits)
            return if (clean.length == 6) "${clean.substring(0, 3)} ${clean.substring(3, 6)}" else clean
        }

        fun qrPairHash(code: String): String {
            val clean = normalizeCode(code)
            val digest = MessageDigest.getInstance("SHA-256")
                .digest("$clean:lumen-qr".toByteArray(Charsets.UTF_8))
            return digest.joinToString("") { "%02x".format(it) }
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
