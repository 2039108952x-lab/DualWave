package io.dualwave.app.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.dualwave.app.data.DualWaveRepository
import io.dualwave.app.data.MobilePreferences
import io.dualwave.app.model.ArbiterConfigDto
import io.dualwave.app.model.DiscoveredPeerDto
import io.dualwave.app.model.DspSettingsDto
import io.dualwave.app.model.PairingUriParser
import io.dualwave.app.shizuku.ShizukuStatus
import io.dualwave.app.ui.theme.LocalDualWavePalette
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

private enum class NavIconType { HUB, DSP, LINK, SETTINGS }
private data class NavTabDef(val title: String, val icon: NavIconType)

private data class NumericEditRequest(
    val title: String,
    val initialValue: Float,
    val min: Float,
    val max: Float,
    val step: Float,
    val decimals: Int,
    val suffix: String,
    val defaultValue: Float,
    val onConfirm: (Float) -> Unit,
)

@Composable
fun DualWaveScreen(
    repo: DualWaveRepository,
    selectedTab: Int,
    onSelectTab: (Int) -> Unit,
    noticeMessage: String?,
    onDismissNotice: () -> Unit,
    showBackConfirm: Boolean,
    onDismissBackConfirm: () -> Unit,
    onConfirmBackAction: (String, Boolean) -> Unit,
    onOpenQrScanner: () -> Unit,
    onRequestMediaProjection: () -> Unit,
    onPickFacFile: () -> Unit,
    onRequestBatteryWhitelist: () -> Unit,
    onOpenAppSettings: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    val snap by repo.snapshot.collectAsState()
    val tele by repo.telemetry.collectAsState()
    val headphone by repo.headphone.collectAsState()
    val shizuku by repo.shizukuStatus.collectAsState()
    val captureActive by repo.captureActive.collectAsState()
    val lastError by repo.lastError.collectAsState()
    val prefs by repo.preferences.collectAsState()
    val batteryWhitelisted by repo.batteryWhitelisted.collectAsState()
    val syncNotice by repo.syncNotice.collectAsState()
    val syncFlashEvent by repo.syncFlashEvent.collectAsState()

    var numericEdit by remember { mutableStateOf<NumericEditRequest?>(null) }
    var roleCardFlash by remember { mutableStateOf(false) }
    var modeCardFlash by remember { mutableStateOf(false) }

    LaunchedEffect(syncNotice) {
        if (syncNotice != null) {
            delay(2400L)
            repo.clearSyncNotice()
        }
    }

    LaunchedEffect(syncFlashEvent.first) {
        val (rev, kind) = syncFlashEvent
        if (rev > 0L) {
            val flashRole = kind == "initial" || kind == "role" || kind == "tier"
            val flashMode = kind == "initial" || kind == "mode" || kind == "volume"
            roleCardFlash = flashRole
            modeCardFlash = flashMode
            delay(880L)
            roleCardFlash = false
            modeCardFlash = false
        }
    }

    val peerName = if (tele.stateRev > 0L) tele.connectedPeerName else (tele.connectedPeerName ?: snap.connectedPeerName)
    val transport = if (tele.stateRev > 0L) tele.transportKind else (tele.transportKind ?: snap.transportKind)
    val spectrum = if (tele.spectrum.size == 10) tele.spectrum else snap.spectrum
    val localRms = tele.localRmsDb
    val remoteRms = tele.remoteRmsDb

    val tabs = remember {
        listOf(
            NavTabDef("中枢", NavIconType.HUB),
            NavTabDef("音效", NavIconType.DSP),
            NavTabDef("连接", NavIconType.LINK),
            NavTabDef("设置", NavIconType.SETTINGS),
        )
    }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.bg0),
    ) {
        val isTablet = maxWidth >= 600.dp

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding(),
        ) {
            // Top Studio Header Bar (Power Orb + Brand + Connection Pill + Quick QR Scan Button)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.bg1)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Box(
                        modifier = Modifier
                            .size(38.dp)
                            .clip(CircleShape)
                            .background(if (snap.dsp.power) palette.accentDsp else palette.bg2)
                            .border(
                                1.5.dp,
                                if (snap.dsp.power) palette.accentDsp else palette.borderStrong,
                                CircleShape,
                            )
                            .clickable { repo.setPower(!snap.dsp.power) },
                        contentAlignment = Alignment.Center,
                    ) {
                        PowerGlyph(
                            color = if (snap.dsp.power) Color.White else palette.textSecondary.copy(alpha = 0.72f),
                            size = 18.dp,
                        )
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "DualWave",
                            fontWeight = FontWeight.ExtraBold,
                            fontSize = 15.sp,
                            color = palette.textPrimary,
                            maxLines = 1,
                        )
                        val tierTag = when (snap.latencyTier) {
                            "hi_fi" -> "24-bit 母带无损"
                            "esports_low_latency" -> "5ms 电竞无损"
                            else -> "16-bit 均衡无损"
                        }
                        val subText = if (peerName != null) {
                            "${if (snap.role == "hub") "本机做耳机中枢" else "手机发声 → 电脑"} · $tierTag"
                        } else {
                            "点右上角扫码 1 秒直连电脑"
                        }
                        Text(
                            text = subText,
                            fontSize = 11.sp,
                            color = palette.textSecondary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                Spacer(Modifier.width(8.dp))

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    val isUsb = transport == "usb_wired"
                    val pillAccent = when {
                        peerName == null -> palette.textSecondary
                        isUsb -> palette.accentLive
                        else -> palette.accentLink
                    }
                    val pillBg = when {
                        peerName == null -> palette.bg2
                        isUsb -> palette.accentLive.copy(alpha = 0.14f)
                        else -> palette.accentLink.copy(alpha = 0.14f)
                    }
                    Row(
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(pillBg)
                            .border(1.dp, pillAccent.copy(alpha = if (peerName != null) 0.5f else 0.25f), RoundedCornerShape(999.dp))
                            .clickable { onSelectTab(2) }
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(if (peerName != null) pillAccent else palette.textSecondary.copy(alpha = 0.72f)),
                        )
                        Text(
                            text = peerName?.let {
                                val short = if (it.length > 10) it.take(10) + "…" else it
                                "$short · ${if (isUsb) "USB" else "5GHz"}"
                            } ?: "未连 PC",
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = pillAccent,
                            maxLines = 1,
                        )
                    }

                    // Always-accessible 1-Tap QR Scan Button
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(RoundedCornerShape(11.dp))
                            .background(palette.accentLink.copy(alpha = 0.15f))
                            .border(1.dp, palette.accentLink.copy(alpha = 0.45f), RoundedCornerShape(11.dp))
                            .clickable(onClick = onOpenQrScanner),
                        contentAlignment = Alignment.Center,
                    ) {
                        QrScanGlyph(color = palette.accentLink, size = 18.dp)
                    }
                }
            }

            HorizontalDivider(color = palette.border, thickness = 1.dp)

            if (noticeMessage != null) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(palette.accentLive.copy(alpha = 0.14f))
                        .clickable(onClick = onDismissNotice)
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = noticeMessage,
                        color = palette.accentLive,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.weight(1f),
                    )
                    Text("✕", color = palette.accentLive, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                }
            }

            if (lastError != null) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(palette.accentDsp.copy(alpha = 0.14f))
                        .clickable { repo.clearError() }
                        .padding(horizontal = 14.dp, vertical = 7.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = lastError ?: "",
                        color = palette.accentDsp,
                        fontSize = 11.5.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Spacer(Modifier.width(8.dp))
                    Text("✕", color = palette.accentDsp, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                }
            }

            // Main Adaptive Workspace: Tablet left NavigationRail vs Phone bottom NavigationBar
            Row(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                if (isTablet) {
                    NavigationRail(
                        containerColor = palette.bg1,
                        modifier = Modifier
                            .fillMaxHeight()
                            .border(width = 1.dp, color = palette.border),
                    ) {
                        Spacer(Modifier.height(10.dp))
                        tabs.forEachIndexed { idx, tab ->
                            val selected = selectedTab == idx
                            NavigationRailItem(
                                selected = selected,
                                onClick = { onSelectTab(idx) },
                                icon = {
                                    NavVectorIcon(
                                        type = tab.icon,
                                        color = if (selected) palette.accentDsp else palette.textSecondary,
                                    )
                                },
                                label = { Text(tab.title, fontSize = 11.sp, fontWeight = FontWeight.SemiBold) },
                                colors = NavigationRailItemDefaults.colors(
                                    selectedIconColor = palette.accentDsp,
                                    selectedTextColor = palette.accentDsp,
                                    indicatorColor = palette.accentDsp.copy(alpha = 0.15f),
                                    unselectedIconColor = palette.textSecondary,
                                    unselectedTextColor = palette.textSecondary,
                                ),
                            )
                        }
                    }
                }

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = if (isTablet) 16.dp else 12.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(11.dp),
                ) {
                    when (selectedTab) {
                        0 -> DualModeTab(
                            repo = repo,
                            isTablet = isTablet,
                            role = snap.role,
                            peerName = peerName,
                            transport = transport,
                            arbiter = snap.arbiter,
                            latencyTier = snap.latencyTier,
                            localVolume = snap.localVolume,
                            localMuted = snap.localMuted,
                            remoteVolume = snap.remoteVolume,
                            remoteMuted = snap.remoteMuted,
                            localRms = localRms,
                            remoteRms = remoteRms,
                            captureActive = captureActive,
                            headphoneName = headphone?.name,
                            roleCardFlash = roleCardFlash,
                            modeCardFlash = modeCardFlash,
                            onOpenQrScanner = onOpenQrScanner,
                            onRequestMediaProjection = onRequestMediaProjection,
                            onRequestNumericEdit = { numericEdit = it },
                        )

                        1 -> DspStudioTab(
                            repo = repo,
                            isTablet = isTablet,
                            spectrum = spectrum,
                            dsp = snap.dsp,
                            selectedPreset = snap.selectedPreset,
                            presets = snap.presets,
                            headphoneName = headphone?.name,
                            onPickFacFile = onPickFacFile,
                            onRequestNumericEdit = { numericEdit = it },
                        )

                        2 -> PairingAndAdvancedTab(
                            repo = repo,
                            isTablet = isTablet,
                            localIp = snap.localLanIp,
                            ctrlPort = snap.ctrlPort,
                            pin = snap.pairingPin,
                            discovered = snap.discoveredPeers,
                            shizukuStatus = shizuku,
                            captureActive = captureActive,
                            onOpenQrScanner = onOpenQrScanner,
                            onConnectedJumpHome = { onSelectTab(0) },
                        )

                        else -> SettingsTab(
                            repo = repo,
                            isTablet = isTablet,
                            prefs = prefs,
                            dsp = snap.dsp,
                            batteryWhitelisted = batteryWhitelisted,
                            onRequestBatteryWhitelist = onRequestBatteryWhitelist,
                            onOpenAppSettings = onOpenAppSettings,
                        )
                    }
                    Spacer(Modifier.height(6.dp))
                }
            }

            if (!isTablet) {
                HorizontalDivider(color = palette.border, thickness = 1.dp)
                NavigationBar(
                    containerColor = palette.bg1,
                    tonalElevation = 0.dp,
                    modifier = Modifier.navigationBarsPadding(),
                ) {
                    tabs.forEachIndexed { idx, tab ->
                        val selected = selectedTab == idx
                        NavigationBarItem(
                            selected = selected,
                            onClick = { onSelectTab(idx) },
                            icon = {
                                NavVectorIcon(
                                    type = tab.icon,
                                    color = if (selected) palette.accentDsp else palette.textSecondary,
                                )
                            },
                            label = { Text(tab.title, fontSize = 11.sp, fontWeight = FontWeight.SemiBold) },
                            colors = NavigationBarItemDefaults.colors(
                                selectedIconColor = palette.accentDsp,
                                selectedTextColor = palette.accentDsp,
                                indicatorColor = palette.accentDsp.copy(alpha = 0.15f),
                                unselectedIconColor = palette.textSecondary,
                                unselectedTextColor = palette.textSecondary,
                            ),
                        )
                    }
                }
            }
        }

        AnimatedVisibility(
            visible = syncNotice != null,
            enter = fadeIn(tween(180)),
            exit = fadeOut(tween(220)),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(horizontal = 16.dp, vertical = if (isTablet) 16.dp else 72.dp),
        ) {
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.bg1.copy(alpha = 0.96f))
                    .border(1.dp, palette.accentLive.copy(alpha = 0.55f), RoundedCornerShape(999.dp))
                    .clickable { repo.clearSyncNotice() }
                    .padding(horizontal = 14.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(palette.accentLive),
                )
                Text(
                    text = syncNotice.orEmpty(),
                    color = palette.accentLive,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }

    if (showBackConfirm) {
        BackExitConfirmDialog(
            defaultAction = prefs.backAction,
            onDismiss = onDismissBackConfirm,
            onConfirm = onConfirmBackAction,
        )
    }

    numericEdit?.let { req ->
        NumericInputDialog(
            request = req,
            onDismiss = { numericEdit = null },
        )
    }

    if (!prefs.dismissedMultipointNotice && !showBackConfirm) {
        MultipointNoticeDialog(
            onAcknowledge = {
                repo.updatePreferences(prefs.copy(dismissedMultipointNotice = true))
            },
        )
    }
}

@Composable
private fun AdaptiveTwoPane(
    isTablet: Boolean,
    leftWeight: Float = 1f,
    rightWeight: Float = 1f,
    left: @Composable ColumnScope.() -> Unit,
    right: @Composable ColumnScope.() -> Unit,
) {
    if (isTablet) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.Top,
        ) {
            Column(
                modifier = Modifier.weight(leftWeight),
                verticalArrangement = Arrangement.spacedBy(11.dp),
                content = left,
            )
            Column(
                modifier = Modifier.weight(rightWeight),
                verticalArrangement = Arrangement.spacedBy(11.dp),
                content = right,
            )
        }
    } else {
        Column(
            modifier = Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(11.dp),
        ) {
            left()
            right()
        }
    }
}

@Composable
private fun DualModeTab(
    repo: DualWaveRepository,
    isTablet: Boolean,
    role: String,
    peerName: String?,
    transport: String?,
    arbiter: ArbiterConfigDto,
    latencyTier: String,
    localVolume: Float,
    localMuted: Boolean,
    remoteVolume: Float,
    remoteMuted: Boolean,
    localRms: Float,
    remoteRms: Float,
    captureActive: Boolean,
    headphoneName: String?,
    roleCardFlash: Boolean = false,
    modeCardFlash: Boolean = false,
    onOpenQrScanner: () -> Unit,
    onRequestMediaProjection: () -> Unit,
    onRequestNumericEdit: (NumericEditRequest) -> Unit,
) {
    val palette = LocalDualWavePalette.current
    val scope = rememberCoroutineScope()

    AdaptiveTwoPane(
        isTablet = isTablet,
        left = {
            // 1. Quick-Scan / Connected Stream Hero Card
            val isConnected = peerName != null
            val heroAccent = if (isConnected) palette.accentLive else palette.accentLink
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(
                        Brush.linearGradient(
                            colors = listOf(
                                heroAccent.copy(alpha = 0.13f),
                                palette.bg1,
                            ),
                        )
                    )
                    .border(1.dp, heroAccent.copy(alpha = 0.42f), RoundedCornerShape(16.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(11.dp),
            ) {
                if (!isConnected) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                "连接你的 Windows 电脑",
                                fontSize = 15.sp,
                                fontWeight = FontWeight.ExtraBold,
                                color = palette.textPrimary,
                            )
                            Text(
                                "打开电脑端「配对 / USB」，扫一下二维码即刻加密直连",
                                fontSize = 11.5.sp,
                                color = palette.textSecondary,
                            )
                        }
                        Spacer(Modifier.width(10.dp))
                        Box(
                            modifier = Modifier
                                .size(42.dp)
                                .clip(RoundedCornerShape(12.dp))
                                .background(palette.accentLink.copy(alpha = 0.15f)),
                            contentAlignment = Alignment.Center,
                        ) {
                            QrScanGlyph(color = palette.accentLink, size = 22.dp)
                        }
                    }

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        Button(
                            onClick = onOpenQrScanner,
                            modifier = Modifier.weight(1.35f),
                            shape = RoundedCornerShape(11.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = palette.accentLink,
                                contentColor = Color(0xFF04161F),
                            ),
                        ) {
                            Text("扫码一秒直连", fontSize = 13.sp, fontWeight = FontWeight.Bold)
                        }
                        OutlinedButton(
                            onClick = { scope.launch { repo.connectUsbAsync() } },
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(11.dp),
                        ) {
                            Text("USB 直连", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                        }
                    }
                } else {
                    val linkDesc = if (transport == "usb_wired") "USB 有线隧道 · 极低延迟" else "5GHz Wi-Fi · 加密无损"
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                "已连 $peerName",
                                fontSize = 15.sp,
                                fontWeight = FontWeight.ExtraBold,
                                color = palette.textPrimary,
                            )
                            Text(linkDesc, fontSize = 11.5.sp, color = palette.accentLive, fontFamily = FontFamily.Monospace)
                        }
                        OutlinedButton(
                            onClick = { repo.disconnect() },
                            shape = RoundedCornerShape(9.dp),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                        ) {
                            Text("断开", fontSize = 12.sp)
                        }
                    }

                    if (role == "source") {
                        Button(
                            onClick = {
                                if (captureActive) repo.stopSourceCapture() else onRequestMediaProjection()
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(11.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = if (captureActive) palette.accentDsp else palette.accentLive,
                                contentColor = if (captureActive) Color.White else Color(0xFF041B0C),
                            ),
                        ) {
                            Text(
                                if (captureActive) "停止把手机音频发送到电脑" else "开始把手机声音发到电脑耳机",
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    } else {
                        Text(
                            text = headphoneName?.let { "当前耳机：$it · Oboe 低延迟中枢运行中" }
                                ?: "请连接有线 / USB-C / 蓝牙耳机，当前设备做混音中枢",
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = if (headphoneName != null) palette.accentLive else palette.textSecondary,
                        )
                    }
                }
            }

            // 2. Role & MTU-Safe Lossless Tier Card
            AcousticCard(highlight = roleCardFlash) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("耳机位置与无损档位", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    if (isConnected) {
                        SyncStatusPill(text = "已同步 · 48kHz")
                    } else {
                        Text("48kHz 免分片", fontSize = 11.sp, color = palette.accentLink, fontFamily = FontFamily.Monospace)
                    }
                }

                SegmentedSwitch(
                    options = listOf("source" to "耳机连电脑", "hub" to "耳机连手机"),
                    selectedId = role,
                    activeColor = palette.accentLink,
                    activeTextColor = Color(0xFF04161F),
                    onSelect = { repo.setRole(it) },
                )

                SegmentedSwitch(
                    options = listOf(
                        "esports_low_latency" to "电竞 5ms",
                        "balanced" to "均衡无损",
                        "hi_fi" to "母带 24bit",
                    ),
                    selectedId = latencyTier,
                    activeColor = palette.accentDsp,
                    activeTextColor = Color.White,
                    onSelect = { repo.setLatencyTier(it) },
                )
            }
        },
        right = {
            // 3. Dual-Mode + Dual-Channel Live Mixer Card
            AcousticCard(highlight = modeCardFlash) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text("双模切换与双通道音量", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                        if (peerName != null) {
                            SyncStatusPill(text = "已同步")
                        }
                    }
                    Text("点数字可直接键入", fontSize = 10.5.sp, color = palette.textSecondary.copy(alpha = 0.72f))
                }

                SegmentedSwitch(
                    options = listOf("exclusive" to "模式一：谁发声切谁", "simultaneous_mix" to "模式二：双设备同播"),
                    selectedId = arbiter.mode,
                    activeColor = palette.accentDsp,
                    activeTextColor = Color.White,
                    onSelect = { repo.setMode(it) },
                )

                ChannelVolumeBox(
                    label = "本机（手机/平板）",
                    volume = localVolume,
                    muted = localMuted,
                    rmsDb = localRms,
                    onVolumeChange = { repo.setChannelVolume(true, it, localMuted) },
                    onToggleMute = { repo.setChannelVolume(true, localVolume, !localMuted) },
                    onTapNumeric = {
                        onRequestNumericEdit(
                            NumericEditRequest(
                                title = "本机音量 (%)",
                                initialValue = (localVolume * 100f).roundToInt().toFloat(),
                                min = 0f,
                                max = 150f,
                                step = 1f,
                                decimals = 0,
                                suffix = "%",
                                defaultValue = 100f,
                                onConfirm = { pct -> repo.setChannelVolume(true, pct / 100f, localMuted) },
                            )
                        )
                    },
                )

                ChannelVolumeBox(
                    label = "远端（${peerName ?: "电脑端"}）",
                    volume = remoteVolume,
                    muted = remoteMuted,
                    rmsDb = remoteRms,
                    onVolumeChange = { repo.setChannelVolume(false, it, remoteMuted) },
                    onToggleMute = { repo.setChannelVolume(false, remoteVolume, !remoteMuted) },
                    onTapNumeric = {
                        onRequestNumericEdit(
                            NumericEditRequest(
                                title = "远端音量 (%)",
                                initialValue = (remoteVolume * 100f).roundToInt().toFloat(),
                                min = 0f,
                                max = 150f,
                                step = 1f,
                                decimals = 0,
                                suffix = "%",
                                defaultValue = 100f,
                                onConfirm = { pct -> repo.setChannelVolume(false, pct / 100f, remoteMuted) },
                            )
                        )
                    },
                )

                if (arbiter.mode == "simultaneous_mix") {
                    SettingSwitchRow(
                        title = "自动闪避压低背景设备",
                        subtitle = "另一端发声时将背景音量平滑压低至 ${(arbiter.ducking.duckGain * 100).roundToInt()}%",
                        checked = arbiter.ducking.enabled,
                        onCheckedChange = { enabled ->
                            repo.setArbiterConfig(
                                arbiter.copy(ducking = arbiter.ducking.copy(enabled = enabled))
                            )
                        },
                    )
                }
            }
        },
    )
}

@Composable
private fun DspStudioTab(
    repo: DualWaveRepository,
    isTablet: Boolean,
    spectrum: List<Float>,
    dsp: DspSettingsDto,
    selectedPreset: String,
    presets: List<String>,
    headphoneName: String?,
    onPickFacFile: () -> Unit,
    onRequestNumericEdit: (NumericEditRequest) -> Unit,
) {
    val palette = LocalDualWavePalette.current

    AdaptiveTwoPane(
        isTablet = isTablet,
        leftWeight = 0.88f,
        rightWeight = 1.12f,
        left = {
            AcousticCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("FxSound 5 项核心音效", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    Text("点数字直接键入", fontSize = 10.5.sp, color = palette.textSecondary.copy(alpha = 0.72f))
                }
                EffectSlider("清晰度 Clarity", dsp.clarity, 0f..10f, 0.1f, 0f, onRequestNumericEdit) {
                    repo.setDspSettings(dsp.copy(clarity = it))
                }
                EffectSlider("环境空间 Ambience", dsp.ambience, 0f..10f, 0.1f, 0f, onRequestNumericEdit) {
                    repo.setDspSettings(dsp.copy(ambience = it))
                }
                EffectSlider("环绕声场 Surround", dsp.surround, 0f..10f, 0.1f, 0f, onRequestNumericEdit) {
                    repo.setDspSettings(dsp.copy(surround = it))
                }
                EffectSlider("动态增强 Dynamic Boost", dsp.dynamicBoost, 0f..10f, 0.1f, 0f, onRequestNumericEdit) {
                    repo.setDspSettings(dsp.copy(dynamicBoost = it))
                }
                EffectSlider("低音增强 Bass Boost", dsp.bassBoost, 0f..10f, 0.1f, 0f, onRequestNumericEdit) {
                    repo.setDspSettings(dsp.copy(bassBoost = it))
                }
                EffectSlider("自适应音量均衡 Leveling", dsp.volumeLeveling, 0f..4f, 0.5f, 0f, onRequestNumericEdit) {
                    repo.setDspSettings(dsp.copy(volumeLeveling = it))
                }
            }
        },
        right = {
            AcousticCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("实时频谱 & 10 段参量均衡器", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedButton(
                            onClick = onPickFacFile,
                            shape = RoundedCornerShape(8.dp),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            Text("导入 .fac", fontSize = 11.5.sp)
                        }
                        OutlinedButton(
                            onClick = { repo.selectPreset("Default") },
                            shape = RoundedCornerShape(8.dp),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            Text("平直", fontSize = 11.5.sp)
                        }
                    }
                }

                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                ) {
                    presets.forEach { name ->
                        FilterChip(
                            selected = name == selectedPreset,
                            onClick = { repo.selectPreset(name) },
                            label = {
                                Text(if (name == "Default") "Default 原声" else name, fontSize = 11.sp)
                            },
                        )
                    }
                }

                Canvas(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(if (isTablet) 86.dp else 72.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(palette.bg2)
                        .border(1.dp, palette.border, RoundedCornerShape(10.dp))
                        .padding(8.dp),
                ) {
                    val count = 10
                    val gap = 6.dp.toPx()
                    val barW = ((size.width - gap * (count - 1)) / count).coerceAtLeast(4f)
                    val brush = Brush.verticalGradient(
                        listOf(
                            palette.accentDsp,
                            palette.accentDsp.copy(alpha = 0.72f),
                            palette.accentDsp.copy(alpha = 0.35f),
                        )
                    )
                    for (i in 0 until count) {
                        val v = spectrum.getOrElse(i) { 0f }.coerceIn(0f, 1f)
                        val h = (v * size.height).coerceAtLeast(3f)
                        val x = i * (barW + gap)
                        drawRoundRect(
                            brush = brush,
                            topLeft = Offset(x, size.height - h),
                            size = Size(barW, h),
                            cornerRadius = CornerRadius(4f, 4f),
                        )
                    }
                }

                if (headphoneName != null) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            "耳机：$headphoneName · $selectedPreset",
                            fontSize = 11.sp,
                            color = palette.textSecondary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(
                            onClick = { repo.bindCurrentHeadphone(selectedPreset) },
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 2.dp),
                        ) {
                            Text("绑定到当前耳机", fontSize = 11.sp, color = palette.accentLink)
                        }
                    }
                }

                // Studio 10-Band Vertical Parametric EQ Fader Rack
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.bg2)
                        .border(1.dp, palette.border, RoundedCornerShape(12.dp))
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 6.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    dsp.bandGainsDb.forEachIndexed { idx, gain ->
                        val hz = dsp.bandFreqsHz.getOrElse(idx) { 1000f }
                        val hzShort = if (hz >= 1000f) {
                            val k = hz / 1000f
                            if (k >= 10f) "${k.roundToInt()}k" else "${String.format("%.1f", k)}k"
                        } else {
                            "${hz.roundToInt()}"
                        }
                        VerticalEqBandColumn(
                            hzLabel = hzShort,
                            gainDb = gain,
                            onGainChange = { newGain ->
                                val updated = dsp.bandGainsDb.toMutableList()
                                updated[idx] = newGain
                                repo.setDspSettings(dsp.copy(bandGainsDb = updated))
                            },
                            onTapNumeric = {
                                onRequestNumericEdit(
                                    NumericEditRequest(
                                        title = "EQ 频段 ${hzShort}Hz 增益 (dB)",
                                        initialValue = gain,
                                        min = -12f,
                                        max = 12f,
                                        step = 0.5f,
                                        decimals = 1,
                                        suffix = " dB",
                                        defaultValue = 0f,
                                        onConfirm = { v ->
                                            val updated = dsp.bandGainsDb.toMutableList()
                                            updated[idx] = v
                                            repo.setDspSettings(dsp.copy(bandGainsDb = updated))
                                        },
                                    )
                                )
                            },
                        )
                    }
                }
                Text(
                    "上下拖动推子调音 · 双击推子归零 · 单击上方数字直接键盘输入",
                    fontSize = 10.5.sp,
                    color = palette.textSecondary.copy(alpha = 0.72f),
                )
            }
        },
    )
}

@Composable
private fun PairingAndAdvancedTab(
    repo: DualWaveRepository,
    isTablet: Boolean,
    localIp: String,
    ctrlPort: Int,
    pin: String,
    discovered: List<DiscoveredPeerDto>,
    shizukuStatus: ShizukuStatus,
    captureActive: Boolean,
    onOpenQrScanner: () -> Unit,
    onConnectedJumpHome: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    val scope = rememberCoroutineScope()
    var showManualFallback by remember { mutableStateOf(false) }
    var qrUriInput by remember { mutableStateOf("") }
    var manualPin by remember { mutableStateOf("") }
    var pairingBusy by remember { mutableStateOf(false) }

    AdaptiveTwoPane(
        isTablet = isTablet,
        left = {
            // Primary QR Scan Hero Card
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(
                        Brush.linearGradient(
                            colors = listOf(palette.accentLink.copy(alpha = 0.14f), palette.bg1),
                        )
                    )
                    .border(1.dp, palette.accentLink.copy(alpha = 0.42f), RoundedCornerShape(16.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("扫码一秒直连电脑", fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, color = palette.textPrimary)
                Text(
                    "对准电脑端 DualWave「配对 / USB」弹窗里的二维码，自动完成 X25519 + Ed25519 加密握手，零手动输入。",
                    fontSize = 12.sp,
                    color = palette.textSecondary,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = onOpenQrScanner,
                        modifier = Modifier.weight(1.3f),
                        shape = RoundedCornerShape(11.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = palette.accentLink,
                            contentColor = Color(0xFF04161F),
                        ),
                    ) {
                        Text("打开摄像头扫码", fontSize = 13.sp, fontWeight = FontWeight.Bold)
                    }
                    OutlinedButton(
                        enabled = !pairingBusy,
                        onClick = {
                            pairingBusy = true
                            scope.launch {
                                val res = repo.connectUsbAsync()
                                pairingBusy = false
                                if (res.isSuccess) onConnectedJumpHome()
                            }
                        },
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(11.dp),
                    ) {
                        Text("USB 隧道直连", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
            }

            // LAN Auto-Discovery + Collapsible Manual Fallback
            AcousticCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("局域网发现的电脑", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    OutlinedButton(
                        onClick = { repo.refreshSnapshot() },
                        shape = RoundedCornerShape(8.dp),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                    ) {
                        Text("刷新", fontSize = 11.5.sp)
                    }
                }

                if (discovered.isEmpty()) {
                    Text(
                        "正在局域网广播发现中… 请确认电脑端 DualWave 已启动并与手机同连 Wi-Fi（也可直接点上方「打开摄像头扫码」）。",
                        fontSize = 12.sp,
                        color = palette.textSecondary,
                    )
                } else {
                    discovered.forEach { peer ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(11.dp))
                                .background(palette.bg2)
                                .border(1.dp, palette.border, RoundedCornerShape(11.dp))
                                .padding(11.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(peer.deviceName, fontWeight = FontWeight.Bold, color = palette.textPrimary)
                                Text(
                                    "${peer.ip}:${peer.ctrlPort}",
                                    fontSize = 11.sp,
                                    fontFamily = FontFamily.Monospace,
                                    color = palette.textSecondary,
                                )
                            }
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Button(
                                    enabled = !pairingBusy,
                                    onClick = {
                                        pairingBusy = true
                                        scope.launch {
                                            val res = repo.reconnectTrustedAsync(peer.ip, peer.ctrlPort, false)
                                            pairingBusy = false
                                            if (res.isSuccess) onConnectedJumpHome()
                                        }
                                    },
                                    shape = RoundedCornerShape(9.dp),
                                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                                ) {
                                    Text("一键重连", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                                }
                            }
                        }
                    }
                }

                // Collapsible Manual Fallback (keeps screen ultra-clean!)
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(11.dp))
                        .background(palette.bg2)
                        .border(1.dp, palette.border, RoundedCornerShape(11.dp))
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { showManualFallback = !showManualFallback },
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            "手动输入 6 位 PIN 或粘贴 URI（兜底方式）",
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = palette.textSecondary,
                        )
                        Text(if (showManualFallback) "▴" else "▾", color = palette.textSecondary)
                    }

                    AnimatedVisibility(visible = showManualFallback) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (discovered.isNotEmpty()) {
                                OutlinedTextField(
                                    value = manualPin,
                                    onValueChange = { if (it.length <= 6) manualPin = it },
                                    label = { Text("输入电脑 6 位配对码") },
                                    singleLine = true,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                                    modifier = Modifier.fillMaxWidth(),
                                )
                                val firstPeer = discovered.first()
                                Button(
                                    enabled = manualPin.length == 6 && !pairingBusy,
                                    onClick = {
                                        pairingBusy = true
                                        scope.launch {
                                            val res = repo.pairLanAsync(
                                                firstPeer.ip,
                                                firstPeer.ctrlPort,
                                                firstPeer.pubkeyHex,
                                                manualPin,
                                            )
                                            pairingBusy = false
                                            if (res.isSuccess) onConnectedJumpHome()
                                        }
                                    },
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    Text("用 6 位 PIN 配对 ${firstPeer.deviceName}")
                                }
                            }

                            OutlinedTextField(
                                value = qrUriInput,
                                onValueChange = { qrUriInput = it },
                                label = { Text("粘贴配对 URI (dualwave://pair?...)") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedButton(
                                enabled = qrUriInput.isNotBlank() && !pairingBusy,
                                onClick = {
                                    val parsed = PairingUriParser.parse(qrUriInput.trim())
                                    if (parsed != null) {
                                        pairingBusy = true
                                        scope.launch {
                                            val res = repo.pairLanAsync(parsed.ip, parsed.port, parsed.pubkeyHex, parsed.pin)
                                            pairingBusy = false
                                            if (res.isSuccess) onConnectedJumpHome()
                                        }
                                    }
                                },
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text("通过 URI 加密配对")
                            }
                        }
                    }
                }
            }
        },
        right = {
            // Shizuku Zero-Popup Card
            AcousticCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Shizuku 零弹窗增强模式", fontSize = 12.sp, color = palette.accentLink, fontWeight = FontWeight.Bold)
                    Text("可选 · 无需 Root", fontSize = 10.5.sp, color = palette.accentLive, fontFamily = FontFamily.Monospace)
                }
                Text(
                    "通过 Shizuku 权限调用 REMOTE_SUBMIX：免录屏授权弹窗、突破大部分 App 防捕获限制，并彻底静音手机外放。",
                    fontSize = 12.sp,
                    color = palette.textSecondary,
                )
                val statusText = when (shizukuStatus) {
                    ShizukuStatus.NOT_INSTALLED_OR_STOPPED -> "状态：未检测到运行中的 Shizuku（标准模式不受影响）"
                    ShizukuStatus.PERMISSION_REQUIRED -> "状态：Shizuku 已运行，等待授权"
                    ShizukuStatus.READY -> "状态：Shizuku 已就绪，可启用增强推流"
                    ShizukuStatus.CAPTURING -> "状态：Shizuku 增强推流运行中"
                }
                Text(
                    statusText,
                    fontSize = 12.sp,
                    color = if (shizukuStatus == ShizukuStatus.CAPTURING) palette.accentLive else palette.textPrimary,
                    fontWeight = FontWeight.SemiBold,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    when (shizukuStatus) {
                        ShizukuStatus.PERMISSION_REQUIRED -> {
                            Button(onClick = { repo.requestShizukuPermission() }) { Text("申请 Shizuku 授权") }
                        }
                        ShizukuStatus.READY -> {
                            Button(onClick = { repo.startShizukuCapture() }) { Text("启用 Shizuku 推流") }
                        }
                        ShizukuStatus.CAPTURING -> {
                            OutlinedButton(onClick = { repo.stopSourceCapture() }) { Text("停止增强捕获") }
                        }
                        ShizukuStatus.NOT_INSTALLED_OR_STOPPED -> {
                            OutlinedButton(onClick = { repo.refreshSnapshot() }) { Text("重新检测 Shizuku") }
                        }
                    }
                    if (captureActive) {
                        OutlinedButton(onClick = { repo.disconnect() }) { Text("断开连接") }
                    }
                }
            }

            // Local Reverse Pairing Card
            AcousticCard {
                Text("本机反向被连信息", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(11.dp))
                        .background(palette.bg2)
                        .border(1.dp, palette.border, RoundedCornerShape(11.dp))
                        .padding(12.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column {
                        Text("本机局域网地址", fontSize = 11.sp, color = palette.textSecondary)
                        Text(
                            "$localIp:$ctrlPort",
                            fontFamily = FontFamily.Monospace,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Bold,
                            color = palette.textPrimary,
                        )
                    }
                    Column(horizontalAlignment = Alignment.End) {
                        Text("6 位配对码", fontSize = 11.sp, color = palette.textSecondary)
                        Text(
                            pin,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 20.sp,
                            fontWeight = FontWeight.ExtraBold,
                            color = palette.accentLink,
                        )
                    }
                }
            }
        },
    )
}

@Composable
private fun SettingsTab(
    repo: DualWaveRepository,
    isTablet: Boolean,
    prefs: MobilePreferences,
    dsp: DspSettingsDto,
    batteryWhitelisted: Boolean,
    onRequestBatteryWhitelist: () -> Unit,
    onOpenAppSettings: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    var subTab by remember { mutableIntStateOf(0) }
    val categories = listOf("常规与保活", "外观与 UI 风格", "音频与耳机", "更多与扩展（预留）")

    val subNav: @Composable () -> Unit = {
        if (isTablet) {
            AcousticCard {
                Text("设置分类", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                categories.forEachIndexed { idx, label ->
                    val selected = subTab == idx
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (selected) palette.accentDsp.copy(alpha = 0.16f) else palette.bg2)
                            .border(
                                1.dp,
                                if (selected) palette.accentDsp else palette.border,
                                RoundedCornerShape(10.dp),
                            )
                            .clickable { subTab = idx }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                    ) {
                        Text(
                            label,
                            fontSize = 13.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                            color = palette.textPrimary,
                        )
                    }
                }
            }
        } else {
            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
            ) {
                categories.forEachIndexed { idx, label ->
                    FilterChip(
                        selected = subTab == idx,
                        onClick = { subTab = idx },
                        label = { Text(label, fontSize = 12.sp) },
                    )
                }
            }
        }
    }

    val detailPane: @Composable () -> Unit = {
        when (subTab) {
            0 -> {
                AcousticCard {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("后台保活与权限自检", fontSize = 12.sp, color = palette.accentLink, fontWeight = FontWeight.Bold)
                        Text(
                            if (batteryWhitelisted) "● 状态健康" else "● 待授权",
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                            color = if (batteryWhitelisted) palette.accentLive else palette.accentWarn,
                        )
                    }

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(11.dp))
                            .background(palette.bg2)
                            .border(1.dp, palette.border, RoundedCornerShape(11.dp))
                            .padding(11.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                if (batteryWhitelisted) "已加入电池免优化白名单" else "未加入电池免优化白名单",
                                fontWeight = FontWeight.Bold,
                                color = if (batteryWhitelisted) palette.accentLive else palette.accentWarn,
                                fontSize = 13.sp,
                            )
                            Text(
                                "防止息屏进入 Doze 休眠断网；国产 ROM 建议同时开启「允许高耗电」与「允许自启动」",
                                fontSize = 11.sp,
                                color = palette.textSecondary,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        if (!batteryWhitelisted) {
                            Button(
                                onClick = onRequestBatteryWhitelist,
                                shape = RoundedCornerShape(9.dp),
                            ) {
                                Text("申请白名单", fontSize = 12.sp)
                            }
                        }
                    }

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = onOpenAppSettings) { Text("系统应用详情（自启/耗电）", fontSize = 12.sp) }
                        OutlinedButton(onClick = { repo.refreshKeepAliveStatus() }) { Text("重新检测", fontSize = 12.sp) }
                    }

                    SettingSwitchRow(
                        title = "低延迟保活锁（WakeLock + Wi-Fi 锁 + MediaSession）",
                        subtitle = "防止熄屏后 Wi-Fi 进省电模式抖动，并在 OriginOS / HyperOS 下提升后台存活率",
                        checked = prefs.keepAliveLocksEnabled,
                        onCheckedChange = { repo.updatePreferences(prefs.copy(keepAliveLocksEnabled = it)) },
                    )

                    SettingSwitchRow(
                        title = "开机自动启动后台服务",
                        subtitle = "重启后自动拉起前台音频服务等待 PC 连接（需系统允许自启动）",
                        checked = prefs.autostartOnBoot,
                        onCheckedChange = { repo.updatePreferences(prefs.copy(autostartOnBoot = it)) },
                    )
                }

                AcousticCard {
                    Text("返回退出主界面时：", fontSize = 13.5.sp, fontWeight = FontWeight.Bold, color = palette.textPrimary)
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.clickable {
                                repo.updatePreferences(prefs.copy(backAction = "background"))
                            },
                        ) {
                            RadioButton(
                                selected = prefs.backAction == "background",
                                onClick = { repo.updatePreferences(prefs.copy(backAction = "background")) },
                            )
                            Text("退居后台保持运行", fontSize = 13.sp, color = palette.textPrimary)
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.clickable {
                                repo.updatePreferences(prefs.copy(backAction = "exit"))
                            },
                        ) {
                            RadioButton(
                                selected = prefs.backAction == "exit",
                                onClick = { repo.updatePreferences(prefs.copy(backAction = "exit")) },
                            )
                            Text("断开并完全退出", fontSize = 13.sp, color = palette.textPrimary)
                        }
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.clickable {
                            repo.updatePreferences(prefs.copy(rememberBackChoice = !prefs.rememberBackChoice))
                        },
                    ) {
                        Checkbox(
                            checked = prefs.rememberBackChoice,
                            onCheckedChange = { repo.updatePreferences(prefs.copy(rememberBackChoice = it)) },
                        )
                        Text("记住我的选择（不勾选则每次按返回键询问）", fontSize = 12.sp, color = palette.textSecondary)
                    }
                }
            }

            1 -> {
                AcousticCard {
                    Text("颜色主题", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    SegmentedSwitch(
                        options = listOf("system" to "跟随系统", "dark" to "深色模式", "light" to "浅色模式"),
                        selectedId = prefs.colorScheme,
                        activeColor = palette.accentDsp,
                        activeTextColor = Color.White,
                        onSelect = { repo.updatePreferences(prefs.copy(colorScheme = it)) },
                    )

                    Spacer(Modifier.height(4.dp))
                    Text("UI 风格预设（默认保持声学工作台风格不变）", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    val styles = listOf(
                        Triple("acoustic_studio", "声学工作台（默认）", listOf(Color(0xFF18181C), Color(0xFFE63462), Color(0xFF00B8E6))),
                        Triple("minimal_glass", "极简柔雾（钢蓝青绿）", listOf(Color(0xFF1A1F28), Color(0xFF3B82F6), Color(0xFF2DD4BF))),
                        Triple("cyber_console", "硬核控制台（翡翠锐角）", listOf(Color(0xFF111513), Color(0xFF10B981), Color(0xFFF59E0B))),
                    )
                    styles.forEach { (id, title, swatches) ->
                        val selected = prefs.uiStyle == id
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(11.dp))
                                .background(palette.bg2)
                                .border(
                                    if (selected) 1.5.dp else 1.dp,
                                    if (selected) palette.accentDsp else palette.border,
                                    RoundedCornerShape(11.dp),
                                )
                                .clickable { repo.updatePreferences(prefs.copy(uiStyle = id)) }
                                .padding(12.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(title, fontWeight = FontWeight.SemiBold, color = palette.textPrimary, fontSize = 13.sp)
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                swatches.forEach { c ->
                                    Box(
                                        modifier = Modifier
                                            .size(14.dp)
                                            .clip(CircleShape)
                                            .background(c)
                                            .border(1.dp, Color.White.copy(alpha = 0.25f), CircleShape),
                                    )
                                }
                            }
                        }
                    }
                }
            }

            2 -> {
                AcousticCard {
                    Text("音频与耳机联动", fontSize = 12.sp, color = palette.textSecondary, fontWeight = FontWeight.Bold)
                    SettingSwitchRow(
                        title = "插拔耳机自动切换中枢角色",
                        subtitle = "连入耳机自动切为本机混音中枢，拔出自动切回发送端",
                        checked = prefs.autoSwitchHubOnHeadphone,
                        onCheckedChange = { repo.updatePreferences(prefs.copy(autoSwitchHubOnHeadphone = it)) },
                    )
                    SettingSwitchRow(
                        title = "本机中枢启用系统全局 DynamicsProcessing EQ",
                        subtitle = "让网易云 / B 站等本机应用同步生效当前 EQ 调音方案",
                        checked = prefs.enableSystemEq,
                        onCheckedChange = { repo.updatePreferences(prefs.copy(enableSystemEq = it)) },
                    )
                    SettingSwitchRow(
                        title = "关闭 DSP 电源时 0 延迟纯真 Bypass",
                        subtitle = "彻底跳过 Maximizer，关闭音效时零附加延迟",
                        checked = dsp.trueBypassWhenOff,
                        onCheckedChange = { repo.setDspSettings(dsp.copy(trueBypassWhenOff = it)) },
                    )
                }
            }

            else -> {
                AcousticCard {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("DualWave · 虚拟双模耳机中枢", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = palette.textPrimary)
                        Text("v1.2.0 · 终版", fontSize = 11.5.sp, fontWeight = FontWeight.Bold, color = palette.accentLink)
                    }
                    Text(
                        "声学双波环品牌视觉 · 1:1 FxSound DSP 引擎 · X25519 + ChaCha20-Poly1305 加密无损局域网 / USB 隧道 · 离线 CameraX 扫码秒连（AGPL-3.0）",
                        fontSize = 11.5.sp,
                        color = palette.textSecondary,
                        lineHeight = 18.sp,
                    )
                }
                AcousticCard {
                    Text("更多与扩展（预留槽位）", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = palette.textPrimary)
                    Text(
                        "已预留持久化配置槽（MobilePreferences.extensionsJson）与模块化设置分组，后续可直接追加：",
                        fontSize = 12.sp,
                        color = palette.textSecondary,
                    )
                    Text(
                        "• 同 Wi-Fi 自动静默重连上次配对电脑\n• 二期「本机耳机给 PC 当虚拟麦」回传开关\n• 多端群控与平板悬浮迷你控制器",
                        fontSize = 12.sp,
                        color = palette.textSecondary,
                        lineHeight = 20.sp,
                    )
                }
            }
        }
    }

    AdaptiveTwoPane(
        isTablet = isTablet,
        leftWeight = 0.42f,
        rightWeight = 1.0f,
        left = { subNav() },
        right = { detailPane() },
    )
}

// =========================================================================
// Studio Custom Controls (Vertical EQ Fader, Numeric Chip, Segmented Switch, Vector Glyphs)
// =========================================================================

@Composable
private fun ChannelVolumeBox(
    label: String,
    volume: Float,
    muted: Boolean,
    rmsDb: Float,
    onVolumeChange: (Float) -> Unit,
    onToggleMute: () -> Unit,
    onTapNumeric: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    val meterRatio = ((rmsDb + 70f) / 70f).coerceIn(0f, 1f)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(palette.bg2)
            .border(1.dp, palette.border, RoundedCornerShape(12.dp))
            .padding(horizontal = 11.dp, vertical = 9.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(label, fontSize = 12.5.sp, fontWeight = FontWeight.Bold, color = palette.textPrimary)
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                NumericPill(
                    text = "${(volume * 100f).roundToInt()}%",
                    onClick = onTapNumeric,
                )
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(7.dp))
                        .background(if (muted) palette.accentDsp.copy(alpha = 0.16f) else palette.bg1)
                        .border(
                            1.dp,
                            if (muted) palette.accentDsp else palette.border,
                            RoundedCornerShape(7.dp),
                        )
                        .clickable(onClick = onToggleMute)
                        .padding(horizontal = 8.dp, vertical = 3.dp),
                ) {
                    Text(
                        if (muted) "已静" else "静音",
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (muted) palette.accentDsp else palette.textSecondary,
                    )
                }
            }
        }
        Slider(
            value = volume,
            onValueChange = onVolumeChange,
            valueRange = 0f..1.5f,
            colors = SliderDefaults.colors(
                thumbColor = palette.accentDsp,
                activeTrackColor = palette.accentDsp,
                inactiveTrackColor = palette.borderStrong,
            ),
        )
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(4.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(palette.border),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(meterRatio)
                    .fillMaxHeight()
                    .background(palette.accentLive),
            )
        }
    }
}

@Composable
private fun VerticalEqBandColumn(
    hzLabel: String,
    gainDb: Float,
    onGainChange: (Float) -> Unit,
    onTapNumeric: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    var trackHeightPx by remember { mutableIntStateOf(1) }

    Column(
        modifier = Modifier.width(38.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        NumericPill(
            text = if (gainDb > 0f) "+${String.format("%.1f", gainDb)}" else String.format("%.1f", gainDb),
            compact = true,
            onClick = onTapNumeric,
        )

        Box(
            modifier = Modifier
                .width(34.dp)
                .height(124.dp)
                .onSizeChanged { trackHeightPx = it.height.coerceAtLeast(1) }
                .pointerInput(Unit) {
                    detectTapGestures(
                        onDoubleTap = { onGainChange(0f) },
                        onTap = { offset ->
                            val ratio = (1f - (offset.y / trackHeightPx.toFloat())).coerceIn(0f, 1f)
                            val raw = -12f + ratio * 24f
                            val snapped = (raw * 2f).roundToInt() / 2f
                            onGainChange(snapped.coerceIn(-12f, 12f))
                        },
                    )
                }
                .pointerInput(Unit) {
                    detectVerticalDragGestures { change, _ ->
                        change.consume()
                        val ratio = (1f - (change.position.y / trackHeightPx.toFloat())).coerceIn(0f, 1f)
                        val raw = -12f + ratio * 24f
                        val snapped = (raw * 2f).roundToInt() / 2f
                        onGainChange(snapped.coerceIn(-12f, 12f))
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val cx = size.width / 2f
                val padY = 8.dp.toPx()
                val usableH = (size.height - padY * 2f).coerceAtLeast(1f)
                val zeroY = padY + usableH * 0.5f
                val norm = ((12f - gainDb.coerceIn(-12f, 12f)) / 24f).coerceIn(0f, 1f)
                val thumbY = padY + usableH * norm

                // Track background
                drawLine(
                    color = palette.borderStrong,
                    start = Offset(cx, padY),
                    end = Offset(cx, size.height - padY),
                    strokeWidth = 5.dp.toPx(),
                    cap = StrokeCap.Round,
                )
                // Zero-dB center tick
                drawLine(
                    color = palette.textSecondary.copy(alpha = 0.72f).copy(alpha = 0.7f),
                    start = Offset(cx - 7.dp.toPx(), zeroY),
                    end = Offset(cx + 7.dp.toPx(), zeroY),
                    strokeWidth = 1.dp.toPx(),
                )
                // Active bipolar crimson fill from 0 dB to thumb
                drawLine(
                    color = palette.accentDsp,
                    start = Offset(cx, zeroY),
                    end = Offset(cx, thumbY),
                    strokeWidth = 5.dp.toPx(),
                    cap = StrokeCap.Round,
                )
                // Thumb outer ring + crimson core
                drawCircle(color = palette.bg1, radius = 8.dp.toPx(), center = Offset(cx, thumbY))
                drawCircle(color = palette.accentDsp, radius = 6.dp.toPx(), center = Offset(cx, thumbY))
            }
        }

        Text(
            text = hzLabel,
            fontSize = 10.sp,
            fontFamily = FontFamily.Monospace,
            color = palette.textSecondary.copy(alpha = 0.72f),
            maxLines = 1,
        )
    }
}

@Composable
private fun SegmentedSwitch(
    options: List<Pair<String, String>>,
    selectedId: String,
    activeColor: Color,
    activeTextColor: Color,
    onSelect: (String) -> Unit,
) {
    val palette = LocalDualWavePalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(palette.bg2)
            .border(1.dp, palette.border, RoundedCornerShape(12.dp))
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        options.forEach { (id, label) ->
            val selected = id == selectedId
            Box(
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(9.dp))
                    .background(if (selected) activeColor else Color.Transparent)
                    .clickable { onSelect(id) }
                    .padding(vertical = 8.dp, horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.Bold,
                    color = if (selected) activeTextColor else palette.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun NumericPill(
    text: String,
    compact: Boolean = false,
    onClick: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(palette.bg2.copy(alpha = 0.7f))
            .border(1.dp, palette.border, RoundedCornerShape(6.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = if (compact) 4.dp else 7.dp, vertical = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            fontSize = if (compact) 9.5.sp else 11.5.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.SemiBold,
            color = palette.textPrimary,
            maxLines = 1,
        )
    }
}

@Composable
private fun NumericInputDialog(
    request: NumericEditRequest,
    onDismiss: () -> Unit,
) {
    val palette = LocalDualWavePalette.current
    val initialText = if (request.decimals == 0) {
        request.initialValue.roundToInt().toString()
    } else {
        String.format("%.${request.decimals}f", request.initialValue)
    }
    var draft by remember(request) { mutableStateOf(initialText) }

    fun submit() {
        val parsed = draft.trim().replace("%", "").replace("dB", "", ignoreCase = true).toFloatOrNull()
        if (parsed != null) {
            val clamped = parsed.coerceIn(request.min, request.max)
            val inv = (1f / request.step).roundToInt().coerceAtLeast(1)
            val snapped = (clamped * inv).roundToInt().toFloat() / inv
            request.onConfirm(snapped)
        }
        onDismiss()
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.bg1,
        title = { Text(request.title, fontSize = 15.sp, fontWeight = FontWeight.Bold, color = palette.textPrimary) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    "允许范围：${request.min}${request.suffix} ~ ${request.max}${request.suffix}",
                    fontSize = 11.5.sp,
                    color = palette.textSecondary,
                    fontFamily = FontFamily.Monospace,
                )
                OutlinedTextField(
                    value = draft,
                    onValueChange = { draft = it },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Decimal,
                        imeAction = ImeAction.Done,
                    ),
                    keyboardActions = KeyboardActions(onDone = { submit() }),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        dismissButton = {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(onClick = {
                    request.onConfirm(request.defaultValue)
                    onDismiss()
                }) {
                    Text("复位默认", color = palette.accentLink)
                }
                TextButton(onClick = onDismiss) { Text("取消") }
            }
        },
        confirmButton = {
            Button(onClick = { submit() }) { Text("确定") }
        },
    )
}

@Composable
private fun BackExitConfirmDialog(
    defaultAction: String,
    onDismiss: () -> Unit,
    onConfirm: (String, Boolean) -> Unit,
) {
    val palette = LocalDualWavePalette.current
    var action by remember { mutableStateOf(defaultAction) }
    var rememberChoice by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.bg1,
        title = { Text("返回退出主界面时：", fontSize = 16.sp, fontWeight = FontWeight.Bold, color = palette.textPrimary) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.clickable { action = "background" },
                ) {
                    RadioButton(selected = action == "background", onClick = { action = "background" })
                    Text("退居后台保持双模运行", color = palette.textPrimary, fontSize = 14.sp)
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.clickable { action = "exit" },
                ) {
                    RadioButton(selected = action == "exit", onClick = { action = "exit" })
                    Text("断开连接并完全退出", color = palette.textPrimary, fontSize = 14.sp)
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.clickable { rememberChoice = !rememberChoice },
                ) {
                    Checkbox(checked = rememberChoice, onCheckedChange = { rememberChoice = it })
                    Text("记住我的选择", color = palette.textSecondary, fontSize = 13.sp)
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("取消") }
        },
        confirmButton = {
            Button(onClick = { onConfirm(action, rememberChoice) }) { Text("确定") }
        },
    )
}

@Composable
private fun MultipointNoticeDialog(
    onAcknowledge: () -> Unit,
) {
    val palette = LocalDualWavePalette.current

    Dialog(
        onDismissRequest = {},
        properties = DialogProperties(
            dismissOnBackPress = false,
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false,
        ),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .widthIn(max = 440.dp)
                .clip(RoundedCornerShape(palette.cardCorner + 4.dp))
                .background(palette.bg1)
                .border(1.dp, palette.borderStrong, RoundedCornerShape(palette.cardCorner + 4.dp))
                .padding(horizontal = 18.dp, vertical = 18.dp),
            verticalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.Top,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(38.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(palette.accentDsp.copy(alpha = 0.15f))
                            .border(1.dp, palette.accentDsp.copy(alpha = 0.42f), RoundedCornerShape(10.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Canvas(modifier = Modifier.size(20.dp)) {
                            val stroke = Stroke(width = size.minDimension * 0.11f, cap = StrokeCap.Round)
                            drawArc(
                                color = palette.accentDsp,
                                startAngle = 180f,
                                sweepAngle = 180f,
                                useCenter = false,
                                topLeft = Offset(size.width * 0.14f, size.height * 0.12f),
                                size = Size(size.width * 0.72f, size.height * 0.72f),
                                style = stroke,
                            )
                            drawRoundRect(
                                color = palette.accentDsp,
                                topLeft = Offset(size.width * 0.08f, size.height * 0.50f),
                                size = Size(size.width * 0.20f, size.height * 0.36f),
                                cornerRadius = CornerRadius(size.width * 0.10f),
                                style = stroke,
                            )
                            drawRoundRect(
                                color = palette.accentDsp,
                                topLeft = Offset(size.width * 0.72f, size.height * 0.50f),
                                size = Size(size.width * 0.20f, size.height * 0.36f),
                                cornerRadius = CornerRadius(size.width * 0.10f),
                                style = stroke,
                            )
                            drawCircle(
                                color = palette.accentDsp,
                                radius = size.minDimension * 0.08f,
                                center = Offset(size.width * 0.50f, size.height * 0.68f),
                            )
                        }
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "请关闭耳机「双连接」",
                            fontSize = 15.5.sp,
                            fontWeight = FontWeight.Bold,
                            color = palette.textPrimary,
                        )
                        Text(
                            text = "有双连功能的耳机请只连一台设备",
                            fontSize = 11.5.sp,
                            color = palette.textSecondary,
                        )
                    }
                }
                Spacer(Modifier.width(8.dp))
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(palette.accentLink.copy(alpha = 0.14f))
                        .border(1.dp, palette.accentLink.copy(alpha = 0.38f), RoundedCornerShape(999.dp))
                        .padding(horizontal = 8.dp, vertical = 3.dp),
                ) {
                    Text(
                        text = "仅一次",
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = palette.accentLink,
                    )
                }
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(palette.bg2)
                    .border(1.dp, palette.border, RoundedCornerShape(10.dp))
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    Box(
                        modifier = Modifier
                            .padding(top = 1.dp)
                            .size(20.dp)
                            .clip(RoundedCornerShape(6.dp))
                            .background(palette.accentDsp.copy(alpha = 0.16f))
                            .border(1.dp, palette.accentDsp.copy(alpha = 0.45f), RoundedCornerShape(6.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("✕", fontSize = 11.sp, fontWeight = FontWeight.ExtraBold, color = palette.accentDsp)
                    }
                    Text(
                        text = buildAnnotatedString {
                            append("若耳机支持")
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = palette.textPrimary)) {
                                append("蓝牙一拖二 / 2.4G+蓝牙双连")
                            }
                            append("，请先在耳机 App 或蓝牙设置中")
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = palette.textPrimary)) {
                                append("关闭双连接")
                            }
                            append("，避免同时连电脑和手机互相抢占通道。")
                        },
                        fontSize = 12.5.sp,
                        lineHeight = 18.sp,
                        color = palette.textSecondary,
                        modifier = Modifier.weight(1f),
                    )
                }

                HorizontalDivider(color = palette.border, thickness = 1.dp)

                Row(
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    Box(
                        modifier = Modifier
                            .padding(top = 1.dp)
                            .size(20.dp)
                            .clip(RoundedCornerShape(6.dp))
                            .background(palette.accentLive.copy(alpha = 0.16f))
                            .border(1.dp, palette.accentLive.copy(alpha = 0.45f), RoundedCornerShape(6.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("✓", fontSize = 11.sp, fontWeight = FontWeight.ExtraBold, color = palette.accentLive)
                    }
                    Text(
                        text = buildAnnotatedString {
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = palette.textPrimary)) {
                                append("耳机只连电脑或只连手机其中一个")
                            }
                            append("，双设备无损混音与无缝切换全部交给 ")
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = palette.textPrimary)) {
                                append("DualWave")
                            }
                            append(" 统一接管。")
                        },
                        fontSize = 12.5.sp,
                        lineHeight = 18.sp,
                        color = palette.textSecondary,
                        modifier = Modifier.weight(1f),
                    )
                }
            }

            Button(
                onClick = onAcknowledge,
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(10.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = palette.accentDsp,
                    contentColor = Color.White,
                ),
                contentPadding = PaddingValues(vertical = 11.dp),
            ) {
                Text("我知道了，不再提示", fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}

@Composable
private fun SettingSwitchRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    val palette = LocalDualWavePalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(11.dp))
            .background(palette.bg2)
            .border(1.dp, palette.border, RoundedCornerShape(11.dp))
            .clickable { onCheckedChange(!checked) }
            .padding(horizontal = 12.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = palette.textPrimary)
            Text(subtitle, fontSize = 11.sp, color = palette.textSecondary)
        }
        Spacer(Modifier.width(10.dp))
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Color.White,
                checkedTrackColor = palette.accentDsp,
            ),
        )
    }
}

@Composable
private fun EffectSlider(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    step: Float,
    defaultVal: Float,
    onRequestNumericEdit: (NumericEditRequest) -> Unit,
    onChange: (Float) -> Unit,
) {
    val palette = LocalDualWavePalette.current
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(label, fontSize = 12.sp, color = palette.textPrimary)
            NumericPill(
                text = String.format("%.1f", value),
                onClick = {
                    onRequestNumericEdit(
                        NumericEditRequest(
                            title = label,
                            initialValue = value,
                            min = range.start,
                            max = range.endInclusive,
                            step = step,
                            decimals = 1,
                            suffix = "",
                            defaultValue = defaultVal,
                            onConfirm = onChange,
                        )
                    )
                },
            )
        }
        Slider(
            value = value.coerceIn(range.start, range.endInclusive),
            onValueChange = { raw ->
                val inv = (1f / step).roundToInt().coerceAtLeast(1)
                val snapped = (raw * inv).roundToInt().toFloat() / inv
                onChange(snapped.coerceIn(range.start, range.endInclusive))
            },
            valueRange = range,
            colors = SliderDefaults.colors(
                thumbColor = palette.accentDsp,
                activeTrackColor = palette.accentDsp,
                inactiveTrackColor = palette.borderStrong,
            ),
        )
    }
}

@Composable
private fun SyncStatusPill(text: String) {
    val palette = LocalDualWavePalette.current
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(999.dp))
            .background(palette.accentLive.copy(alpha = 0.14f))
            .border(1.dp, palette.accentLive.copy(alpha = 0.44f), RoundedCornerShape(999.dp))
            .padding(horizontal = 7.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Box(
            modifier = Modifier
                .size(5.dp)
                .clip(CircleShape)
                .background(palette.accentLive),
        )
        Text(
            text = text,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            color = palette.accentLive,
            maxLines = 1,
        )
    }
}

@Composable
private fun AcousticCard(
    highlight: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalDualWavePalette.current
    val borderColor by animateColorAsState(
        targetValue = if (highlight) palette.accentLive else palette.border,
        animationSpec = tween(durationMillis = 260),
        label = "acoustic_card_border",
    )
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(palette.bg1)
            .border(if (highlight) 1.5.dp else 1.dp, borderColor, RoundedCornerShape(16.dp))
            .padding(13.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        content = content,
    )
}

// =========================================================================
// Crisp Lightweight Vector Glyphs (zero icon-pack APK bloat)
// =========================================================================

@Composable
private fun PowerGlyph(color: Color, size: Dp) {
    Canvas(modifier = Modifier.size(size)) {
        val sw = 2.2.dp.toPx()
        val pad = sw
        drawArc(
            color = color,
            startAngle = -55f,
            sweepAngle = 290f,
            useCenter = false,
            topLeft = Offset(pad, pad),
            size = Size(this.size.width - pad * 2, this.size.height - pad * 2),
            style = Stroke(width = sw, cap = StrokeCap.Round),
        )
        drawLine(
            color = color,
            start = Offset(this.size.width / 2f, pad * 0.4f),
            end = Offset(this.size.width / 2f, this.size.height * 0.48f),
            strokeWidth = sw,
            cap = StrokeCap.Round,
        )
    }
}

@Composable
private fun QrScanGlyph(color: Color, size: Dp) {
    Canvas(modifier = Modifier.size(size)) {
        val sw = 2.dp.toPx()
        val w = this.size.width
        val h = this.size.height
        val pad = sw * 0.6f
        val arm = w * 0.28f
        val st = Stroke(width = sw, cap = StrokeCap.Round)

        val corners = Path().apply {
            moveTo(pad, pad + arm); lineTo(pad, pad); lineTo(pad + arm, pad)
            moveTo(w - pad - arm, pad); lineTo(w - pad, pad); lineTo(w - pad, pad + arm)
            moveTo(pad, h - pad - arm); lineTo(pad, h - pad); lineTo(pad + arm, h - pad)
            moveTo(w - pad - arm, h - pad); lineTo(w - pad, h - pad); lineTo(w - pad, h - pad - arm)
        }
        drawPath(corners, color = color, style = st)
        drawLine(
            color = color,
            start = Offset(w * 0.24f, h * 0.5f),
            end = Offset(w * 0.76f, h * 0.5f),
            strokeWidth = sw,
            cap = StrokeCap.Round,
        )
    }
}

@Composable
private fun NavVectorIcon(type: NavIconType, color: Color) {
    Canvas(modifier = Modifier.size(20.dp)) {
        val sw = 1.9.dp.toPx()
        val st = Stroke(width = sw, cap = StrokeCap.Round)
        val w = size.width
        val h = size.height
        when (type) {
            NavIconType.HUB -> {
                // Headphones icon
                drawArc(
                    color = color,
                    startAngle = 180f,
                    sweepAngle = 180f,
                    useCenter = false,
                    topLeft = Offset(w * 0.14f, h * 0.14f),
                    size = Size(w * 0.72f, h * 0.72f),
                    style = st,
                )
                drawRoundRect(
                    color = color,
                    topLeft = Offset(w * 0.12f, h * 0.54f),
                    size = Size(w * 0.2f, h * 0.32f),
                    cornerRadius = CornerRadius(3.dp.toPx()),
                    style = st,
                )
                drawRoundRect(
                    color = color,
                    topLeft = Offset(w * 0.68f, h * 0.54f),
                    size = Size(w * 0.2f, h * 0.32f),
                    cornerRadius = CornerRadius(3.dp.toPx()),
                    style = st,
                )
            }
            NavIconType.DSP -> {
                // 3-slider EQ icon
                val xs = listOf(w * 0.22f, w * 0.5f, w * 0.78f)
                val ys = listOf(h * 0.62f, h * 0.34f, h * 0.54f)
                for (i in 0..2) {
                    drawLine(color, Offset(xs[i], h * 0.14f), Offset(xs[i], h * 0.86f), sw, StrokeCap.Round)
                    drawCircle(color, radius = 2.8.dp.toPx(), center = Offset(xs[i], ys[i]))
                }
            }
            NavIconType.LINK -> {
                // Wi-Fi / Link waves icon
                drawArc(color, 225f, 90f, false, Offset(w * 0.08f, h * 0.22f), Size(w * 0.84f, h * 0.84f), style = st)
                drawArc(color, 225f, 90f, false, Offset(w * 0.24f, h * 0.4f), Size(w * 0.52f, h * 0.52f), style = st)
                drawCircle(color, radius = 2.dp.toPx(), center = Offset(w * 0.5f, h * 0.78f))
            }
            NavIconType.SETTINGS -> {
                // Minimal studio gear ring
                drawCircle(color, radius = w * 0.16f, center = Offset(w * 0.5f, h * 0.5f), style = st)
                drawCircle(color, radius = w * 0.36f, center = Offset(w * 0.5f, h * 0.5f), style = st)
            }
        }
    }
}
