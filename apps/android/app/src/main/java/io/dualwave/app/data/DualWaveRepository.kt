package io.dualwave.app.data

import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjection
import android.os.Build
import androidx.core.content.ContextCompat
import io.dualwave.app.audio.ConnectedHeadphone
import io.dualwave.app.audio.HeadphoneWatcher
import io.dualwave.app.audio.MediaProjectionCapture
import io.dualwave.app.audio.RemoteMediaController
import io.dualwave.app.audio.SystemEqBridge
import io.dualwave.app.model.ArbiterConfigDto
import io.dualwave.app.model.DspSettingsDto
import io.dualwave.app.model.MobileSnapshotDto
import io.dualwave.app.model.MobileTelemetryDto
import io.dualwave.app.nativebridge.NativeBridge
import io.dualwave.app.service.DualWaveForegroundService
import io.dualwave.app.service.KeepAliveHelper
import io.dualwave.app.shizuku.ShizukuCaptureController
import io.dualwave.app.shizuku.ShizukuStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * Process-wide singleton coordinator connecting Rust `libdualwave_ffi.so` (v2 multi-device Star),
 * C++ Oboe Hub player, MediaProjection / Shizuku Source capturers, HeadphoneWatcher, and Compose UI.
 */
class DualWaveRepository private constructor(context: Context) {
    private val appContext = context.applicationContext
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
    private val prefsStore = MobilePrefsStore(appContext)

    private var nativePtr: Long = 0L
    private val systemEq = SystemEqBridge()
    private val mediaCtrl = RemoteMediaController(appContext)
    private val mpCapture = MediaProjectionCapture { pcm, frames, sr, ch ->
        if (nativePtr != 0L) {
            NativeBridge.nativePushSourceCapture(nativePtr, pcm, frames, sr, ch)
        }
    }
    private val shizukuCtrl = ShizukuCaptureController(
        onPcm = { pcm, frames, sr, ch ->
            if (nativePtr != 0L) {
                NativeBridge.nativePushSourceCapture(nativePtr, pcm, frames, sr, ch)
            }
        },
        onStatusChanged = { st -> _shizukuStatus.value = st },
    )

    private val _snapshot = MutableStateFlow(MobileSnapshotDto())
    val snapshot: StateFlow<MobileSnapshotDto> = _snapshot.asStateFlow()

    private val _telemetry = MutableStateFlow(MobileTelemetryDto())
    val telemetry: StateFlow<MobileTelemetryDto> = _telemetry.asStateFlow()

    private val _headphone = MutableStateFlow<ConnectedHeadphone?>(null)
    val headphone: StateFlow<ConnectedHeadphone?> = _headphone.asStateFlow()

    private val _shizukuStatus = MutableStateFlow(ShizukuStatus.NOT_INSTALLED_OR_STOPPED)
    val shizukuStatus: StateFlow<ShizukuStatus> = _shizukuStatus.asStateFlow()

    private val _captureActive = MutableStateFlow(false)
    val captureActive: StateFlow<Boolean> = _captureActive.asStateFlow()

    private val _lastError = MutableStateFlow<String?>(null)
    val lastError: StateFlow<String?> = _lastError.asStateFlow()

    private val _preferences = MutableStateFlow(prefsStore.load())
    val preferences: StateFlow<MobilePreferences> = _preferences.asStateFlow()

    private val _batteryWhitelisted =
        MutableStateFlow(KeepAliveHelper.isIgnoringBatteryOptimizations(appContext))
    val batteryWhitelisted: StateFlow<Boolean> = _batteryWhitelisted.asStateFlow()

    private val _syncNotice = MutableStateFlow<String?>(null)
    val syncNotice: StateFlow<String?> = _syncNotice.asStateFlow()

    private val _syncFlashEvent = MutableStateFlow(0L to "")
    val syncFlashEvent: StateFlow<Pair<Long, String>> = _syncFlashEvent.asStateFlow()

    @Volatile private var lastTelemetryStateRev: Long = -1L
    @Volatile private var lastRemoteSyncRev: Long = -1L
    @Volatile private var lastConnectedCount: Int = -1
    @Volatile private var lastHubOffline: Boolean = false
    @Volatile private var lastHubReconnectSec: Int = 0
    @Volatile private var headphoneInitialized: Boolean = false

    private val headphoneWatcher = HeadphoneWatcher(appContext) { hp ->
        val hadHeadphone = _headphone.value != null
        val isRealTransition = headphoneInitialized
        headphoneInitialized = true
        _headphone.value = hp
        if (nativePtr != 0L) {
            val payload = buildJsonObject {
                put("cmd", "on_headphone_changed")
                if (hp != null) {
                    put("headphone_id", hp.id)
                    put("headphone_name", hp.name)
                }
            }.toString()
            dispatchSnapshotCommand(payload)

            val snap = _snapshot.value
            if (isRealTransition && _preferences.value.autoSwitchHubOnHeadphone && snap.connectedCount > 0) {
                if (hp != null && !hadHeadphone && snap.hubDeviceId != snap.localDeviceId) {
                    // Headphone plugged in on this device -> pull room Hub over seamlessly!
                    setHubDevice(snap.localDeviceId)
                } else if (hp == null && hadHeadphone && snap.hubDeviceId == snap.localDeviceId) {
                    // Headphone unplugged -> hand off to the other device in a 2-device room.
                    val other = snap.roomMembers.firstOrNull {
                        it.deviceId != snap.localDeviceId && it.online
                    }
                    if (other != null && snap.roomMembers.size == 2) {
                        setHubDevice(other.deviceId)
                    }
                }
            }
        }
    }

    init {
        val deviceName = "${Build.BRAND.uppercase()} ${Build.MODEL}"
        val dataDir = appContext.filesDir.absolutePath
        nativePtr = NativeBridge.nativeCreate(deviceName, dataDir)
        val isTablet = appContext.resources.configuration.smallestScreenWidthDp >= 600
        if (nativePtr != 0L && isTablet) {
            NativeBridge.nativeCommandJson(
                nativePtr,
                """{"cmd":"set_platform","platform":"android_tablet"}""",
            )
        }
        headphoneWatcher.start()
        _shizukuStatus.value = shizukuCtrl.currentStatus()
        refreshSnapshot()
    }

    private fun dispatchSnapshotCommand(cmdJson: String): MobileSnapshotDto? {
        if (nativePtr == 0L) return null
        val resp = NativeBridge.nativeCommandJson(nativePtr, cmdJson)
        if (resp.contains("\"error\"")) {
            _lastError.value = resp
            return null
        }
        _lastError.value = null
        return try {
            val snap = json.decodeFromString<MobileSnapshotDto>(resp)
            _snapshot.value = snap
            if (snap.role == "hub" && snap.connectedCount > 0 && _preferences.value.enableSystemEq) {
                systemEq.apply(snap.dsp)
            } else if (!_preferences.value.enableSystemEq) {
                systemEq.release()
            }
            snap
        } catch (e: Throwable) {
            _lastError.value = e.message
            null
        }
    }

    fun refreshSnapshot() {
        dispatchSnapshotCommand("""{"cmd":"get_snapshot"}""")
        _shizukuStatus.value = shizukuCtrl.currentStatus()
        refreshKeepAliveStatus()
    }

    fun refreshKeepAliveStatus() {
        _batteryWhitelisted.value = KeepAliveHelper.isIgnoringBatteryOptimizations(appContext)
    }

    fun updatePreferences(next: MobilePreferences) {
        val prev = _preferences.value
        _preferences.value = next
        prefsStore.save(next)
        if (prev.enableSystemEq != next.enableSystemEq) {
            val snap = _snapshot.value
            if (next.enableSystemEq && snap.role == "hub" && snap.connectedCount > 0) {
                systemEq.apply(snap.dsp)
            } else if (!next.enableSystemEq) {
                systemEq.release()
            }
        }
        if (prev.keepAliveLocksEnabled != next.keepAliveLocksEnabled) {
            try {
                val intent = Intent(appContext, DualWaveForegroundService::class.java).apply {
                    action = DualWaveForegroundService.ACTION_REFRESH_LOCKS
                }
                ContextCompat.startForegroundService(appContext, intent)
            } catch (_: Throwable) {
            }
        }
    }

    private fun applyRoleAudioSideEffects(snap: MobileSnapshotDto) {
        if (snap.connectedCount > 0 && snap.role == "hub") {
            stopSourceCapture()
            if (nativePtr != 0L) NativeBridge.nativeStartHubOutput(nativePtr)
            if (_preferences.value.enableSystemEq) {
                systemEq.apply(snap.dsp)
            }
        } else {
            if (nativePtr != 0L) NativeBridge.nativeStopHubOutput(nativePtr)
            systemEq.release()
            if (snap.connectedCount == 0) {
                stopSourceCapture()
            }
        }
    }

    fun clearSyncNotice() {
        _syncNotice.value = null
    }

    fun pollTelemetryAndRemoteControl() {
        if (nativePtr == 0L) return
        if (NativeBridge.nativePollRemotePause(nativePtr)) {
            mediaCtrl.pauseLocalMedia()
        }
        val resp = NativeBridge.nativeCommandJson(nativePtr, """{"cmd":"get_telemetry"}""")
        val tele = try {
            json.decodeFromString<MobileTelemetryDto>(resp)
        } catch (_: Throwable) {
            return
        }
        _telemetry.value = tele

        val revChanged = lastTelemetryStateRev != -1L && tele.stateRev != lastTelemetryStateRev
        val remoteChanged =
            (lastRemoteSyncRev != -1L && tele.remoteSyncRev != lastRemoteSyncRev) ||
                (lastRemoteSyncRev == -1L && tele.remoteSyncRev > 0L)
        val connChanged = lastConnectedCount != -1 && tele.connectedCount != lastConnectedCount
        val offlineChanged =
            tele.hubOffline != lastHubOffline ||
                (tele.hubOffline && tele.hubReconnectSec != lastHubReconnectSec)

        lastTelemetryStateRev = tele.stateRev
        lastRemoteSyncRev = tele.remoteSyncRev
        lastConnectedCount = tele.connectedCount
        lastHubOffline = tele.hubOffline
        lastHubReconnectSec = tele.hubReconnectSec

        if (revChanged || remoteChanged || connChanged || offlineChanged) {
            val prevRole = _snapshot.value.role
            val prevCount = _snapshot.value.connectedCount
            val fresh = dispatchSnapshotCommand("""{"cmd":"get_snapshot"}""")
            if (fresh != null && (fresh.role != prevRole || (fresh.connectedCount > 0) != (prevCount > 0))) {
                applyRoleAudioSideEffects(fresh)
            }
            if (remoteChanged) {
                _syncFlashEvent.value = tele.remoteSyncRev to (tele.lastSyncKind ?: "room_sync")
                val note = tele.lastSyncNote
                if (!note.isNullOrBlank()) {
                    _syncNotice.value = note
                }
            }
        }
    }

    fun setPower(power: Boolean) {
        dispatchSnapshotCommand("""{"cmd":"set_power","power":$power}""")
    }

    fun setHubDevice(deviceId: Long) {
        val snap = dispatchSnapshotCommand("""{"cmd":"set_hub_device","device_id":$deviceId}""") ?: return
        applyRoleAudioSideEffects(snap)
    }

    fun takeoverAsHub() {
        val snap = dispatchSnapshotCommand("""{"cmd":"takeover_as_hub"}""") ?: return
        applyRoleAudioSideEffects(snap)
    }

    fun setRole(role: String) {
        val snap = dispatchSnapshotCommand("""{"cmd":"set_role","role":"$role"}""") ?: return
        applyRoleAudioSideEffects(snap)
    }

    fun setMode(mode: String) {
        dispatchSnapshotCommand("""{"cmd":"set_mode","mode":"$mode"}""")
    }

    fun toggleMode() {
        val next =
            if (_snapshot.value.arbiter.mode == "exclusive") "simultaneous_mix" else "exclusive"
        setMode(next)
    }

    fun setArbiterConfig(config: ArbiterConfigDto) {
        val body = json.encodeToString(config)
        dispatchSnapshotCommand("""{"cmd":"set_arbiter_config","config":$body}""")
    }

    fun setDspSettings(settings: DspSettingsDto) {
        val body = json.encodeToString(settings)
        dispatchSnapshotCommand("""{"cmd":"set_dsp_settings","settings":$body}""")
    }

    fun selectPreset(name: String) {
        val payload = buildJsonObject {
            put("cmd", "select_preset")
            put("name", name)
        }.toString()
        dispatchSnapshotCommand(payload)
    }

    fun bindCurrentHeadphone(presetName: String) {
        val hp = _headphone.value ?: return
        val payload = buildJsonObject {
            put("cmd", "bind_headphone")
            put("headphone_id", hp.id)
            put("preset_name", presetName)
        }.toString()
        dispatchSnapshotCommand(payload)
    }

    fun importFacText(content: String) {
        val payload = buildJsonObject {
            put("cmd", "import_fac_text")
            put("content", content)
        }.toString()
        dispatchSnapshotCommand(payload)
    }

    fun setMemberVolume(deviceId: Long, gain: Float, muted: Boolean) {
        val payload = buildJsonObject {
            put("cmd", "set_member_volume")
            put("device_id", deviceId)
            put("gain", gain)
            put("muted", muted)
        }.toString()
        dispatchSnapshotCommand(payload)
    }

    fun setChannelVolume(isLocal: Boolean, gain: Float, muted: Boolean) {
        val payload = buildJsonObject {
            put("cmd", "set_channel_volume")
            put("is_local", isLocal)
            put("gain", gain)
            put("muted", muted)
        }.toString()
        dispatchSnapshotCommand(payload)
    }

    fun forceActiveMember(deviceId: Long) {
        dispatchSnapshotCommand("""{"cmd":"force_active_member","device_id":$deviceId}""")
    }

    fun renameDevice(deviceId: Long, name: String) {
        val payload = buildJsonObject {
            put("cmd", "rename_device")
            put("device_id", deviceId)
            put("name", name)
        }.toString()
        dispatchSnapshotCommand(payload)
    }

    fun setLatencyTier(tier: String) {
        dispatchSnapshotCommand("""{"cmd":"set_latency_tier","tier":"$tier"}""")
    }

    fun rotatePin() {
        dispatchSnapshotCommand("""{"cmd":"rotate_pin"}""")
    }

    fun clearError() {
        _lastError.value = null
    }

    fun pairLan(ip: String, port: Int, pubkeyHex: String, pin: String): MobileSnapshotDto? {
        val payload = buildJsonObject {
            put("cmd", "pair_lan")
            put("ip", ip)
            put("port", port)
            put("pubkey_hex", pubkeyHex)
            put("pin", pin)
        }.toString()
        return dispatchSnapshotCommand(payload)
    }

    suspend fun pairLanAsync(
        ip: String,
        port: Int,
        pubkeyHex: String,
        pin: String,
    ): Result<MobileSnapshotDto> = withContext(Dispatchers.IO) {
        val snap = pairLan(ip, port, pubkeyHex, pin)
        if (snap != null) {
            Result.success(snap)
        } else {
            Result.failure(IllegalStateException(_lastError.value ?: "配对握手失败，请确认与目标设备同连一个局域网"))
        }
    }

    suspend fun pairUriAsync(uri: String): Result<MobileSnapshotDto> = withContext(Dispatchers.IO) {
        val payload = buildJsonObject {
            put("cmd", "pair_uri")
            put("uri", uri)
        }.toString()
        val snap = dispatchSnapshotCommand(payload)
        if (snap != null) {
            Result.success(snap)
        } else {
            Result.failure(IllegalStateException(_lastError.value ?: "配对链接无效或握手超时"))
        }
    }

    fun connectUsb(hostPubkeyHex: String? = null, pin: String? = null): MobileSnapshotDto? {
        val payload = buildJsonObject {
            put("cmd", "connect_usb")
            if (!hostPubkeyHex.isNullOrBlank()) put("host_pubkey_hex", hostPubkeyHex)
            if (!pin.isNullOrBlank()) put("pin", pin)
        }.toString()
        return dispatchSnapshotCommand(payload)
    }

    suspend fun connectUsbAsync(
        hostPubkeyHex: String? = null,
        pin: String? = null,
    ): Result<MobileSnapshotDto> = withContext(Dispatchers.IO) {
        val snap = connectUsb(hostPubkeyHex, pin)
        if (snap != null) {
            Result.success(snap)
        } else {
            Result.failure(
                IllegalStateException(_lastError.value ?: "USB 隧道未就绪，请先在电脑端点击「启用 USB 隧道」")
            )
        }
    }

    suspend fun reconnectTrustedAsync(
        ip: String,
        port: Int,
        usb: Boolean = false,
    ): Result<MobileSnapshotDto> = withContext(Dispatchers.IO) {
        val payload = buildJsonObject {
            put("cmd", "reconnect_trusted")
            put("ip", ip)
            put("port", port)
            put("usb", usb)
        }.toString()
        val snap = dispatchSnapshotCommand(payload)
        if (snap != null) {
            Result.success(snap)
        } else {
            Result.failure(IllegalStateException(_lastError.value ?: "快速重连失败，请扫码或输入 6 位配对码"))
        }
    }

    fun disconnectMember(deviceId: Long) {
        val snap = dispatchSnapshotCommand("""{"cmd":"disconnect_member","device_id":$deviceId}""")
        if (snap != null) applyRoleAudioSideEffects(snap)
    }

    fun disconnect() {
        val snap = dispatchSnapshotCommand("""{"cmd":"disconnect"}""")
        if (snap != null) applyRoleAudioSideEffects(snap)
    }

    fun startMediaProjectionCapture(projection: MediaProjection): Boolean {
        val ok = mpCapture.start(projection)
        _captureActive.value = ok
        return ok
    }

    fun startShizukuCapture(): Boolean {
        val ok = shizukuCtrl.startEnhancedCapture()
        if (ok) _captureActive.value = true
        return ok
    }

    fun requestShizukuPermission() {
        shizukuCtrl.requestPermission()
    }

    fun stopSourceCapture() {
        mpCapture.stop()
        shizukuCtrl.stopEnhancedCapture()
        _captureActive.value = false
    }

    fun shutdown() {
        stopSourceCapture()
        headphoneWatcher.stop()
        systemEq.release()
        if (nativePtr != 0L) {
            NativeBridge.nativeDestroy(nativePtr)
            nativePtr = 0L
        }
    }

    companion object {
        @Volatile
        private var instance: DualWaveRepository? = null

        fun get(context: Context): DualWaveRepository {
            return instance ?: synchronized(this) {
                instance ?: DualWaveRepository(context).also { instance = it }
            }
        }
    }
}
