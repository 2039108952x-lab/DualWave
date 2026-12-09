package io.dualwave.app

import io.dualwave.app.data.MobilePreferences
import io.dualwave.app.model.PairingUriParser
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class PairingUriParserTest {
    @Test
    fun parsesValidDualWaveQrUri() {
        val pk = "a".repeat(64)
        val uri = "dualwave://pair?v=2&ip=192.168.10.105&port=47881&pin=482915&pk=$pk&name=Studio%20PC"
        val parsed = PairingUriParser.parse(uri)
        assertNotNull(parsed)
        assertEquals(2, parsed!!.protocolVersion)
        assertEquals("192.168.10.105", parsed.ip)
        assertEquals(47881, parsed.port)
        assertEquals("482915", parsed.pin)
        assertEquals(pk, parsed.pubkeyHex)
        assertEquals("Studio PC", parsed.deviceName)
    }

    @Test
    fun rejectsMalformedUri() {
        assertNull(PairingUriParser.parse("https://example.com"))
        assertNull(PairingUriParser.parse("dualwave://pair?ip=192.168.10.105&port=47881&pin=123"))
    }

    @Test
    fun mobilePreferencesRoundtripPreservesDefaults() {
        val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
        val prefs = MobilePreferences(
            autostartOnBoot = true,
            backAction = "exit",
            rememberBackChoice = true,
            colorScheme = "dark",
            uiStyle = "acoustic_studio",
        )
        val encoded = json.encodeToString(prefs)
        val decoded = json.decodeFromString<MobilePreferences>(encoded)
        assertEquals(prefs, decoded)
        assertEquals("{}", decoded.extensionsJson)
    }
}
