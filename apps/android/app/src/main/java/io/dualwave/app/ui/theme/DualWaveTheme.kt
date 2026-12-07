package io.dualwave.app.ui.theme

import android.app.Activity
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat

data class DualWavePalette(
    val bg0: Color,
    val bg1: Color,
    val bg2: Color,
    val border: Color,
    val borderStrong: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val accentDsp: Color,
    val accentLink: Color,
    val accentLive: Color,
    val accentWarn: Color,
    val cardCorner: Dp,
)

private val AcousticDarkPalette = DualWavePalette(
    bg0 = Color(0xFF121215),
    bg1 = Color(0xFF18181C),
    bg2 = Color(0xFF0E0E11),
    border = Color(0xFF2A2A33),
    borderStrong = Color(0xFF3B3B47),
    textPrimary = Color(0xFFF2F3F6),
    textSecondary = Color(0xFF9EA3B0),
    accentDsp = Color(0xFFE63462),
    accentLink = Color(0xFF00B8E6),
    accentLive = Color(0xFF22C55E),
    accentWarn = Color(0xFFF59E0B),
    cardCorner = 14.dp,
)

private val AcousticLightPalette = DualWavePalette(
    bg0 = Color(0xFFF2F3F5),
    bg1 = Color(0xFFFFFFFF),
    bg2 = Color(0xFFE9ECEF),
    border = Color(0xFFD4D7DD),
    borderStrong = Color(0xFFB7BCC6),
    textPrimary = Color(0xFF15161A),
    textSecondary = Color(0xFF525866),
    accentDsp = Color(0xFFD51535),
    accentLink = Color(0xFF007FB3),
    accentLive = Color(0xFF15803D),
    accentWarn = Color(0xFFB45309),
    cardCorner = 14.dp,
)

private val MinimalDarkPalette = DualWavePalette(
    bg0 = Color(0xFF13161C),
    bg1 = Color(0xFF1A1F28),
    bg2 = Color(0xFF11141A),
    border = Color(0xFF2C3444),
    borderStrong = Color(0xFF3D485C),
    textPrimary = Color(0xFFF2F5FA),
    textSecondary = Color(0xFF9AA5B8),
    accentDsp = Color(0xFF3B82F6),
    accentLink = Color(0xFF2DD4BF),
    accentLive = Color(0xFF22C55E),
    accentWarn = Color(0xFFF59E0B),
    cardCorner = 16.dp,
)

private val MinimalLightPalette = DualWavePalette(
    bg0 = Color(0xFFF4F6F9),
    bg1 = Color(0xFFFFFFFF),
    bg2 = Color(0xFFEDF1F7),
    border = Color(0xFFDCE2EC),
    borderStrong = Color(0xFFC1CBD9),
    textPrimary = Color(0xFF141922),
    textSecondary = Color(0xFF546075),
    accentDsp = Color(0xFF2563EB),
    accentLink = Color(0xFF0D9488),
    accentLive = Color(0xFF15803D),
    accentWarn = Color(0xFFB45309),
    cardCorner = 16.dp,
)

private val CyberDarkPalette = DualWavePalette(
    bg0 = Color(0xFF0B0D0C),
    bg1 = Color(0xFF111513),
    bg2 = Color(0xFF080A09),
    border = Color(0xFF233329),
    borderStrong = Color(0xFF324F3D),
    textPrimary = Color(0xFFEAF5EE),
    textSecondary = Color(0xFF8CA696),
    accentDsp = Color(0xFF10B981),
    accentLink = Color(0xFFF59E0B),
    accentLive = Color(0xFF22C55E),
    accentWarn = Color(0xFFF59E0B),
    cardCorner = 6.dp,
)

private val CyberLightPalette = DualWavePalette(
    bg0 = Color(0xFFECEFE9),
    bg1 = Color(0xFFF7F9F5),
    bg2 = Color(0xFFE2E7DF),
    border = Color(0xFFC2CCC0),
    borderStrong = Color(0xFF94A892),
    textPrimary = Color(0xFF101914),
    textSecondary = Color(0xFF475B4E),
    accentDsp = Color(0xFF059669),
    accentLink = Color(0xFFD97706),
    accentLive = Color(0xFF15803D),
    accentWarn = Color(0xFFB45309),
    cardCorner = 6.dp,
)

val LocalDualWavePalette = staticCompositionLocalOf { AcousticDarkPalette }

@Composable
fun DualWaveTheme(
    colorSchemePref: String = "dark",
    uiStylePref: String = "acoustic_studio",
    content: @Composable () -> Unit,
) {
    val isDark = when (colorSchemePref) {
        "light" -> false
        "dark" -> true
        else -> isSystemInDarkTheme()
    }

    val palette = when (uiStylePref) {
        "minimal_glass" -> if (isDark) MinimalDarkPalette else MinimalLightPalette
        "cyber_console" -> if (isDark) CyberDarkPalette else CyberLightPalette
        else -> if (isDark) AcousticDarkPalette else AcousticLightPalette
    }

    val m3Scheme = if (isDark) {
        darkColorScheme(
            primary = palette.accentDsp,
            secondary = palette.accentLink,
            tertiary = palette.accentLive,
            background = palette.bg0,
            surface = palette.bg1,
            surfaceVariant = palette.bg2,
            onPrimary = Color.White,
            onSecondary = Color.Black,
            onBackground = palette.textPrimary,
            onSurface = palette.textPrimary,
            onSurfaceVariant = palette.textSecondary,
            outline = palette.border,
        )
    } else {
        lightColorScheme(
            primary = palette.accentDsp,
            secondary = palette.accentLink,
            tertiary = palette.accentLive,
            background = palette.bg0,
            surface = palette.bg1,
            surfaceVariant = palette.bg2,
            onPrimary = Color.White,
            onSecondary = Color.White,
            onBackground = palette.textPrimary,
            onSurface = palette.textPrimary,
            onSurfaceVariant = palette.textSecondary,
            outline = palette.border,
        )
    }

    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? Activity)?.window ?: return@SideEffect
            val insetsCtrl = WindowCompat.getInsetsController(window, view)
            insetsCtrl.isAppearanceLightStatusBars = !isDark
            insetsCtrl.isAppearanceLightNavigationBars = !isDark
            if (Build.VERSION.SDK_INT < 35) {
                @Suppress("DEPRECATION")
                window.statusBarColor = palette.bg1.toArgb()
                @Suppress("DEPRECATION")
                window.navigationBarColor = palette.bg1.toArgb()
            }
        }
    }

    CompositionLocalProvider(LocalDualWavePalette provides palette) {
        MaterialTheme(
            colorScheme = m3Scheme,
            content = content,
        )
    }
}
