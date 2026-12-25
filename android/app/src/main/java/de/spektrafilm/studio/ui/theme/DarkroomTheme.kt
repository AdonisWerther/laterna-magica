package de.spektrafilm.studio.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Centralized Design System tokens for Spektrafilm Studio Android.
 * Edit colors, radii, or add new theme presets here to restyle the entire app in one place.
 */
data class DarkroomPalette(
    val id: String,
    val label: String,
    val canvas: Color,
    val topBar: Color,
    val panel: Color,
    val card: Color,
    val elevated: Color,
    val border: Color,
    val accent: Color,
    val secondary: Color,
    val textPrimary: Color,
    val textMuted: Color,
    val danger: Color = Color(0xFFF26D6D)
)

object StudioPalettes {
    val DarkroomWarm = DarkroomPalette(
        id = "darkroom_warm",
        label = "Dunkelkammer",
        canvas = Color(0xFF0D0D0F),
        topBar = Color(0xFF141418),
        panel = Color(0xFF16161A),
        card = Color(0xFF1E1E24),
        elevated = Color(0xFF282830),
        border = Color(0xFF32323A),
        accent = Color(0xFFE8A848),
        secondary = Color(0xFF6EB2D4),
        textPrimary = Color(0xFFF0EEE8),
        textMuted = Color(0xFF989691)
    )

    val LeicaGraphite = DarkroomPalette(
        id = "leica_graphite",
        label = "Leica Graphit",
        canvas = Color(0xFF0F1012),
        topBar = Color(0xFF17181B),
        panel = Color(0xFF191A1E),
        card = Color(0xFF212328),
        elevated = Color(0xFF2C2E35),
        border = Color(0xFF383B44),
        accent = Color(0xFFDE5C4A),
        secondary = Color(0xFF78BAA2),
        textPrimary = Color(0xFFF2F3F6),
        textMuted = Color(0xFF9A9EA8)
    )

    val KinoMidnight = DarkroomPalette(
        id = "kino_midnight",
        label = "Kino Midnight",
        canvas = Color(0xFF0B0D13),
        topBar = Color(0xFF11141C),
        panel = Color(0xFF131720),
        card = Color(0xFF1A1F2B),
        elevated = Color(0xFF242B3A),
        border = Color(0xFF313A4C),
        accent = Color(0xFFF4BE4A),
        secondary = Color(0xFF6AC6BE),
        textPrimary = Color(0xFFECF0F8),
        textMuted = Color(0xFF8E99AE)
    )

    val All = listOf(DarkroomWarm, LeicaGraphite, KinoMidnight)

    fun byId(id: String): DarkroomPalette = All.firstOrNull { it.id == id } ?: DarkroomWarm
}

val LocalDarkroomPalette = staticCompositionLocalOf { StudioPalettes.DarkroomWarm }

@Composable
fun SpektrafilmStudioTheme(
    palette: DarkroomPalette = StudioPalettes.DarkroomWarm,
    content: @Composable () -> Unit
) {
    val colorScheme = darkColorScheme(
        primary = palette.accent,
        onPrimary = Color(0xFF100F0D),
        secondary = palette.secondary,
        onSecondary = Color(0xFF0C1216),
        background = palette.canvas,
        onBackground = palette.textPrimary,
        surface = palette.panel,
        onSurface = palette.textPrimary,
        surfaceVariant = palette.card,
        onSurfaceVariant = palette.textMuted,
        outline = palette.border,
        error = palette.danger
    )

    val typography = Typography(
        titleMedium = TextStyle(
            fontFamily = FontFamily.SansSerif,
            fontWeight = FontWeight.SemiBold,
            fontSize = 14.sp,
            letterSpacing = 0.2.sp
        ),
        bodyMedium = TextStyle(
            fontFamily = FontFamily.SansSerif,
            fontWeight = FontWeight.Normal,
            fontSize = 13.sp
        ),
        labelMedium = TextStyle(
            fontFamily = FontFamily.SansSerif,
            fontWeight = FontWeight.Medium,
            fontSize = 12.sp
        ),
        labelSmall = TextStyle(
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Medium,
            fontSize = 11.sp
        )
    )

    val shapes = Shapes(
        small = RoundedCornerShape(7.dp),
        medium = RoundedCornerShape(10.dp),
        large = RoundedCornerShape(14.dp)
    )

    CompositionLocalProvider(LocalDarkroomPalette provides palette) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = typography,
            shapes = shapes,
            content = content
        )
    }
}
