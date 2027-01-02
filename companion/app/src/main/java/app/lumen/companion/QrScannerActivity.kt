package app.lumen.companion

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.view.View
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.OptIn
import androidx.appcompat.app.AppCompatActivity
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.android.material.button.MaterialButton
import com.google.mlkit.vision.barcode.BarcodeScanner
import com.google.mlkit.vision.barcode.BarcodeScannerOptions
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.common.InputImage
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

class QrScannerActivity : AppCompatActivity() {

    private lateinit var previewView: PreviewView
    private lateinit var txtScanStatus: TextView
    private lateinit var btnCloseScanner: MaterialButton
    private lateinit var btnTorch: MaterialButton
    private lateinit var btnRetryScan: MaterialButton

    private lateinit var cameraExecutor: ExecutorService
    private lateinit var barcodeScanner: BarcodeScanner
    private var camera: Camera? = null
    private var torchEnabled = false
    private val handlingQr = AtomicBoolean(false)

    private val cameraPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            startCamera()
        } else {
            txtScanStatus.text = "Нужен доступ к камере для сканирования QR-кода Lumen"
            btnRetryScan.visibility = View.VISIBLE
            btnRetryScan.text = "Выдать доступ"
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            isAppearanceLightStatusBars = false
            isAppearanceLightNavigationBars = false
        }
        setContentView(R.layout.activity_qr_scanner)

        val topBar = findViewById<View>(R.id.topBar)
        val bottomBar = findViewById<View>(R.id.bottomBar)
        val topPad = topBar.paddingTop
        val bottomPad = bottomBar.paddingBottom
        ViewCompat.setOnApplyWindowInsetsListener(findViewById(R.id.scannerRoot)) { _, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout(),
            )
            topBar.setPadding(topBar.paddingLeft, topPad + bars.top, topBar.paddingRight, topBar.paddingBottom)
            bottomBar.setPadding(bottomBar.paddingLeft, bottomBar.paddingTop, bottomBar.paddingRight, bottomPad + bars.bottom)
            insets
        }

        previewView = findViewById(R.id.previewView)
        txtScanStatus = findViewById(R.id.txtScanStatus)
        btnCloseScanner = findViewById(R.id.btnCloseScanner)
        btnTorch = findViewById(R.id.btnTorch)
        btnRetryScan = findViewById(R.id.btnRetryScan)

        cameraExecutor = Executors.newSingleThreadExecutor()
        val options = BarcodeScannerOptions.Builder()
            .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
            .build()
        barcodeScanner = BarcodeScanning.getClient(options)

        btnCloseScanner.setOnClickListener {
            setResult(RESULT_CANCELED)
            finish()
        }

        btnTorch.setOnClickListener {
            val ctrl = camera?.cameraControl ?: return@setOnClickListener
            torchEnabled = !torchEnabled
            ctrl.enableTorch(torchEnabled)
            btnTorch.text = if (torchEnabled) "Выкл" else "Свет"
        }

        btnRetryScan.setOnClickListener {
            if (!hasCameraPerm()) {
                cameraPermLauncher.launch(Manifest.permission.CAMERA)
                return@setOnClickListener
            }
            btnRetryScan.visibility = View.GONE
            txtScanStatus.text = "Наведи камеру на QR-код в разделе «Телефон» в Lumen на ПК"
            handlingQr.set(false)
        }

        if (hasCameraPerm()) {
            startCamera()
        } else {
            cameraPermLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    override fun onDestroy() {
        runCatching { barcodeScanner.close() }
        cameraExecutor.shutdown()
        super.onDestroy()
    }

    private fun hasCameraPerm(): Boolean =
        ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) ==
            PackageManager.PERMISSION_GRANTED

    private fun startCamera() {
        val future = ProcessCameraProvider.getInstance(this)
        future.addListener({
            val provider = runCatching { future.get() }.getOrNull() ?: return@addListener
            val preview = Preview.Builder().build().also {
                it.surfaceProvider = previewView.surfaceProvider
            }
            val analysis = ImageAnalysis.Builder()
                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                .build()
                .also {
                    it.setAnalyzer(cameraExecutor) { proxy -> analyzeImage(proxy) }
                }

            runCatching {
                provider.unbindAll()
                camera = provider.bindToLifecycle(
                    this,
                    CameraSelector.DEFAULT_BACK_CAMERA,
                    preview,
                    analysis,
                )
            }.onFailure { err ->
                txtScanStatus.text = "Не удалось открыть камеру: ${err.message ?: "ошибка"}"
            }
        }, ContextCompat.getMainExecutor(this))
    }

    @OptIn(ExperimentalGetImage::class)
    private fun analyzeImage(imageProxy: ImageProxy) {
        if (handlingQr.get()) {
            imageProxy.close()
            return
        }
        val mediaImage = imageProxy.image
        if (mediaImage == null) {
            imageProxy.close()
            return
        }
        val input = InputImage.fromMediaImage(mediaImage, imageProxy.imageInfo.rotationDegrees)
        barcodeScanner.process(input)
            .addOnSuccessListener { barcodes ->
                if (handlingQr.get()) return@addOnSuccessListener
                for (barcode in barcodes) {
                    val raw = barcode.rawValue ?: continue
                    val trimmed = raw.trim()
                    if ((trimmed.startsWith("http://") || trimmed.startsWith("https://")) && trimmed.contains(":18768")) {
                        if (handlingQr.compareAndSet(false, true)) {
                            PairingStore(this).setLastPanelUrl(trimmed)
                            runOnUiThread {
                                startActivity(
                                    Intent(this, PanelWebActivity::class.java).putExtra(
                                        PanelWebActivity.EXTRA_URL,
                                        trimmed,
                                    ),
                                )
                                finish()
                            }
                            break
                        }
                    }
                    val payload = QrPairing.parsePayload(trimmed) ?: continue
                    if (handlingQr.compareAndSet(false, true)) {
                        handleQrPayload(payload)
                        break
                    }
                }
            }
            .addOnCompleteListener {
                imageProxy.close()
            }
    }

    private fun handleQrPayload(payload: QrPairing.QrPayload) {
        runOnUiThread {
            btnRetryScan.visibility = View.GONE
            txtScanStatus.text = "Найден ПК ${payload.pcName} · подключаюсь…"
        }

        val svcIntent = Intent(this, CompanionService::class.java)
        runCatching { ContextCompat.startForegroundService(this, svcIntent) }

        Thread({
            val service = CompanionService.activeInstance
            val pairing = service?.pairing ?: PairingStore(this)
            val result = QrPairing.pairWithPc(
                pairing = pairing,
                payload = payload,
                onStatus = { msg -> runOnUiThread { txtScanStatus.text = msg } },
                onStartUdpFallback = { code, hosts ->
                    CompanionService.activeInstance?.startQrUdpFallback(code, hosts)
                },
                onClearUdpFallback = {
                    CompanionService.activeInstance?.clearQrUdpFallback()
                },
                onPairedUiSync = {
                    CompanionService.activeInstance?.notifyPairingChanged()
                },
            )

            runOnUiThread {
                when (result) {
                    is QrPairing.PairResult.Success -> {
                        val out = Intent().putExtra(EXTRA_PC_NAME, result.pcName)
                        setResult(RESULT_OK, out)
                        finish()
                    }
                    is QrPairing.PairResult.Error -> {
                        txtScanStatus.text = result.message
                        btnRetryScan.text = "Сканировать снова"
                        btnRetryScan.visibility = View.VISIBLE
                    }
                }
            }
        }, "lumen-qr-pair").start()
    }

    companion object {
        const val EXTRA_PC_NAME = "pc_name"
    }
}
