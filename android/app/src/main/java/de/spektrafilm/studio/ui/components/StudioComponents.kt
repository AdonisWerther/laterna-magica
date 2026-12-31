package de.spektrafilm.studio.ui.components

import android.graphics.Bitmap
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import de.spektrafilm.studio.ui.RgbHistogramData
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.i18n.trFmt
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import de.spektrafilm.studio.ui.theme.LocalTactileOptions
import de.spektrafilm.studio.ui.theme.cardSurface
import de.spektrafilm.studio.ui.theme.elevatedSurface
import de.spektrafilm.studio.ui.theme.glassBorder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

const val ASCII_LOGO_COMPACT = "[=|=(o)>]"

const val ASCII_LOGO_HERO = """        .---.
       |=====|
     .-'-----'-.     . · .
    |  LATERNA  |===(o)───> [░▒▓]
    |  MAGICA   |===( )───> [▓▒░]
     '-._____.-'     ' · '
       /|   |\"""

/** Tactile dual-shadow & top-left specular bevel modifier matching Windows Laterna Magica. */
fun Modifier.tactileSurface(
    enabled: Boolean,
    cornerRadius: Dp = 12.dp,
    offsetX: Dp = 2.5.dp,
    offsetY: Dp = 3.5.dp,
    shadowAlpha: Float = 0.44f,
    bevelAlpha: Float = 0.08f
): Modifier = if (!enabled) this else this.drawBehind {
    val r = cornerRadius.toPx()
    val cr = CornerRadius(r, r)
    // Soft bottom-right drop shadow
    drawRoundRect(
        color = Color.Black.copy(alpha = shadowAlpha),
        topLeft = Offset(offsetX.toPx(), offsetY.toPx()),
        size = size,
        cornerRadius = cr
    )
    // Subtle top-left specular light-point lift
    drawRoundRect(
        color = Color.White.copy(alpha = bevelAlpha),
        topLeft = Offset(-1.dp.toPx(), -1.dp.toPx()),
        size = size,
        cornerRadius = cr
    )
}

@Composable
fun EngravedDivider(modifier: Modifier = Modifier) {
    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(2.dp)
    ) {
        drawLine(
            color = Color.Black.copy(alpha = 0.45f),
            start = Offset(0f, 0f),
            end = Offset(size.width, 0f),
            strokeWidth = 1.dp.toPx()
        )
        drawLine(
            color = Color.White.copy(alpha = 0.06f),
            start = Offset(0f, 1.dp.toPx()),
            end = Offset(size.width, 1.dp.toPx()),
            strokeWidth = 1.dp.toPx()
        )
    }
}

@Composable
fun StudioCard(
    title: String,
    subtitle: String? = null,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    Surface(
        modifier = modifier
            .fillMaxWidth()
            .tactileSurface(
                enabled = tactile.tactileShadows,
                cornerRadius = 13.dp,
                offsetX = 3.dp,
                offsetY = 4.dp,
                shadowAlpha = 0.46f,
                bevelAlpha = 0.07f
            ),
        color = palette.cardSurface(tactile),
        shape = RoundedCornerShape(13.dp),
        border = BorderStroke(1.dp, palette.glassBorder(tactile))
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Text(
                text = title,
                color = palette.textPrimary,
                fontSize = 13.5.sp,
                fontWeight = FontWeight.SemiBold
            )
            if (!subtitle.isNullOrBlank()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = subtitle,
                    color = palette.textMuted,
                    fontSize = 11.5.sp,
                    lineHeight = 15.sp
                )
            }
            Spacer(Modifier.height(6.dp))
            EngravedDivider()
            Spacer(Modifier.height(8.dp))
            content()
        }
    }
}

/**
 * Custom-painted recessed analog groove slider with glowing active bar and machined tactile knob.
 */
@Composable
fun StudioSlider(
    label: String,
    value: Float,
    valueRange: ClosedFloatingPointRange<Float>,
    defaultValue: Float,
    unit: String = "",
    decimals: Int = 2,
    onValueChange: (Float) -> Unit
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    val clamped = value.coerceIn(valueRange.start, valueRange.endInclusive)
    val modified = abs(clamped - defaultValue) > 1e-3f
    val formatted = "%.${decimals}f%s".format(clamped, unit)
    val span = (valueRange.endInclusive - valueRange.start).coerceAtLeast(1e-6f)
    val currentOnValueChange by rememberUpdatedState(onValueChange)
    var trackWidthPx by remember { mutableFloatStateOf(1f) }

    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Text(
                text = label,
                color = palette.textPrimary,
                fontSize = 12.5.sp
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = formatted,
                    color = if (modified) palette.accent else palette.textMuted,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp
                )
                if (modified) {
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = "↺",
                        color = palette.textMuted,
                        fontSize = 13.sp,
                        modifier = Modifier
                            .clip(RoundedCornerShape(4.dp))
                            .clickable { onValueChange(defaultValue) }
                            .padding(horizontal = 4.dp, vertical = 1.dp)
                    )
                }
            }
        }
        Spacer(Modifier.height(2.dp))
        Canvas(
            modifier = Modifier
                .fillMaxWidth()
                .height(30.dp)
                .onSizeChanged { trackWidthPx = it.width.toFloat().coerceAtLeast(1f) }
                .pointerInput(valueRange, defaultValue) {
                    detectTapGestures(
                        onDoubleTap = { currentOnValueChange(defaultValue) },
                        onTap = { pos ->
                            val knobR = 9.dp.toPx()
                            val usable = (trackWidthPx - knobR * 2f).coerceAtLeast(1f)
                            val t = ((pos.x - knobR) / usable).coerceIn(0f, 1f)
                            currentOnValueChange(valueRange.start + t * span)
                        }
                    )
                }
                .pointerInput(valueRange) {
                    detectHorizontalDragGestures { change, _ ->
                        change.consume()
                        val knobR = 9.dp.toPx()
                        val usable = (trackWidthPx - knobR * 2f).coerceAtLeast(1f)
                        val t = ((change.position.x - knobR) / usable).coerceIn(0f, 1f)
                        currentOnValueChange(valueRange.start + t * span)
                    }
                }
        ) {
            val knobR = 8.5.dp.toPx()
            val trackH = 5.5.dp.toPx()
            val cy = size.height * 0.5f
            val left = knobR
            val right = (size.width - knobR).coerceAtLeast(left + 1f)
            val usableW = (right - left).coerceAtLeast(1f)
            val t = ((clamped - valueRange.start) / span).coerceIn(0f, 1f)
            val knobX = left + t * usableW
            val tr = CornerRadius(trackH * 0.5f, trackH * 0.5f)

            // Recessed groove
            drawRoundRect(
                color = palette.recessed,
                topLeft = Offset(left, cy - trackH * 0.5f),
                size = Size(usableW, trackH),
                cornerRadius = tr
            )
            if (tactile.tactileShadows) {
                drawLine(
                    color = Color.Black.copy(alpha = 0.58f),
                    start = Offset(left + 2f, cy - trackH * 0.5f),
                    end = Offset(right - 2f, cy - trackH * 0.5f),
                    strokeWidth = 1.dp.toPx()
                )
                drawLine(
                    color = Color.White.copy(alpha = 0.08f),
                    start = Offset(left + 2f, cy + trackH * 0.5f),
                    end = Offset(right - 2f, cy + trackH * 0.5f),
                    strokeWidth = 1.dp.toPx()
                )
            }

            // Glowing active accent fill
            val activeW = (knobX - left).coerceAtLeast(trackH)
            if (tactile.tactileShadows && t > 0.01f) {
                drawRoundRect(
                    color = palette.accent.copy(alpha = 0.22f),
                    topLeft = Offset(left - 1.dp.toPx(), cy - trackH * 0.5f - 1.5.dp.toPx()),
                    size = Size(activeW + 2.dp.toPx(), trackH + 3.dp.toPx()),
                    cornerRadius = CornerRadius(trackH, trackH)
                )
            }
            drawRoundRect(
                color = palette.accent,
                topLeft = Offset(left, cy - trackH * 0.5f),
                size = Size(activeW, trackH),
                cornerRadius = tr
            )

            // Tactile machined circular knob
            val center = Offset(knobX, cy)
            if (tactile.tactileShadows) {
                drawCircle(
                    color = Color.Black.copy(alpha = 0.52f),
                    radius = knobR + 1.dp.toPx(),
                    center = center + Offset(1.5.dp.toPx(), 2.5.dp.toPx())
                )
            }
            drawCircle(color = palette.elevated, radius = knobR, center = center)
            drawCircle(
                color = if (modified) palette.accent else palette.border,
                radius = knobR,
                center = center,
                style = Stroke(width = 1.1.dp.toPx())
            )
            if (tactile.tactileShadows) {
                drawCircle(
                    color = Color.White.copy(alpha = 0.18f),
                    radius = 2.2.dp.toPx(),
                    center = center + Offset(-2.4.dp.toPx(), -2.4.dp.toPx())
                )
            }
            drawCircle(
                color = if (modified) palette.accent else palette.textMuted,
                radius = 2.dp.toPx(),
                center = center
            )
        }
    }
}

@Composable
fun StudioToggleRow(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    val palette = LocalDarkroomPalette.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onCheckedChange(!checked) }
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Checkbox(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = CheckboxDefaults.colors(
                checkedColor = palette.accent,
                uncheckedColor = palette.textMuted,
                checkmarkColor = Color(0xFF12110E)
            )
        )
        Text(
            text = label,
            color = palette.textPrimary,
            fontSize = 12.5.sp
        )
    }
}

@Composable
fun PillChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    accentOverride: Color? = null
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    val activeAccent = accentOverride ?: palette.accent
    val bg = when {
        selected && tactile.tactileShadows -> palette.recessed
        selected -> activeAccent.copy(alpha = 0.22f)
        else -> palette.elevatedSurface(tactile)
    }
    val border = if (selected) activeAccent else palette.glassBorder(tactile)
    val textColor = when {
        !enabled -> palette.textMuted.copy(alpha = 0.4f)
        selected -> activeAccent
        else -> palette.textPrimary
    }
    Surface(
        modifier = modifier
            .tactileSurface(
                enabled = tactile.tactileShadows && !selected && enabled,
                cornerRadius = 9.dp,
                offsetX = 1.5.dp,
                offsetY = 2.5.dp,
                shadowAlpha = 0.44f,
                bevelAlpha = 0.08f
            )
            .clip(RoundedCornerShape(9.dp))
            .clickable(enabled = enabled, onClick = onClick),
        color = bg,
        shape = RoundedCornerShape(9.dp),
        border = BorderStroke(if (selected) 1.2.dp else 1.dp, border)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp)
        ) {
            if (selected) {
                Box(
                    modifier = Modifier
                        .size(5.dp)
                        .background(activeAccent, CircleShape)
                )
            }
            Text(
                text = label,
                color = textColor,
                fontSize = 12.sp,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal
            )
        }
    }
}

@Composable
fun TactileAccentButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    Surface(
        modifier = modifier
            .drawBehind {
                if (enabled && tactile.tactileShadows) {
                    val r = 11.dp.toPx()
                    drawRoundRect(
                        color = palette.accent.copy(alpha = 0.24f),
                        topLeft = Offset(-1.dp.toPx(), 1.5.dp.toPx()),
                        size = Size(size.width + 2.dp.toPx(), size.height + 2.dp.toPx()),
                        cornerRadius = CornerRadius(r, r)
                    )
                    drawRoundRect(
                        color = Color.Black.copy(alpha = 0.45f),
                        topLeft = Offset(1.5.dp.toPx(), 3.dp.toPx()),
                        size = size,
                        cornerRadius = CornerRadius(r, r)
                    )
                }
            }
            .clip(RoundedCornerShape(10.dp))
            .clickable(enabled = enabled, onClick = onClick),
        color = if (enabled) palette.accent else palette.accent.copy(alpha = 0.35f),
        shape = RoundedCornerShape(10.dp)
    ) {
        Text(
            text = label,
            color = if (enabled) Color(0xFF12110F) else Color(0x8812110F),
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp)
        )
    }
}

@Composable
fun FilmBadge(text: String, badgeKey: String = text) {
    val palette = LocalDarkroomPalette.current
    val tint = when (badgeKey) {
        "orig", "ORIG" -> Color(0xFFA4AAB6)
        "slide", "DIA" -> Color(0xFF68C6E8)
        "bw", "bw_slide", "S/W", "S/W DIA" -> Color(0xFFC4C6CE)
        "cinema", "cine_print", "KINO", "KINO-PRINT" -> Color(0xFFF08E5C)
        "paper", "PAPIER" -> Color(0xFF8ACC9C)
        else -> palette.accent
    }
    Box(
        modifier = Modifier
            .background(tint.copy(alpha = 0.16f), RoundedCornerShape(5.dp))
            .border(1.dp, tint.copy(alpha = 0.45f), RoundedCornerShape(5.dp))
            .padding(horizontal = 6.dp, vertical = 2.dp)
    ) {
        Text(
            text = text,
            color = tint,
            fontSize = 10.sp,
            fontWeight = FontWeight.Bold
        )
    }
}

/**
 * Interactive Laterna Magica darkroom preview canvas:
 * - Pinch-to-zoom & pan, double-tap resets zoom, press & hold shows Original
 * - Toggleable tactile print-card shadow around the image
 * - Letterbox-clamped focus-point tap picking (taps in dark margins are ignored)
 * - Handcrafted ASCII Laterna Magica lantern logo in empty state
 */
@Composable
fun ZoomableCompareCanvas(
    processed: Bitmap?,
    original: Bitmap?,
    isRendering: Boolean,
    hudText: String,
    onPickImageClick: () -> Unit,
    modifier: Modifier = Modifier,
    safeTopPadding: Dp = 0.dp,
    safeBottomPadding: Dp = 0.dp,
    paperFrameActive: Boolean = false,
    bokehActive: Boolean = false,
    focusPickMode: Boolean = false,
    showFocusOverlay: Boolean = true,
    focusX: Float = 0.5f,
    focusY: Float = 0.5f,
    focusRadius: Float = 0.24f,
    zoneAspect: Float = 1.0f,
    zoneAngleDeg: Float = 0f,
    isExternalDepth: Boolean = false,
    onPickFocusPoint: (Float, Float) -> Unit = { _, _ -> }
) {
    val palette = LocalDarkroomPalette.current
    val tactile = LocalTactileOptions.current
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    var holdingOriginal by remember { mutableStateOf(false) }
    var boxSize by remember { mutableStateOf(IntSize.Zero) }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .background(palette.canvas)
            .clipToBounds()
            .onSizeChanged { boxSize = it }
            .pointerInput(processed, focusPickMode) {
                detectTransformGestures { _, pan, zoom, _ ->
                    if (!focusPickMode) {
                        val newScale = (scale * zoom).coerceIn(1f, 6f)
                        scale = newScale
                        offset = if (newScale <= 1.01f) {
                            Offset.Zero
                        } else {
                            offset + pan
                        }
                    }
                }
            }
            .pointerInput(processed, focusPickMode, scale, offset, boxSize, safeTopPadding, safeBottomPadding) {
                detectTapGestures(
                    onTap = { tapPos ->
                        if (focusPickMode && processed != null && boxSize.width > 0 && boxSize.height > 0) {
                            val padX = 12.dp.toPx()
                            val padTop = 12.dp.toPx() + safeTopPadding.toPx()
                            val padBot = 12.dp.toPx() + safeBottomPadding.toPx()
                            val availW = (boxSize.width - padX * 2f).coerceAtLeast(1f)
                            val availH = (boxSize.height - padTop - padBot).coerceAtLeast(1f)
                            val fit = min(availW / processed.width, availH / processed.height)
                            val dispW = processed.width * fit * scale
                            val dispH = processed.height * fit * scale
                            val cx = boxSize.width * 0.5f + offset.x
                            val cy = padTop + availH * 0.5f + offset.y
                            val left = cx - dispW * 0.5f
                            val top = cy - dispH * 0.5f
                            // Ignore taps in dark letterbox margins outside the actual image rect
                            if (tapPos.x >= left && tapPos.x <= left + dispW &&
                                tapPos.y >= top && tapPos.y <= top + dispH
                            ) {
                                val u = ((tapPos.x - left) / dispW.coerceAtLeast(1f)).coerceIn(0f, 1f)
                                val v = ((tapPos.y - top) / dispH.coerceAtLeast(1f)).coerceIn(0f, 1f)
                                onPickFocusPoint(u, v)
                            }
                        }
                    },
                    onDoubleTap = {
                        if (!focusPickMode) {
                            scale = 1f
                            offset = Offset.Zero
                        }
                    },
                    onPress = {
                        if (!focusPickMode && original != null) {
                            holdingOriginal = true
                            tryAwaitRelease()
                            holdingOriginal = false
                        }
                    }
                )
            },
        contentAlignment = Alignment.Center
    ) {
        val activeBmp = if (holdingOriginal && original != null) original else processed
        if (activeBmp != null) {
            val imgBmp = remember(activeBmp) { activeBmp.asImageBitmap() }

            // Toggleable tactile print-card shadow behind the rendered photograph
            if (tactile.canvasCardShadow) {
                Canvas(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(
                            start = 12.dp,
                            end = 12.dp,
                            top = 12.dp + safeTopPadding,
                            bottom = 12.dp + safeBottomPadding
                        )
                        .graphicsLayer(
                            scaleX = scale,
                            scaleY = scale,
                            translationX = offset.x,
                            translationY = offset.y
                        )
                ) {
                    val fit = min(size.width / activeBmp.width, size.height / activeBmp.height)
                    val dispW = activeBmp.width * fit
                    val dispH = activeBmp.height * fit
                    val left = (size.width - dispW) * 0.5f
                    val top = (size.height - dispH) * 0.5f
                    val dx = if (paperFrameActive) 5.dp.toPx() else 2.dp.toPx()
                    val dy = if (paperFrameActive) 9.dp.toPx() else 5.dp.toPx()
                    drawRoundRect(
                        color = Color.Black.copy(alpha = if (paperFrameActive) 0.48f else 0.38f),
                        topLeft = Offset(left + dx, top + dy),
                        size = Size(dispW, dispH),
                        cornerRadius = CornerRadius(4.dp.toPx(), 4.dp.toPx())
                    )
                }
            }

            Image(
                bitmap = imgBmp,
                contentDescription = tr("canvas.preview_desc"),
                contentScale = ContentScale.Fit,
                modifier = Modifier
                    .fillMaxSize()
                    .padding(
                        start = 12.dp,
                        end = 12.dp,
                        top = 12.dp + safeTopPadding,
                        bottom = 12.dp + safeBottomPadding
                    )
                    .graphicsLayer(
                        scaleX = scale,
                        scaleY = scale,
                        translationX = offset.x,
                        translationY = offset.y
                    )
            )

            // Focus crosshair & dashed zone ellipse overlay when Vintage Bokeh is active
            if (bokehActive && showFocusOverlay && !holdingOriginal) {
                val accentColor = palette.accent
                Canvas(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(
                            start = 12.dp,
                            end = 12.dp,
                            top = 12.dp + safeTopPadding,
                            bottom = 12.dp + safeBottomPadding
                        )
                        .graphicsLayer(
                            scaleX = scale,
                            scaleY = scale,
                            translationX = offset.x,
                            translationY = offset.y
                        )
                ) {
                    val fit = min(size.width / activeBmp.width, size.height / activeBmp.height)
                    val dispW = activeBmp.width * fit
                    val dispH = activeBmp.height * fit
                    val left = (size.width - dispW) * 0.5f
                    val top = (size.height - dispH) * 0.5f
                    val fx = left + dispW * focusX.coerceIn(0f, 1f)
                    val fy = top + dispH * focusY.coerceIn(0f, 1f)

                    val crossColor = accentColor.copy(alpha = 0.85f)
                    val ringColor = accentColor.copy(alpha = 0.55f)
                    val arm = 10.dp.toPx()
                    drawLine(crossColor, Offset(fx - arm, fy), Offset(fx + arm, fy), strokeWidth = 1.6.dp.toPx())
                    drawLine(crossColor, Offset(fx, fy - arm), Offset(fx, fy + arm), strokeWidth = 1.6.dp.toPx())
                    drawCircle(
                        color = crossColor,
                        radius = 4.dp.toPx(),
                        center = Offset(fx, fy),
                        style = Stroke(width = 1.4.dp.toPx())
                    )

                    if (!isExternalDepth) {
                        val aspect = dispW / dispH.coerceAtLeast(1f)
                        val norm = hypot(0.5 * aspect, 0.5).toFloat()
                        val rNorm = focusRadius.coerceIn(0.02f, 0.85f) * norm
                        val zaSqrt = sqrt(zoneAspect.coerceIn(0.3f, 3.0f))
                        val rxPx = (rNorm * zaSqrt / aspect.coerceAtLeast(0.1f)) * dispW
                        val ryPx = (rNorm / zaSqrt) * dispH
                        val ang = Math.toRadians(zoneAngleDeg.coerceIn(-90f, 90f).toDouble())
                        val ca = cos(ang).toFloat()
                        val sa = sin(ang).toFloat()

                        val segs = 48
                        for (i in 0 until segs step 2) {
                            val t0 = (i.toFloat() / segs) * (2f * PI.toFloat())
                            val t1 = ((i + 1).toFloat() / segs) * (2f * PI.toFloat())
                            fun pt(t: Float): Offset {
                                val lx = cos(t) * rxPx
                                val ly = sin(t) * ryPx
                                return Offset(fx + lx * ca - ly * sa, fy + lx * sa + ly * ca)
                            }
                            drawLine(ringColor, pt(t0), pt(t1), strokeWidth = 1.2.dp.toPx())
                        }
                    }
                }
            }

            // Floating HUD pill bottom-left of visible safe area
            Box(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(start = 10.dp, bottom = 10.dp + safeBottomPadding)
                    .background(Color(0xDC111316), RoundedCornerShape(8.dp))
                    .border(1.dp, Color(0x28FFFFFF), RoundedCornerShape(8.dp))
                    .padding(horizontal = 10.dp, vertical = 4.dp)
            ) {
                val txt = when {
                    focusPickMode -> tr("canvas.tap_focus_hint")
                    holdingOriginal -> tr("canvas.original_hold")
                    isRendering -> trFmt("canvas.rendering_mobile", "hud" to hudText)
                    else -> hudText
                }
                Text(
                    text = txt,
                    color = if (focusPickMode || holdingOriginal || isRendering) palette.accent else palette.textPrimary,
                    fontSize = 11.sp,
                    fontFamily = FontFamily.Monospace
                )
            }
        } else {
            // Laterna Magica ASCII Hero Welcome Card
            Surface(
                color = palette.cardSurface(tactile),
                shape = RoundedCornerShape(16.dp),
                border = BorderStroke(1.dp, palette.glassBorder(tactile)),
                modifier = Modifier
                    .padding(
                        start = 20.dp,
                        end = 20.dp,
                        top = 20.dp + safeTopPadding,
                        bottom = 20.dp + safeBottomPadding
                    )
                    .tactileSurface(
                        enabled = tactile.tactileShadows,
                        cornerRadius = 16.dp,
                        offsetX = 4.dp,
                        offsetY = 6.dp
                    )
                    .clickable(onClick = onPickImageClick)
            ) {
                Column(
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 18.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Box(
                        modifier = Modifier
                            .background(palette.recessed, RoundedCornerShape(10.dp))
                            .border(1.dp, palette.border, RoundedCornerShape(10.dp))
                            .padding(horizontal = 14.dp, vertical = 10.dp)
                    ) {
                        Text(
                            text = ASCII_LOGO_HERO,
                            color = palette.accent,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 10.sp,
                            lineHeight = 12.5.sp
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                    Text(
                        text = "LATERNA MAGICA",
                        color = palette.textPrimary,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 2.0.sp
                    )
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = tr("canvas.welcome_mobile_tap"),
                        color = palette.textMuted,
                        fontSize = 11.5.sp
                    )
                }
            }
        }
    }
}

@Composable
fun LiveRgbHistogram(
    data: RgbHistogramData,
    modifier: Modifier = Modifier
) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = Color(0x660B0D12),
        shape = RoundedCornerShape(9.dp),
        border = BorderStroke(1.dp, Color.White.copy(alpha = 0.09f))
    ) {
        Canvas(
            modifier = Modifier
                .fillMaxWidth()
                .height(42.dp)
                .padding(horizontal = 4.dp, vertical = 3.dp)
        ) {
            val w = size.width
            val h = size.height
            if (w <= 2f || h <= 2f) return@Canvas
            val n = data.r.size
            if (n < 2) return@Canvas

            val gridColor = Color.White.copy(alpha = 0.06f)
            for (i in 1..3) {
                val gx = w * (i / 4f)
                drawLine(gridColor, Offset(gx, 0f), Offset(gx, h), strokeWidth = 1f)
            }

            fun drawChannel(values: FloatArray, stroke: Color, fill: Color) {
                val linePath = Path()
                val fillPath = Path()
                fillPath.moveTo(0f, h)
                for (i in 0 until n) {
                    val x = (i.toFloat() / (n - 1)) * w
                    val y = h - values[i].coerceIn(0f, 1f) * (h - 2f)
                    if (i == 0) {
                        linePath.moveTo(x, y)
                        fillPath.lineTo(x, y)
                    } else {
                        linePath.lineTo(x, y)
                        fillPath.lineTo(x, y)
                    }
                }
                fillPath.lineTo(w, h)
                fillPath.close()
                drawPath(fillPath, color = fill)
                drawPath(linePath, color = stroke, style = Stroke(width = 1.4.dp.toPx()))
            }

            drawChannel(data.r, Color(0xEEF05858), Color(0x38F05858))
            drawChannel(data.g, Color(0xEE58CC88), Color(0x3458CC88))
            drawChannel(data.b, Color(0xEE5E94F5), Color(0x385E94F5))
        }
    }
}
