package app.lumen.companion

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationManager
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.media.AudioManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import android.telephony.TelephonyManager
import android.view.Display
import android.view.WindowManager
import androidx.core.content.ContextCompat
import org.json.JSONObject
import kotlin.math.roundToInt

class TelemetryProvider(
    private val context: Context,
    private val actions: DeviceActions,
) {
    fun buildStatusJson(): JSONObject {
        val json = JSONObject()
        json.put("deviceName", Build.MODEL ?: "Android")
        json.put("androidVersion", Build.VERSION.RELEASE ?: "14")
        json.put("connected", true)

        fillBattery(json)
        fillWifi(json)
        fillCellular(json)
        fillBluetooth(json)
        fillSystem(json)
        return json
    }

    private fun fillBattery(json: JSONObject) {
        val intent = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val level = intent?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val scale = intent?.getIntExtra(BatteryManager.EXTRA_SCALE, 100) ?: 100
        val percent = if (level >= 0 && scale > 0) ((level * 100f) / scale).roundToInt().coerceIn(0, 100) else 0

        val status = intent?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL

        val plugged = intent?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
        val bm = context.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
        val currentNowUa = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CURRENT_NOW) ?: 0
        val fastCharging = charging && (plugged == BatteryManager.BATTERY_PLUGGED_AC) && kotlin.math.abs(currentNowUa) > 1_500_000

        val tempTenths = intent?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, -1) ?: -1
        if (tempTenths > 0) {
            json.put("batteryTempC", (tempTenths / 10f).roundToInt())
        } else {
            json.put("batteryTempC", JSONObject.NULL)
        }

        val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val powerSave = pm?.isPowerSaveMode == true

        val estimate = if (charging && bm != null) {
            val ms = bm.computeChargeTimeRemaining()
            if (ms > 0) {
                val mins = ((ms / 60_000L).toInt()).coerceAtLeast(1)
                if (mins >= 60) "~${mins / 60} ч ${mins % 60} м до 100%" else "~$mins мин до 100%"
            } else if (percent >= 99) {
                "Заряжен"
            } else {
                "Зарядка"
            }
        } else {
            "От батареи"
        }

        json.put("batteryPercent", percent)
        json.put("charging", charging)
        json.put("fastCharging", fastCharging)
        json.put("powerSave", powerSave)
        json.put("batteryEstimate", estimate)
        json.put("usbToPc", UsbPowerDetector.isUsbConnectedToPc(context))
        json.put("pluggedType", UsbPowerDetector.pluggedType(context))
    }

    @Suppress("DEPRECATION")
    private fun fillWifi(json: JSONObject) {
        val wm = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val enabled = wm?.isWifiEnabled == true
        var ssid = ""
        var band = "—"
        var speedMbps: Int? = null
        var bars = 0

        if (enabled && wm != null) {
            val info = try {
                wm.connectionInfo
            } catch (_: Throwable) {
                null
            }
            if (info != null && info.networkId != -1) {
                val rawSsid = info.ssid?.trim()?.trim('"') ?: ""
                ssid = if (rawSsid == "<unknown ssid>" || rawSsid.isEmpty()) "Wi-Fi подключён" else rawSsid
                val freq = info.frequency
                band = when {
                    freq >= 5925 -> "6 ГГц"
                    freq >= 4900 -> "5 ГГц"
                    freq > 0 -> "2.4 ГГц"
                    else -> "—"
                }
                if (info.linkSpeed > 0) {
                    speedMbps = info.linkSpeed
                }
                bars = WifiManager.calculateSignalLevel(info.rssi, 5).coerceIn(0, 4)
            } else {
                val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                val caps = cm?.getNetworkCapabilities(cm.activeNetwork)
                if (caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true) {
                    ssid = "Wi-Fi подключён"
                    bars = 3
                }
            }
        }

        json.put("wifiEnabled", enabled && ssid.isNotEmpty())
        json.put("wifiSsid", ssid.ifEmpty { "Не подключён" })
        json.put("wifiBand", band)
        if (speedMbps != null) json.put("wifiSpeedMbps", speedMbps) else json.put("wifiSpeedMbps", JSONObject.NULL)
        json.put("wifiBars", bars)
    }

    @SuppressLint("MissingPermission")
    private fun fillCellular(json: JSONObject) {
        val tm = context.getSystemService(Context.TELEPHONY_SERVICE) as? TelephonyManager
        val carrier = try {
            tm?.networkOperatorName?.takeIf { it.isNotBlank() } ?: "SIM"
        } catch (_: Throwable) {
            "SIM"
        }

        var netType = "—"
        val hasPhonePerm = ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.READ_PHONE_STATE,
        ) == PackageManager.PERMISSION_GRANTED

        if (hasPhonePerm && tm != null) {
            netType = try {
                when (tm.dataNetworkType) {
                    TelephonyManager.NETWORK_TYPE_NR -> "5G"
                    TelephonyManager.NETWORK_TYPE_LTE -> "LTE"
                    TelephonyManager.NETWORK_TYPE_HSPAP,
                    TelephonyManager.NETWORK_TYPE_HSPA,
                    TelephonyManager.NETWORK_TYPE_UMTS,
                    TelephonyManager.NETWORK_TYPE_HSDPA -> "3G"
                    TelephonyManager.NETWORK_TYPE_EDGE,
                    TelephonyManager.NETWORK_TYPE_GPRS -> "2G"
                    else -> "—"
                }
            } catch (_: Throwable) {
                "—"
            }
        }

        val bars = try {
            val level = tm?.signalStrength?.level ?: 0
            level.coerceIn(0, 4)
        } catch (_: Throwable) {
            0
        }

        json.put("cellularCarrier", carrier)
        json.put("cellularType", netType)
        json.put("cellularBars", bars)
    }

    @SuppressLint("MissingPermission")
    private fun fillBluetooth(json: JSONObject) {
        val bm = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
        val adapter: BluetoothAdapter? = bm?.adapter
        val enabled = adapter?.isEnabled == true
        var deviceName: String? = null

        val canConnect = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.BLUETOOTH_CONNECT,
            ) == PackageManager.PERMISSION_GRANTED
        } else {
            true
        }

        if (enabled && bm != null && canConnect) {
            deviceName = try {
                val a2dp = bm.getConnectedDevices(BluetoothProfile.GATT)
                a2dp.firstOrNull()?.name
                    ?: adapter.bondedDevices?.firstOrNull { dev ->
                        try {
                            val method = dev.javaClass.getMethod("isConnected")
                            (method.invoke(dev) as? Boolean) == true
                        } catch (_: Throwable) {
                            false
                        }
                    }?.name
            } catch (_: Throwable) {
                null
            }
        }

        json.put("bluetoothEnabled", enabled)
        if (deviceName != null) json.put("bluetoothDevice", deviceName) else json.put("bluetoothDevice", JSONObject.NULL)
        json.put("bluetoothBattery", JSONObject.NULL)
    }

    @Suppress("DEPRECATION")
    private fun fillSystem(json: JSONObject) {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        val ringer = when (am?.ringerMode) {
            AudioManager.RINGER_MODE_VIBRATE -> "vibrate"
            AudioManager.RINGER_MODE_SILENT -> "silent"
            else -> "sound"
        }

        val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        val dnd = nm != null && nm.currentInterruptionFilter != NotificationManager.INTERRUPTION_FILTER_ALL

        val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val wm = context.getSystemService(Context.WINDOW_SERVICE) as? WindowManager
        val displayState = wm?.defaultDisplay?.state
        val screenOn = if (displayState != null) {
            displayState == Display.STATE_ON
        } else {
            pm?.isInteractive == true
        }

        json.put("ringer", ringer)
        json.put("dnd", dnd)
        json.put("screenOn", screenOn)
        json.put("finding", actions.isFinding())
    }
}
