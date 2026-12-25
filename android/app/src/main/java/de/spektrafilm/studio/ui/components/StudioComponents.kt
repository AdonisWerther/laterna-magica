package de.spektrafilm.studio.ui.components

import android.graphics.Bitmap
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

@Composable
fun StudioCard(
    title: String,
    subtitle: String? = null,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit
) {
    val palette = LocalDarkroomPalette.current
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = palette.card,
        shape = RoundedCornerShape(11.dp),
        border = BorderStroke(1.dp, palette.border)
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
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
            Spacer(Modifier.height(8.dp))
            content()
        }
    }
}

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
    val modified = abs(value - defaultValue) > 1e-3f
    val formatted = "%.${decimals}f%s".format(value, unit)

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
        Slider(
            value = value.coerceIn(valueRange.start, valueRange.endInclusive),
            onValueChange = onValueChange,
            valueRange = valueRange,
            colors = SliderDefaults.colors(
                thumbColor = palette.accent,
                activeTrackColor = palette.accent,
                inactiveTrackColor = palette.elevated
            ),
            modifier = Modifier
                .fillMaxWidth()
                .height(32.dp)
        )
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
    enabled: Boolean = true
) {
    val palette = LocalDarkroomPalette.current
    val bg = if (selected) palette.accent.copy(alpha = 0.20f) else palette.elevated
    val border = if (selected) palette.accent else palette.border
    val textColor = when {
        !enabled -> palette.textMuted.copy(alpha = 0.4f)
        selected -> palette.accent
        else -> palette.textPrimary
    }
    Surface(
        modifier = modifier
            .clip(RoundedCornerShape(8.dp))
            .clickable(enabled = enabled, onClick = onClick),
        color = bg,
        shape = RoundedCornerShape(8.dp),
        border = BorderStroke(1.dp, border)
    ) {
        Text(
            text = label,
            color = textColor,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
        )
    }
}

@Composable
fun FilmBadge(text: String) {
    val palette = LocalDarkroomPalette.current
    val tint = when (text) {
        "DIA" -> Color(0xFF68C6E8)
        "S/W", "S/W DIA" -> Color(0xFFC4C6CE)
        "KINO", "KINO-PRINT" -> Color(0xFFF08E5C)
        "PAPIER" -> Color(0xFF8ACC9C)
        else -> palette.accent
    }
    Box(
        modifier = Modifier
            .background(tint.copy(alpha = 0.16f), RoundedCornerShape(4.dp))
            .border(1.dp, tint.copy(alpha = 0.45f), RoundedCornerShape(4.dp))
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
 * Interactive Darkroom preview canvas:
 * - Pinch-to-zoom & pan
 * - Double-tap resets zoom
 * - Press & hold displays Original (unprocessed) photo instantly
 */
@Composable
fun ZoomableCompareCanvas(
    processed: Bitmap?,
    original: Bitmap?,
    isRendering: Boolean,
    hudText: String,
    onPickImageClick: () -> Unit,
    modifier: Modifier = Modifier,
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
            .pointerInput(processed, focusPickMode, scale, offset, boxSize) {
                detectTapGestures(
                    onTap = { tapPos ->
                        if (focusPickMode && processed != null && boxSize.width > 0 && boxSize.height > 0) {
                            val padPx = 10.dp.toPx()
                            val availW = (boxSize.width - padPx * 2f).coerceAtLeast(1f)
                            val availH = (boxSize.height - padPx * 2f).coerceAtLeast(1f)
                            val fit = min(availW / processed.width, availH / processed.height)
                            val dispW = processed.width * fit * scale
                            val dispH = processed.height * fit * scale
                            val cx = boxSize.width * 0.5f + offset.x
                            val cy = boxSize.height * 0.5f + offset.y
                            val left = cx - dispW * 0.5f
                            val top = cy - dispH * 0.5f
                            val u = ((tapPos.x - left) / dispW.coerceAtLeast(1f)).coerceIn(0f, 1f)
                            val v = ((tapPos.y - top) / dispH.coerceAtLeast(1f)).coerceIn(0f, 1f)
                            onPickFocusPoint(u, v)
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
            Image(
                bitmap = imgBmp,
                contentDescription = "Analogfilm Vorschau",
                contentScale = ContentScale.Fit,
                modifier = Modifier
                    .fillMaxSize()
                    .padding(10.dp)
                    .graphicsLayer(
                        scaleX = scale,
                        scaleY = scale,
                        translationX = offset.x,
                        translationY = offset.y
                    )
            )

            // Subtle amber focus crosshair & dashed zone ellipse overlay when Vintage Bokeh is active
            if (bokehActive && showFocusOverlay && !holdingOriginal) {
                val accentColor = palette.accent
                Canvas(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(10.dp)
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
                        style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.4.dp.toPx())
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

            // Floating HUD pill bottom-left
            Box(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(10.dp)
                    .background(Color(0xD80E0E12), RoundedCornerShape(7.dp))
                    .border(1.dp, Color(0x28FFFFFF), RoundedCornerShape(7.dp))
                    .padding(horizontal = 10.dp, vertical = 4.dp)
            ) {
                val txt = when {
                    focusPickMode -> "TIPPE INS BILD FÜR FOKUSPUNKT"
                    holdingOriginal -> "ORIGINAL (gedrückt halten)"
                    isRendering -> "● Rendert Vorschau…  ·  $hudText"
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
            // Inviting empty-state darkroom card
            Surface(
                color = palette.card,
                shape = RoundedCornerShape(14.dp),
                border = BorderStroke(1.dp, palette.border),
                modifier = Modifier
                    .padding(24.dp)
                    .clickable(onClick = onPickImageClick)
            ) {
                Column(
                    modifier = Modifier.padding(horizontal = 24.dp, vertical = 22.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text(
                        text = "SPEKTRAFILM STUDIO",
                        color = palette.accent,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 1.4.sp
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = "Tippen, um ein S24-JPG, Lumix-RAW (.RW2) oder PNG zu öffnen",
                        color = palette.textPrimary,
                        fontSize = 13.sp
                    )
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = "8mm bis 8×10\" · Lumix LUTs · 100% Originalauflösung",
                        color = palette.textMuted,
                        fontSize = 11.5.sp
                    )
                }
            }
        }
    }
}
