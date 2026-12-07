package io.dualwave.app.data

import android.content.Context
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

@Serializable
data class MobilePreferences(
    val autostartOnBoot: Boolean = false,
    /** "background" | "exit" */
    val backAction: String = "background",
    val rememberBackChoice: Boolean = false,
    /** "system" | "dark" | "light" */
    val colorScheme: String = "dark",
    /** "acoustic_studio" | "minimal_glass" | "cyber_console" */
    val uiStyle: String = "acoustic_studio",
    val keepAliveLocksEnabled: Boolean = true,
    val autoSwitchHubOnHeadphone: Boolean = true,
    val enableSystemEq: Boolean = true,
    /** One-time reminder asking multipoint headphone users to disable built-in dual-link. */
    val dismissedMultipointNotice: Boolean = false,
    /** Reserved JSON map for future extensible settings. */
    val extensionsJson: String = "{}",
)

class MobilePrefsStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }

    fun load(): MobilePreferences {
        val raw = prefs.getString(KEY_PREFS_JSON, null) ?: return MobilePreferences()
        return try {
            json.decodeFromString<MobilePreferences>(raw)
        } catch (_: Throwable) {
            MobilePreferences()
        }
    }

    fun save(value: MobilePreferences) {
        prefs.edit().putString(KEY_PREFS_JSON, json.encodeToString(value)).apply()
    }

    companion object {
        private const val PREFS_NAME = "dualwave_mobile_prefs"
        private const val KEY_PREFS_JSON = "prefs_v1"
    }
}
