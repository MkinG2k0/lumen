package app.lumen.companion

import android.app.admin.DevicePolicyManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager

object UsbPowerDetector {
    fun isUsbConnectedToPc(context: Context): Boolean {
        val appCtx = context.applicationContext
        val battery = runCatching {
            appCtx.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        }.getOrNull()
        val plugged = battery?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
        if (plugged == BatteryManager.BATTERY_PLUGGED_USB) {
            return true
        }
        val usbState = runCatching {
            appCtx.registerReceiver(null, IntentFilter("android.hardware.usb.action.USB_STATE"))
        }.getOrNull()
        if (usbState?.getBooleanExtra("connected", false) == true) {
            return true
        }
        return false
    }

    fun pluggedType(context: Context): String {
        val appCtx = context.applicationContext
        val battery = runCatching {
            appCtx.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        }.getOrNull()
        val plugged = battery?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
        val usbData = runCatching {
            appCtx.registerReceiver(null, IntentFilter("android.hardware.usb.action.USB_STATE"))
        }.getOrNull()?.getBooleanExtra("connected", false) == true

        return when {
            plugged == BatteryManager.BATTERY_PLUGGED_USB || usbData -> "usb"
            plugged == BatteryManager.BATTERY_PLUGGED_AC -> "ac"
            plugged == BatteryManager.BATTERY_PLUGGED_WIRELESS -> "wireless"
            else -> "none"
        }
    }

    fun adminComponent(context: Context): ComponentName =
        ComponentName(context.applicationContext, LumenDeviceAdminReceiver::class.java)

    fun isDeviceAdminActive(context: Context): Boolean {
        val dpm = context.applicationContext.getSystemService(DevicePolicyManager::class.java) ?: return false
        return runCatching { dpm.isAdminActive(adminComponent(context)) }.getOrDefault(false)
    }

    fun lockScreenNow(context: Context): Boolean {
        val dpm = context.applicationContext.getSystemService(DevicePolicyManager::class.java) ?: return false
        if (!runCatching { dpm.isAdminActive(adminComponent(context)) }.getOrDefault(false)) {
            return false
        }
        return runCatching {
            dpm.lockNow()
            true
        }.getOrDefault(false)
    }
}
