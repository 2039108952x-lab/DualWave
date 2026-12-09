package io.dualwave.app.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class DuckingConfigDto(
    val enabled: Boolean = false,
    @SerialName("trigger_device_id") val triggerDeviceId: Long? = null,
    @SerialName("duck_gain") val duckGain: Float = 0.30f,
    @SerialName("attack_ms") val attackMs: Int = 60,
    @SerialName("hold_ms") val holdMs: Int = 1000,
    @SerialName("release_ms") val releaseMs: Int = 450,
)

@Serializable
data class ArbiterConfigDto(
    val mode: String = "exclusive",
    val policy: kotlinx.serialization.json.JsonElement? = null,
    @SerialName("noise_floor_db") val noiseFloorDb: Float = -48f,
    @SerialName("debounce_ms") val debounceMs: Int = 350,
    @SerialName("release_ms") val releaseMs: Int = 1800,
    @SerialName("auto_pause_displaced") val autoPauseDisplaced: Boolean = true,
    val ducking: DuckingConfigDto = DuckingConfigDto(),
)

@Serializable
data class DspSettingsDto(
    val power: Boolean = true,
    @SerialName("true_bypass_when_off") val trueBypassWhenOff: Boolean = true,
    @SerialName("eq_enabled") val eqEnabled: Boolean = true,
    @SerialName("num_bands") val numBands: String = "Bands10",
    @SerialName("band_freqs_hz") val bandFreqsHz: List<Float> = listOf(
        62.5f, 115.734f, 214.311f, 396.85f, 734.867f, 1360.79f, 2519.84f, 4666.12f, 8640.48f, 16000f
    ),
    @SerialName("band_gains_db") val bandGainsDb: List<Float> = List(10) { 0f },
    @SerialName("filter_q") val filterQ: Float = 1.0f,
    @SerialName("master_gain_db") val masterGainDb: Float = 0f,
    @SerialName("balance_db") val balanceDb: Float = 0f,
    @SerialName("normalization_db") val normalizationDb: Float = 0f,
    @SerialName("volume_leveling") val volumeLeveling: Float = 0f,
    val clarity: Float = 0f,
    val ambience: Float = 0f,
    val surround: Float = 0f,
    @SerialName("dynamic_boost") val dynamicBoost: Float = 0f,
    @SerialName("bass_boost") val bassBoost: Float = 0f,
)

@Serializable
data class RoomMemberDto(
    @SerialName("device_id") val deviceId: Long,
    @SerialName("device_name") val deviceName: String,
    val platform: String = "android",
    val role: String = "source",
    val transport: String = "lan_wifi",
    @SerialName("lan_ip") val lanIp: String = "",
    @SerialName("ctrl_port") val ctrlPort: Int = 47881,
    @SerialName("pubkey_hex") val pubkeyHex: String = "",
    val volume: Float = 1.0f,
    val muted: Boolean = false,
    val online: Boolean = true,
)

@Serializable
data class DiscoveredPeerDto(
    @SerialName("device_id") val deviceId: Long,
    @SerialName("device_name") val deviceName: String,
    val platform: String,
    val ip: String,
    @SerialName("ctrl_port") val ctrlPort: Int,
    @SerialName("pubkey_hex") val pubkeyHex: String,
    val role: String,
)

@Serializable
data class MobileSnapshotDto(
    @SerialName("local_device_id") val localDeviceId: Long = 0,
    @SerialName("local_device_name") val localDeviceName: String = "Android",
    @SerialName("local_platform") val localPlatform: String = "android",
    @SerialName("local_lan_ip") val localLanIp: String = "0.0.0.0",
    @SerialName("ctrl_port") val ctrlPort: Int = 47881,
    @SerialName("pairing_pin") val pairingPin: String = "000000",
    @SerialName("qr_uri") val qrUri: String = "",
    val role: String = "hub",
    @SerialName("latency_tier") val latencyTier: String = "balanced",
    val dsp: DspSettingsDto = DspSettingsDto(),
    val arbiter: ArbiterConfigDto = ArbiterConfigDto(),
    @SerialName("selected_preset") val selectedPreset: String = "Default",
    val presets: List<String> = listOf("Default", "General", "Music"),
    @SerialName("headphone_bindings") val headphoneBindings: Map<String, String> = emptyMap(),
    @SerialName("connected_peer_id") val connectedPeerId: Long? = null,
    @SerialName("connected_peer_name") val connectedPeerName: String? = null,
    @SerialName("transport_kind") val transportKind: String? = null,
    @SerialName("hub_device_id") val hubDeviceId: Long = 0,
    @SerialName("room_members") val roomMembers: List<RoomMemberDto> = emptyList(),
    @SerialName("connected_count") val connectedCount: Int = 0,
    @SerialName("max_room_members") val maxRoomMembers: Int = 6,
    @SerialName("hub_offline") val hubOffline: Boolean = false,
    @SerialName("hub_reconnect_sec") val hubReconnectSec: Int = 0,
    @SerialName("discovered_peers") val discoveredPeers: List<DiscoveredPeerDto> = emptyList(),
    @SerialName("local_rms_db") val localRmsDb: Float = -100f,
    @SerialName("remote_rms_db") val remoteRmsDb: Float = -100f,
    @SerialName("active_exclusive_device") val activeExclusiveDevice: Long? = null,
    @SerialName("local_volume") val localVolume: Float = 1f,
    @SerialName("local_muted") val localMuted: Boolean = false,
    @SerialName("remote_volume") val remoteVolume: Float = 1f,
    @SerialName("remote_muted") val remoteMuted: Boolean = false,
    val spectrum: List<Float> = List(10) { 0f },
)

@Serializable
data class MobileTelemetryDto(
    @SerialName("local_rms_db") val localRmsDb: Float = -100f,
    @SerialName("remote_rms_db") val remoteRmsDb: Float = -100f,
    @SerialName("member_rms_db") val memberRmsDb: Map<String, Float> = emptyMap(),
    @SerialName("active_exclusive_device") val activeExclusiveDevice: Long? = null,
    val spectrum: List<Float> = List(10) { 0f },
    @SerialName("connected_peer_name") val connectedPeerName: String? = null,
    @SerialName("transport_kind") val transportKind: String? = null,
    @SerialName("hub_device_id") val hubDeviceId: Long = 0,
    @SerialName("connected_count") val connectedCount: Int = 0,
    @SerialName("hub_offline") val hubOffline: Boolean = false,
    @SerialName("hub_reconnect_sec") val hubReconnectSec: Int = 0,
    val role: String = "hub",
    val mode: String = "exclusive",
    @SerialName("latency_tier") val latencyTier: String = "balanced",
    @SerialName("state_rev") val stateRev: Long = 0L,
    @SerialName("remote_sync_rev") val remoteSyncRev: Long = 0L,
    @SerialName("last_sync_kind") val lastSyncKind: String? = null,
    @SerialName("last_sync_note") val lastSyncNote: String? = null,
)

data class ParsedPairingUri(
    val ip: String,
    val port: Int,
    val pin: String,
    val pubkeyHex: String,
    val deviceName: String,
    val protocolVersion: Int = 2,
)

object PairingUriParser {
    const val PROTOCOL_VERSION = 2

    fun parse(uri: String): ParsedPairingUri? {
        if (!uri.startsWith("dualwave://pair?")) return null
        val query = uri.substringAfter("?", "")
        val params = query.split("&").mapNotNull { kv ->
            val idx = kv.indexOf('=')
            if (idx <= 0) null else kv.substring(0, idx) to kv.substring(idx + 1)
        }.toMap()
        val ip = params["ip"]?.takeIf { it.isNotBlank() } ?: return null
        val port = params["port"]?.toIntOrNull() ?: return null
        val pin = params["pin"]?.takeIf { it.length == 6 } ?: return null
        val pk = params["pk"]?.takeIf { it.length >= 64 } ?: return null
        val name = (params["name"] ?: "DualWave Device").replace("%20", " ")
        val ver = params["v"]?.toIntOrNull() ?: 1
        return ParsedPairingUri(ip, port, pin, pk, name, ver)
    }
}
