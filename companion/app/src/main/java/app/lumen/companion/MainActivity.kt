package app.lumen.companion

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationManager
import android.app.admin.DevicePolicyManager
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
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.android.material.button.MaterialButton
import com.google.android.material.checkbox.MaterialCheckBox

class MainActivity : AppCompatActivity() {

    private lateinit var txtEndpoint: TextView
    private lateinit var txtServiceBadge: TextView
    private lateinit var txtPairCode: TextView
    private lateinit var txtPairHint: TextView
    private lateinit var txtBackgroundHint: TextView
    private lateinit var txtPermStatus: TextView
    private lateinit var btnScanQr: MaterialButton
    private lateinit var btnOpenPanel: MaterialButton
    private lateinit var btnNewCode: MaterialButton
    private lateinit var btnUnpair: MaterialButton
    private lateinit var btnMinimize: MaterialButton
    private lateinit var btnToggleService: MaterialButton
    private lateinit var btnGrantPerms: MaterialButton
    private lateinit var btnDndAccess: MaterialButton
    private lateinit var btnBatteryOpt: MaterialButton
    private lateinit var btnDeviceAdmin: MaterialButton
    private lateinit var btnOverlayPerm: MaterialButton
    private lateinit var chkAutoOpenReceived: MaterialCheckBox
    private lateinit var chkUsbPowerSync: MaterialCheckBox
    private lateinit var txtUsbPowerStatus: TextView
    private var suppressAutoOpenListener = false
    private var suppressUsbSyncListener = false

    private lateinit var fallbackPairing: PairingStore
    private var boundService: CompanionService? = null
    private var isBound = false

    private val permLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) {
        renderUi()
    }

    private val qrScannerLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        if (result.resultCode == RESULT_OK) {
            val pcName = result.data?.getStringExtra(QrScannerActivity.EXTRA_PC_NAME)
                ?.takeIf { it.isNotBlank() }
                ?: activePairing().pairedHostLabel()
                ?: "Lumen PC"
            Toast.makeText(this, "Подключено к $pcName", Toast.LENGTH_LONG).show()
            boundService?.notifyPairingChanged()
        }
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
        txtBackgroundHint = findViewById(R.id.txtBackgroundHint)
        txtPermStatus = findViewById(R.id.txtPermStatus)
        btnScanQr = findViewById(R.id.btnScanQr)
        btnOpenPanel = findViewById(R.id.btnOpenPanel)
        btnNewCode = findViewById(R.id.btnNewCode)
        btnUnpair = findViewById(R.id.btnUnpair)
        btnMinimize = findViewById(R.id.btnMinimize)
        btnToggleService = findViewById(R.id.btnToggleService)
        btnGrantPerms = findViewById(R.id.btnGrantPerms)
        btnDndAccess = findViewById(R.id.btnDndAccess)
        btnBatteryOpt = findViewById(R.id.btnBatteryOpt)
        btnDeviceAdmin = findViewById(R.id.btnDeviceAdmin)
        btnOverlayPerm = findViewById(R.id.btnOverlayPerm)
        chkAutoOpenReceived = findViewById(R.id.chkAutoOpenReceived)
        chkUsbPowerSync = findViewById(R.id.chkUsbPowerSync)
        txtUsbPowerStatus = findViewById(R.id.txtUsbPowerStatus)

        chkAutoOpenReceived.setOnCheckedChangeListener { _, isChecked ->
            if (!suppressAutoOpenListener) {
                activePairing().setAutoOpenReceived(isChecked)
            }
        }

        chkUsbPowerSync.setOnCheckedChangeListener { _, isChecked ->
            if (!suppressUsbSyncListener) {
                activePairing().setUsbPowerSyncEnabled(isChecked)
                renderUi()
            }
        }

        btnDeviceAdmin.setOnClickListener {
            if (UsbPowerDetector.isDeviceAdminActive(this)) {
                Toast.makeText(this, "Мгновенный сон экрана уже включён", Toast.LENGTH_SHORT).show()
            } else {
                val intent = Intent(DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN).apply {
                    putExtra(
                        DevicePolicyManager.EXTRA_DEVICE_ADMIN,
                        UsbPowerDetector.adminComponent(this@MainActivity),
                    )
                    putExtra(
                        DevicePolicyManager.EXTRA_ADD_EXPLANATION,
                        "Позволяет мгновенно гасить экран телефона, подключённого по USB, когда ПК выключается.",
                    )
                }
                runCatching { startActivity(intent) }
            }
        }

        btnOverlayPerm.setOnClickListener {
            runCatching {
                startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                        Uri.parse("package:$packageName"),
                    ),
                )
            }.onFailure {
                runCatching {
                    startActivity(
                        Intent(
                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.parse("package:$packageName"),
                        ),
                    )
                }
            }
        }

        btnScanQr.setOnClickListener {
            if (!CompanionService.isServiceRunning) {
                startCompanionService()
            }
            qrScannerLauncher.launch(Intent(this, QrScannerActivity::class.java))
        }

        btnOpenPanel.setOnClickListener {
            val pairing = activePairing()
            val url = pairing.lastPanelUrl()
                ?: pairing.lastPcHost()?.let { "http://$it:18768/" }
            if (url.isNullOrBlank()) {
                Toast.makeText(
                    this,
                    "Сначала отсканируй QR-код или нажми «Открыть панель» в Lumen на ПК",
                    Toast.LENGTH_LONG,
                ).show()
            } else {
                startActivity(
                    Intent(this, PanelWebActivity::class.java).putExtra(
                        PanelWebActivity.EXTRA_URL,
                        url,
                    ),
                )
            }
        }

        btnNewCode.setOnClickListener {
            activePairing().regeneratePairCode()
            renderUi()
        }

        btnUnpair.setOnClickListener {
            activePairing().unpair()
            boundService?.notifyPairingChanged()
            renderUi()
        }

        btnMinimize.setOnClickListener {
            if (!CompanionService.isServiceRunning) {
                startCompanionService()
            }
            moveTaskToBack(true)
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
        activePairing().setServiceEnabled(true)
        CompanionKeepAliveWorker.schedule(this)
        val intent = Intent(this, CompanionService::class.java)
        ContextCompat.startForegroundService(this, intent)
        if (!isBound) {
            isBound = bindService(intent, connection, Context.BIND_AUTO_CREATE)
        }
        renderUi()
    }

    private fun stopCompanionService() {
        activePairing().setServiceEnabled(false)
        CompanionKeepAliveWorker.cancel(this)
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
            Manifest.permission.CAMERA,
            Manifest.permission.RECORD_AUDIO,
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
        val ip = QrPairing.collectLocalIpv4s().firstOrNull()
        txtEndpoint.text = if (ip != null) "$ip:${CompanionService.HTTP_PORT}" else "Wi-Fi не подключён · порт ${CompanionService.HTTP_PORT}"

        if (running) {
            txtServiceBadge.text = "В фоне"
            txtServiceBadge.setTextColor(ContextCompat.getColor(this, R.color.lumen_ok))
            btnToggleService.text = "Остановить"
            btnMinimize.isEnabled = true
            txtBackgroundHint.text = "Служба активна в фоне и перезапустится автоматически при закрытии окна или перезагрузке."
        } else {
            txtServiceBadge.text = "Остановлена"
            txtServiceBadge.setTextColor(ContextCompat.getColor(this, R.color.lumen_muted))
            btnToggleService.text = "Запустить"
            btnMinimize.isEnabled = true
            txtBackgroundHint.text = "Фоновая служба остановлена. Нажми «Запустить», чтобы ПК мог подключаться к телефону."
        }

        val pairing = activePairing()
        suppressAutoOpenListener = true
        chkAutoOpenReceived.isChecked = pairing.autoOpenReceived()
        suppressAutoOpenListener = false
        suppressUsbSyncListener = true
        chkUsbPowerSync.isChecked = pairing.usbPowerSyncEnabled()
        suppressUsbSyncListener = false

        val usbNow = UsbPowerDetector.isUsbConnectedToPc(this)
        val adminOk = UsbPowerDetector.isDeviceAdminActive(this)
        val overlayOk = Settings.canDrawOverlays(this)
        txtUsbPowerStatus.text = if (usbNow) {
            "✓ Подключён к ПК по USB · при выключении ПК экран уснёт, при включении сразу откроется панель."
        } else {
            "Не по USB (Wi-Fi / батарея) · этот телефон в сон не уводится."
        }
        btnDeviceAdmin.text = if (adminOk) "✓ Мгновенный сон" else "Мгновенный сон"
        btnDeviceAdmin.setTextColor(
            ContextCompat.getColor(this, if (adminOk) R.color.lumen_ok else R.color.lumen_ink),
        )
        btnOverlayPerm.text = if (overlayOk) "✓ Поверх экрана" else "Поверх экрана"
        btnOverlayPerm.setTextColor(
            ContextCompat.getColor(this, if (overlayOk) R.color.lumen_ok else R.color.lumen_ink),
        )
        txtPairCode.text = PairingStore.formatPairCode(pairing.pairCode())
        if (pairing.isPaired()) {
            val hostLabel = pairing.pairedHostLabel() ?: "Lumen PC"
            txtPairHint.text = "Привязан ПК: $hostLabel. Код сохранён на телефоне и ПК. Отсканируй QR-код для перепривязки."
            btnScanQr.text = "Переподключить по QR-коду"
            btnUnpair.visibility = View.VISIBLE
        } else {
            txtPairHint.text = "Открой раздел «Телефон» в Lumen на ПК и отсканируй QR-код — код запомнится автоматически."
            btnScanQr.text = "Сканировать QR-код на ПК"
            btnUnpair.visibility = View.GONE
        }

        val cameraOk = hasPerm(Manifest.permission.CAMERA)
        val micOk = hasPerm(Manifest.permission.RECORD_AUDIO)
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
            "${mark(cameraOk)} Камера (QR-код и веб-камера для ПК)",
            "${mark(micOk)} Микрофон (передача голоса на ПК)",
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
}
