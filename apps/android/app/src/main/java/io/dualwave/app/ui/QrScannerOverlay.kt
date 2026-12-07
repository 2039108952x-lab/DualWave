package io.dualwave.app.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Size
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import java.util.EnumMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

enum class ScanPhase {
    SCANNING,
    CONNECTING,
    SUCCESS,
    ERROR,
}

/**
 * Pure offline ZXing QR decoder (zero Google Play Services required; works on OriginOS / HarmonyOS / tablets).
 */
object OfflineQrDecoder {
    private val qrHints: Map<DecodeHintType, Any> = EnumMap<DecodeHintType, Any>(DecodeHintType::class.java).apply {
        put(DecodeHintType.POSSIBLE_FORMATS, listOf(BarcodeFormat.QR_CODE))
        put(DecodeHintType.TRY_HARDER, true)
        put(DecodeHintType.CHARACTER_SET, "UTF-8")
    }

    fun newReader(): MultiFormatReader = MultiFormatReader().apply { setHints(qrHints) }

    fun decodeImageUri(context: Context, uri: Uri): String? {
        return try {
            val boundsOpts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            context.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, boundsOpts)
            }
            val maxDim = maxOf(boundsOpts.outWidth, boundsOpts.outHeight).coerceAtLeast(1)
            var sample = 1
            while (maxDim / sample > 1280) {
                sample *= 2
            }
            val decodeOpts = BitmapFactory.Options().apply {
                inSampleSize = sample
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            val bmp = context.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, decodeOpts)
            } ?: return null

            try {
                decodeBitmap(bmp)
            } finally {
                bmp.recycle()
            }
        } catch (_: Throwable) {
            null
        }
    }

    fun decodeBitmap(bmp: Bitmap): String? {
        val w = bmp.width
        val h = bmp.height
        val pixels = IntArray(w * h)
        bmp.getPixels(pixels, 0, w, 0, 0, w, h)
        val source = RGBLuminanceSource(w, h, pixels)
        val reader = newReader()
        return runCatching {
            reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))).text
        }.getOrNull() ?: runCatching {
            reader.reset()
            reader.decodeWithState(BinaryBitmap(GlobalHistogramBinarizer(source))).text
        }.getOrNull()
    }
}

/**
 * Full-screen Acoustic Studio QR Scanner overlay using CameraX + offline ZXing.
 * Supports torch toggle, album QR import, haptic lock-on feedback, and automatic one-scan pairing.
 */
@Composable
fun QrScannerOverlay(
    hasCameraPermission: Boolean,
    phase: ScanPhase,
    statusTitle: String,
    statusSubtitle: String,
    onRequestCameraPermission: () -> Unit,
    onPickAlbumQr: () -> Unit,
    onQrDecoded: (String) -> Unit,
    onClose: () -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val haptic = LocalHapticFeedback.current

    var torchEnabled by remember { mutableStateOf(false) }
    var boundCamera by remember { mutableStateOf<Camera?>(null) }
    var cameraError by remember { mutableStateOf<String?>(null) }
    val scanLocked = remember { AtomicBoolean(false) }

    // Unlock scanner automatically when returning to SCANNING state (e.g. after transient error)
    if (phase == ScanPhase.SCANNING) {
        scanLocked.set(false)
    } else {
        scanLocked.set(true)
    }

    val laserAnim = rememberInfiniteTransition(label = "qr_laser")
    val laserProgress by laserAnim.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1900, easing = LinearEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "laser_y",
    )

    val analyzerExecutor = remember { Executors.newSingleThreadExecutor() }
    val mainExecutor = remember(context) { ContextCompat.getMainExecutor(context) }

    DisposableEffect(Unit) {
        onDispose {
            try {
                ProcessCameraProvider.getInstance(context).get().unbindAll()
            } catch (_: Throwable) {
            }
            analyzerExecutor.shutdownNow()
        }
    }

    val cornerColor = when (phase) {
        ScanPhase.SUCCESS -> Color(0xFF22C55E)
        ScanPhase.CONNECTING -> Color(0xFF22C55E)
        ScanPhase.ERROR -> Color(0xFFE63462)
        ScanPhase.SCANNING -> Color(0xFF00B8E6)
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0xFF06080C)),
    ) {
        if (hasCameraPermission) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    val previewView = PreviewView(ctx).apply {
                        implementationMode = PreviewView.ImplementationMode.COMPATIBLE
                        scaleType = PreviewView.ScaleType.FILL_CENTER
                    }
                    val cameraProviderFuture = ProcessCameraProvider.getInstance(ctx)
                    cameraProviderFuture.addListener({
                        try {
                            val cameraProvider = cameraProviderFuture.get()
                            val preview = Preview.Builder().build().also {
                                it.surfaceProvider = previewView.surfaceProvider
                            }
                            @Suppress("DEPRECATION")
                            val analysis = ImageAnalysis.Builder()
                                .setTargetResolution(Size(1280, 720))
                                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                                .build()

                            val reader = OfflineQrDecoder.newReader()
                            var reusableY = ByteArray(0)
                            var frameIndex = 0

                            analysis.setAnalyzer(analyzerExecutor) { imageProxy ->
                                try {
                                    if (!scanLocked.get()) {
                                        val decoded = decodeYuvFrame(imageProxy, reader, frameIndex++) { needed ->
                                            if (reusableY.size < needed) {
                                                reusableY = ByteArray(needed)
                                            }
                                            reusableY
                                        }
                                        if (decoded != null && scanLocked.compareAndSet(false, true)) {
                                            mainExecutor.execute {
                                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                                onQrDecoded(decoded)
                                            }
                                        }
                                    }
                                } finally {
                                    imageProxy.close()
                                }
                            }

                            cameraProvider.unbindAll()
                            val selector = if (cameraProvider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                                CameraSelector.DEFAULT_BACK_CAMERA
                            } else {
                                CameraSelector.DEFAULT_FRONT_CAMERA
                            }
                            boundCamera = cameraProvider.bindToLifecycle(
                                lifecycleOwner,
                                selector,
                                preview,
                                analysis,
                            )
                            cameraError = null
                        } catch (t: Throwable) {
                            cameraError = "无法启动摄像头：${t.message ?: "请检查相机权限"}"
                        }
                    }, mainExecutor)
                    previewView
                },
            )
        }

        // Darkened vignette + transparent viewfinder hole + corner brackets + animated laser
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen),
        ) {
            val boxSize = minOf(size.width * 0.68f, size.height * 0.42f, 268.dp.toPx())
            val left = (size.width - boxSize) / 2f
            val top = (size.height - boxSize) / 2f - 28.dp.toPx()
            val rect = Rect(left, top, left + boxSize, top + boxSize)
            val radius = 22.dp.toPx()

            drawRect(Color(0x9A04060A))
            drawRoundRect(
                color = Color.Transparent,
                topLeft = rect.topLeft,
                size = rect.size,
                cornerRadius = CornerRadius(radius, radius),
                blendMode = BlendMode.Clear,
            )

            // Four precision corner brackets
            val arm = 30.dp.toPx()
            val strokeW = 4.dp.toPx()
            val cornerStroke = Stroke(width = strokeW, cap = StrokeCap.Round)

            val tl = Path().apply {
                moveTo(rect.left, rect.top + arm)
                lineTo(rect.left, rect.top + radius)
                quadraticTo(rect.left, rect.top, rect.left + radius, rect.top)
                lineTo(rect.left + arm, rect.top)
            }
            val tr = Path().apply {
                moveTo(rect.right - arm, rect.top)
                lineTo(rect.right - radius, rect.top)
                quadraticTo(rect.right, rect.top, rect.right, rect.top + radius)
                lineTo(rect.right, rect.top + arm)
            }
            val bl = Path().apply {
                moveTo(rect.left, rect.bottom - arm)
                lineTo(rect.left, rect.bottom - radius)
                quadraticTo(rect.left, rect.bottom, rect.left + radius, rect.bottom)
                lineTo(rect.left + arm, rect.bottom)
            }
            val br = Path().apply {
                moveTo(rect.right - arm, rect.bottom)
                lineTo(rect.right - radius, rect.bottom)
                quadraticTo(rect.right, rect.bottom, rect.right, rect.bottom - radius)
                lineTo(rect.right, rect.bottom - arm)
            }
            drawPath(tl, color = cornerColor, style = cornerStroke)
            drawPath(tr, color = cornerColor, style = cornerStroke)
            drawPath(bl, color = cornerColor, style = cornerStroke)
            drawPath(br, color = cornerColor, style = cornerStroke)

            // Sweeping scan laser when actively scanning
            if (hasCameraPermission && phase == ScanPhase.SCANNING) {
                val pad = 16.dp.toPx()
                val y = rect.top + pad + (rect.height - pad * 2) * laserProgress
                drawLine(
                    brush = Brush.horizontalGradient(
                        colors = listOf(
                            Color.Transparent,
                            Color(0xFF00E5FF),
                            Color.White,
                            Color(0xFF00E5FF),
                            Color.Transparent,
                        ),
                        startX = rect.left + pad,
                        endX = rect.right - pad,
                    ),
                    start = Offset(rect.left + pad, y),
                    end = Offset(rect.right - pad, y),
                    strokeWidth = 2.6.dp.toPx(),
                    cap = StrokeCap.Round,
                )
            }
        }

        // Top Bar: Back + Title + Torch
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .statusBarsPadding()
                .padding(horizontal = 16.dp, vertical = 14.dp)
                .align(Alignment.TopCenter),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(42.dp)
                    .clip(CircleShape)
                    .background(Color(0xB812151E))
                    .border(1.dp, Color(0x33FFFFFF), CircleShape)
                    .clickable(onClick = onClose),
                contentAlignment = Alignment.Center,
            ) {
                Text("✕", color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }

            Text(
                text = "扫码一秒直连电脑",
                color = Color.White,
                fontSize = 15.sp,
                fontWeight = FontWeight.Bold,
            )

            Box(
                modifier = Modifier
                    .size(42.dp)
                    .clip(CircleShape)
                    .background(if (torchEnabled) Color(0xFFF59E0B) else Color(0xB812151E))
                    .border(1.dp, if (torchEnabled) Color(0xFFFBBF24) else Color(0x33FFFFFF), CircleShape)
                    .clickable {
                        val next = !torchEnabled
                        torchEnabled = next
                        try {
                            boundCamera?.cameraControl?.enableTorch(next)
                        } catch (_: Throwable) {
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = if (torchEnabled) "亮" else "灯",
                    color = if (torchEnabled) Color(0xFF111216) else Color.White,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
        }

        // Permission Prompt Center Card if camera permission not yet granted
        if (!hasCameraPermission) {
            Column(
                modifier = Modifier
                    .align(Alignment.Center)
                    .padding(horizontal = 28.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .background(Color(0xE6141720))
                    .border(1.dp, Color(0x33FFFFFF), RoundedCornerShape(18.dp))
                    .padding(18.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text("需要相机权限扫描配对二维码", color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                Text(
                    "仅在本地离线识别 DualWave 二维码，不拍照不上传；也可以直接从相册选图识别。",
                    color = Color(0xFFB4BCD0),
                    fontSize = 12.sp,
                    textAlign = TextAlign.Center,
                )
                Button(
                    onClick = onRequestCameraPermission,
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF00B8E6), contentColor = Color(0xFF04161F)),
                ) {
                    Text("授予相机权限", fontWeight = FontWeight.Bold)
                }
            }
        }

        // Bottom Status Glass Card + Album QR Picker
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 22.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(
                modifier = Modifier
                    .widthIn(max = 360.dp)
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .background(Color(0xD911141C))
                    .border(
                        1.dp,
                        when (phase) {
                            ScanPhase.SUCCESS, ScanPhase.CONNECTING -> Color(0x8822C55E)
                            ScanPhase.ERROR -> Color(0x99E63462)
                            ScanPhase.SCANNING -> Color(0x33FFFFFF)
                        },
                        RoundedCornerShape(16.dp),
                    )
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = cameraError ?: statusTitle,
                    color = when (phase) {
                        ScanPhase.SUCCESS -> Color(0xFF4ADE80)
                        ScanPhase.ERROR -> Color(0xFFFB7185)
                        else -> Color.White
                    },
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Bold,
                    textAlign = TextAlign.Center,
                )
                Text(
                    text = statusSubtitle,
                    color = Color(0xFFA0A8BC),
                    fontSize = 11.5.sp,
                    textAlign = TextAlign.Center,
                )
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                OutlinedButton(
                    onClick = onPickAlbumQr,
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = Color.White),
                ) {
                    Text("从相册识别二维码", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            Spacer(Modifier.height(2.dp))
        }
    }
}

private inline fun decodeYuvFrame(
    imageProxy: ImageProxy,
    reader: MultiFormatReader,
    frameIndex: Int,
    getBuffer: (Int) -> ByteArray,
): String? {
    val plane = imageProxy.planes.firstOrNull() ?: return null
    val width = imageProxy.width
    val height = imageProxy.height
    val rowStride = plane.rowStride
    val buffer = plane.buffer
    val needed = width * height
    val yBytes = getBuffer(needed)

    if (rowStride == width) {
        buffer.rewind()
        buffer.get(yBytes, 0, minOf(needed, buffer.remaining()))
    } else {
        val rowData = ByteArray(rowStride)
        buffer.rewind()
        for (row in 0 until height) {
            val remaining = buffer.remaining()
            if (remaining <= 0) break
            val toRead = minOf(rowStride, remaining)
            buffer.get(rowData, 0, toRead)
            System.arraycopy(rowData, 0, yBytes, row * width, minOf(width, toRead))
        }
    }

    // Focus slightly on central 84% region for faster monitor QR lock-on
    val cropW = (width * 0.84f).toInt().coerceAtLeast(1)
    val cropH = (height * 0.84f).toInt().coerceAtLeast(1)
    val cropLeft = (width - cropW) / 2
    val cropTop = (height - cropH) / 2

    val source = PlanarYUVLuminanceSource(
        yBytes,
        width,
        height,
        cropLeft,
        cropTop,
        cropW,
        cropH,
        false,
    )

    val bitmap = if (frameIndex % 2 == 0) {
        BinaryBitmap(HybridBinarizer(source))
    } else {
        BinaryBitmap(GlobalHistogramBinarizer(source))
    }

    return try {
        reader.decodeWithState(bitmap).text
    } catch (_: Throwable) {
        null
    } finally {
        reader.reset()
    }
}
