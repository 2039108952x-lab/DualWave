package io.dualwave.app

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import io.dualwave.app.data.DualWaveRepository
import io.dualwave.app.model.PairingUriParser
import io.dualwave.app.service.DualWaveForegroundService
import io.dualwave.app.service.KeepAliveHelper
import io.dualwave.app.ui.DualWaveScreen
import io.dualwave.app.ui.OfflineQrDecoder
import io.dualwave.app.ui.QrScannerOverlay
import io.dualwave.app.ui.ScanPhase
import io.dualwave.app.ui.theme.DualWaveTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {
    private lateinit var repo: DualWaveRepository
    private var showBackConfirm by mutableStateOf(false)
    private var selectedTab by mutableIntStateOf(0)
    private var bannerNotice by mutableStateOf<String?>(null)

    // Full-screen offline QR scanner state
    private var showQrScanner by mutableStateOf(false)
    private var hasCameraPermission by mutableStateOf(false)
    private var scanPhase by mutableStateOf(ScanPhase.SCANNING)
    private var scanTitle by mutableStateOf("对准任意设备的 DualWave 配对二维码")
    private var scanSubtitle by mutableStateOf("支持扫描电脑、手机或平板配对码，识别后自动加入音频房间")

    private val permissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { _ ->
        startServiceCompat(Intent(this, DualWaveForegroundService::class.java))
        repo.refreshKeepAliveStatus()
    }

    private val cameraPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        hasCameraPermission = granted
    }

    private val mediaProjectionLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == Activity.RESULT_OK && result.data != null) {
            val svcIntent = Intent(this, DualWaveForegroundService::class.java).apply {
                action = DualWaveForegroundService.ACTION_START_PROJECTION
                putExtra(DualWaveForegroundService.EXTRA_RESULT_CODE, result.resultCode)
                putExtra(DualWaveForegroundService.EXTRA_RESULT_DATA, result.data)
            }
            startServiceCompat(svcIntent)
        }
    }

    private val facPickerLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            contentResolver.openInputStream(uri)?.bufferedReader()?.use { reader ->
                repo.importFacText(reader.readText())
                showNotice("已导入 .fac 音效预设")
            }
        }
    }

    private val qrImagePickerLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        scanPhase = ScanPhase.CONNECTING
        scanTitle = "正在从相册图片解析二维码…"
        scanSubtitle = "本地离线 ZXing 解码中"
        lifecycleScope.launch {
            val text = withContext(Dispatchers.IO) {
                OfflineQrDecoder.decodeImageUri(this@MainActivity, uri)
            }
            if (text != null) {
                handleScannedQrText(text)
            } else {
                showScanError("图片中未识别到二维码", "请确认截图清晰包含完整的 DualWave 二维码")
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        repo = DualWaveRepository.get(this)
        hasCameraPermission = checkCameraPermission()

        val needed = mutableListOf(Manifest.permission.RECORD_AUDIO)
        if (Build.VERSION.SDK_INT >= 33) {
            needed += Manifest.permission.POST_NOTIFICATIONS
        }
        permissionLauncher.launch(needed.toTypedArray())

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (showQrScanner) {
                    closeQrScanner()
                    return
                }
                val p = repo.preferences.value
                if (p.rememberBackChoice) {
                    executeBackAction(p.backAction)
                } else {
                    showBackConfirm = true
                }
            }
        })

        setContent {
            val prefs by repo.preferences.collectAsState()
            DualWaveTheme(
                colorSchemePref = prefs.colorScheme,
                uiStylePref = prefs.uiStyle,
            ) {
                Box(modifier = Modifier.fillMaxSize()) {
                    DualWaveScreen(
                        repo = repo,
                        selectedTab = selectedTab,
                        onSelectTab = { selectedTab = it },
                        noticeMessage = bannerNotice,
                        onDismissNotice = { bannerNotice = null },
                        showBackConfirm = showBackConfirm,
                        onDismissBackConfirm = { showBackConfirm = false },
                        onConfirmBackAction = { action, remember ->
                            showBackConfirm = false
                            repo.updatePreferences(
                                repo.preferences.value.copy(
                                    backAction = action,
                                    rememberBackChoice = remember,
                                )
                            )
                            executeBackAction(action)
                        },
                        onOpenQrScanner = { openQrScanner() },
                        onRequestMediaProjection = {
                            val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                            mediaProjectionLauncher.launch(mpm.createScreenCaptureIntent())
                        },
                        onPickFacFile = {
                            facPickerLauncher.launch(arrayOf("*/*"))
                        },
                        onRequestBatteryWhitelist = {
                            requestBatteryOptimizationWhitelist()
                        },
                        onOpenAppSettings = {
                            try {
                                startActivity(KeepAliveHelper.buildAppDetailsIntent(this@MainActivity))
                            } catch (_: Throwable) {
                            }
                        },
                    )

                    if (showQrScanner) {
                        QrScannerOverlay(
                            hasCameraPermission = hasCameraPermission,
                            phase = scanPhase,
                            statusTitle = scanTitle,
                            statusSubtitle = scanSubtitle,
                            onRequestCameraPermission = {
                                cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
                            },
                            onPickAlbumQr = {
                                qrImagePickerLauncher.launch("image/*")
                            },
                            onQrDecoded = { text -> handleScannedQrText(text) },
                            onClose = { closeQrScanner() },
                        )
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        hasCameraPermission = checkCameraPermission()
        if (::repo.isInitialized) {
            repo.refreshKeepAliveStatus()
        }
    }

    private fun checkCameraPermission(): Boolean {
        return ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) ==
            PackageManager.PERMISSION_GRANTED
    }

    private fun openQrScanner() {
        hasCameraPermission = checkCameraPermission()
        scanPhase = ScanPhase.SCANNING
        scanTitle = "对准任意设备的 DualWave 配对二维码"
        scanSubtitle = "支持扫描电脑、手机或平板配对码，识别后自动加入音频房间"
        showQrScanner = true
        if (!hasCameraPermission) {
            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    private fun closeQrScanner() {
        showQrScanner = false
        scanPhase = ScanPhase.SCANNING
    }

    private fun showNotice(msg: String) {
        bannerNotice = msg
        lifecycleScope.launch {
            delay(3200)
            if (bannerNotice == msg) {
                bannerNotice = null
            }
        }
    }

    private fun showScanError(title: String, sub: String) {
        scanPhase = ScanPhase.ERROR
        scanTitle = title
        scanSubtitle = sub
        lifecycleScope.launch {
            delay(2000)
            if (showQrScanner && scanPhase == ScanPhase.ERROR) {
                scanPhase = ScanPhase.SCANNING
                scanTitle = "对准任意设备的 DualWave 配对二维码"
                scanSubtitle = "请重新对准二维码或从相册选图"
            }
        }
    }

    private fun handleScannedQrText(rawText: String) {
        val parsed = PairingUriParser.parse(rawText.trim())
        if (parsed == null) {
            showScanError("非 DualWave 配对二维码", "请扫描另一台设备（电脑 / 手机 / 平板）显示的配对二维码")
            return
        }
        if (parsed.protocolVersion != PairingUriParser.PROTOCOL_VERSION) {
            showScanError(
                "对端为旧版 DualWave（v${parsed.protocolVersion}）",
                "请先将该设备升级至 DualWave v2.0.0 后再配对",
            )
            return
        }
        scanPhase = ScanPhase.CONNECTING
        scanTitle = "✓ 识别到 ${parsed.deviceName} (${parsed.ip})"
        scanSubtitle = "正在 X25519 加密握手并加入音频房间…"

        lifecycleScope.launch {
            val res = repo.pairLanAsync(parsed.ip, parsed.port, parsed.pubkeyHex, parsed.pin)
            if (res.isSuccess) {
                scanPhase = ScanPhase.SUCCESS
                scanTitle = "✓ 配对成功！已连接 ${parsed.deviceName}"
                scanSubtitle = "加密无损音频通道已就绪，正在返回中枢…"
                delay(520)
                showQrScanner = false
                selectedTab = 0
                showNotice("✓ 扫码直连成功：已连接 ${parsed.deviceName}")
            } else {
                val errMsg = res.exceptionOrNull()?.message ?: "连接超时"
                showScanError(
                    "连接 ${parsed.deviceName} 失败",
                    "请确认两台设备同连一个 Wi-Fi 且对方 DualWave 正在运行（$errMsg）",
                )
            }
        }
    }

    private fun executeBackAction(action: String) {
        if (action == "exit") {
            val stopIntent = Intent(this, DualWaveForegroundService::class.java).apply {
                this.action = DualWaveForegroundService.ACTION_STOP
            }
            startService(stopIntent)
            finishAndRemoveTask()
        } else {
            moveTaskToBack(true)
        }
    }

    private fun requestBatteryOptimizationWhitelist() {
        if (KeepAliveHelper.isIgnoringBatteryOptimizations(this)) {
            repo.refreshKeepAliveStatus()
            return
        }
        try {
            startActivity(KeepAliveHelper.buildRequestBatteryWhitelistIntent(this))
        } catch (_: Throwable) {
            try {
                startActivity(KeepAliveHelper.buildBatterySettingsFallbackIntent())
            } catch (_: Throwable) {
            }
        }
    }

    private fun startServiceCompat(intent: Intent) {
        ContextCompat.startForegroundService(this, intent)
    }
}
