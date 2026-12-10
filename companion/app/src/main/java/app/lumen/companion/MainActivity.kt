package app.lumen.companion

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import android.view.View
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.android.material.button.MaterialButton
import com.google.android.material.checkbox.MaterialCheckBox
import java.net.Inet4Address
import java.net.NetworkInterface

class MainActivity : AppCompatActivity() {

    private lateinit var txtEndpoint: TextView
    private lateinit var txtServiceBadge: TextView
    private lateinit var txtPairCode: TextView
    private lateinit var txtPairHint: TextView
    private lateinit var txtPermStatus: TextView
    private lateinit var btnNewCode: MaterialButton
    private lateinit var btnUnpair: MaterialButton
    private lateinit var btnToggleService: MaterialButton
    private lateinit var btnGrantPerms: MaterialButton
    private lateinit var btnDndAccess: MaterialButton
    private lateinit var btnBatteryOpt: MaterialButton
    private lateinit var chkAutoOpenReceived: MaterialCheckBox
    private var suppressAutoOpenListener = false

    private lateinit var fallbackPairing: PairingStore
    private var boundService: CompanionService? = null
    private var isBound = false

    private val permLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) {
        renderUi()
    }

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, service: IBinder?) {
            val binder = service as? CompanionService.LocalBinder ?: return
            val svc = binder.service()
            boundService = svc
            svc.onStateChange = { runOnUiThread { renderUi() } }
            renderUi()
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            boundService = null
            renderUi()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            isAppearanceLightStatusBars = false
            isAppearanceLightNavigationBars = false
        }
        setContentView(R.layout.activity_main)

        val contentContainer = findViewById<View>(R.id.contentContainer)
        val baseLeft = contentContainer.paddingLeft
        val baseTop = contentContainer.paddingTop
        val baseRight = contentContainer.paddingRight
        val baseBottom = contentContainer.paddingBottom
        ViewCompat.setOnApplyWindowInsetsListener(contentContainer) { view, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout(),
            )
            view.setPadding(
                baseLeft + bars.left,
                baseTop + bars.top,
                baseRight + bars.right,
                baseBottom + bars.bottom,
            )
            insets
        }
        ViewCompat.requestApplyInsets(contentContainer)

        fallbackPairing = PairingStore(this)

        txtEndpoint = findViewById(R.id.txtEndpoint)
        txtServiceBadge = findViewById(R.id.txtServiceBadge)
        txtPairCode = findViewById(R.id.txtPairCode)
        txtPairHint = findViewById(R.id.txtPairHint)
        txtPermStatus = findViewById(R.id.txtPermStatus)
        btnNewCode = findViewById(R.id.btnNewCode)
        btnUnpair = findViewById(R.id.btnUnpair)
        btnToggleService = findViewById(R.id.btnToggleService)
        btnGrantPerms = findViewById(R.id.btnGrantPerms)
        btnDndAccess = findViewById(R.id.btnDndAccess)
        btnBatteryOpt = findViewById(R.id.btnBatteryOpt)
        chkAutoOpenReceived = findViewById(R.id.chkAutoOpenReceived)

        chkAutoOpenReceived.setOnCheckedChangeListener { _, isChecked ->
            if (!suppressAutoOpenListener) {
                activePairing().setAutoOpenReceived(isChecked)
            }
        }

        btnNewCode.setOnClickListener {
            activePairing().regeneratePairCode()
            renderUi()
        }

        btnUnpair.setOnClickListener {
            activePairing().unpair()
            renderUi()
        }

        btnToggleService.setOnClickListener {
            if (CompanionService.isServiceRunning) {
                stopCompanionService()
            } else {
                startCompanionService()
            }
        }

        btnGrantPerms.setOnClickListener {
            requestNeededPermissions()
        }

        btnDndAccess.setOnClickListener {
            startActivity(Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS))
        }

        btnBatteryOpt.setOnClickListener {
            requestIgnoreBatteryOptimizations()
        }

        if (!CompanionService.isServiceRunning) {
            startCompanionService()
        }
        if (!isIgnoringBatteryOptimizations() && !activePairing().batteryPromptShown()) {
            activePairing().markBatteryPromptShown()
            requestIgnoreBatteryOptimizations()
        }
        renderUi()
    }

    override fun onStart() {
        super.onStart()
        val intent = Intent(this, CompanionService::class.java)
        isBound = bindService(intent, connection, Context.BIND_AUTO_CREATE)
        renderUi()
    }

    override fun onStop() {
        boundService?.onStateChange = null
        if (isBound) {
            unbindService(connection)
            isBound = false
        }
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        renderUi()
    }

    private fun activePairing(): PairingStore = boundService?.pairing ?: fallbackPairing

    private fun startCompanionService() {
        val intent = Intent(this, CompanionService::class.java)
        ContextCompat.startForegroundService(this, intent)
        if (!isBound) {
            isBound = bindService(intent, connection, Context.BIND_AUTO_CREATE)
        }
        renderUi()
    }

    private fun stopCompanionService() {
        activePairing().setServiceEnabled(false)
        if (isBound) {
            unbindService(connection)
            isBound = false
        }
        boundService = null
        stopService(Intent(this, CompanionService::class.java))
        renderUi()
    }

    private fun isIgnoringBatteryOptimizations(): Boolean {
        val pm = getSystemService(PowerManager::class.java) ?: return false
        return pm.isIgnoringBatteryOptimizations(packageName)
    }

    @SuppressLint("BatteryLife")
    private fun requestIgnoreBatteryOptimizations() {
        if (isIgnoringBatteryOptimizations()) {
            runCatching {
                startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
            }
            return
        }
        val direct = Intent(
            Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
            Uri.parse("package:$packageName"),
        )
        if (runCatching { startActivity(direct) }.isSuccess) {
            return
        }
        val listIntent = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
        if (runCatching { startActivity(listIntent) }.isSuccess) {
            return
        }
        runCatching {
            startActivity(
                Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.parse("package:$packageName"),
                ),
            )
        }
    }

    private fun requestNeededPermissions() {
        val perms = mutableListOf(
            Manifest.permission.ACCESS_FINE_LOCATION,
            Manifest.permission.READ_PHONE_STATE,
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            perms += Manifest.permission.READ_MEDIA_IMAGES
            perms += Manifest.permission.READ_MEDIA_VIDEO
            perms += Manifest.permission.POST_NOTIFICATIONS
        } else {
            perms += Manifest.permission.READ_EXTERNAL_STORAGE
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            perms += Manifest.permission.BLUETOOTH_CONNECT
        }
        permLauncher.launch(perms.toTypedArray())
    }

    private fun renderUi() {
        val running = CompanionService.isServiceRunning
        val ip = findLocalIpv4()
        txtEndpoint.text = if (ip != null) "$ip:${CompanionService.HTTP_PORT}" else "Wi-Fi не подключён · порт ${CompanionService.HTTP_PORT}"

        if (running) {
            txtServiceBadge.text = "Активна"
            txtServiceBadge.setTextColor(ContextCompat.getColor(this, R.color.lumen_ok))
            btnToggleService.text = "Остановить службу"
        } else {
            txtServiceBadge.text = "Остановлена"
            txtServiceBadge.setTextColor(ContextCompat.getColor(this, R.color.lumen_muted))
            btnToggleService.text = "Запустить службу"
        }

        val pairing = activePairing()
        suppressAutoOpenListener = true
        chkAutoOpenReceived.isChecked = pairing.autoOpenReceived()
        suppressAutoOpenListener = false
        txtPairCode.text = PairingStore.formatPairCode(pairing.pairCode())
        if (pairing.isPaired()) {
            val hostLabel = pairing.pairedHostLabel() ?: "Lumen PC"
            txtPairHint.text = "Привязан ПК: $hostLabel. Для перепривязки введи код на ПК или нажми «Отвязать ПК»."
            btnUnpair.visibility = View.VISIBLE
        } else {
            txtPairHint.text = "Открой раздел «Телефон» в Lumen на ПК и введи этот 6-значный код."
            btnUnpair.visibility = View.GONE
        }

        val mediaOk = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            hasPerm(Manifest.permission.READ_MEDIA_IMAGES) && hasPerm(Manifest.permission.READ_MEDIA_VIDEO)
        } else {
            hasPerm(Manifest.permission.READ_EXTERNAL_STORAGE)
        }
        val wifiOk = hasPerm(Manifest.permission.ACCESS_FINE_LOCATION)
        val btOk = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            hasPerm(Manifest.permission.BLUETOOTH_CONNECT)
        } else {
            true
        }
        val nm = getSystemService(NotificationManager::class.java)
        val dndOk = nm?.isNotificationPolicyAccessGranted == true
        val notifOk = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            hasPerm(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            true
        }
        val batteryOk = isIgnoringBatteryOptimizations()

        fun mark(ok: Boolean): String = if (ok) "✓" else "✗"
        txtPermStatus.text = listOf(
            "${mark(batteryOk)} Работа в фоне (без оптимизации батареи)",
            "${mark(notifOk)} Уведомления службы",
            "${mark(mediaOk)} Фото и видео (галерея)",
            "${mark(wifiOk)} Wi-Fi SSID (геолокация)",
            "${mark(btOk)} Bluetooth устройства",
            "${mark(dndOk)} Управление «Не беспокоить» и звуком",
        ).joinToString("\n")

        if (batteryOk) {
            btnBatteryOpt.text = "✓ Оптимизация батареи отключена"
            btnBatteryOpt.setTextColor(ContextCompat.getColor(this, R.color.lumen_ok))
        } else {
            btnBatteryOpt.text = "Разрешить работу в фоне"
            btnBatteryOpt.setTextColor(ContextCompat.getColor(this, R.color.lumen_ink))
        }
    }

    private fun hasPerm(permission: String): Boolean =
        ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED

    private fun findLocalIpv4(): String? {
        return try {
            val ifaces = NetworkInterface.getNetworkInterfaces()
            while (ifaces.hasMoreElements()) {
                val iface = ifaces.nextElement()
                if (!iface.isUp || iface.isLoopback) continue
                val addrs = iface.inetAddresses
                while (addrs.hasMoreElements()) {
                    val addr = addrs.nextElement()
                    if (addr is Inet4Address && !addr.isLoopbackAddress) {
                        return addr.hostAddress
                    }
                }
            }
            null
        } catch (_: Throwable) {
            null
        }
    }
}
