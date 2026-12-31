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
import de.spektrafilm.studio.ui.i18n.LocalAppLang

/**
 * Centralized Laterna Magica Tactile Analog Hardware design tokens (synchronized with Windows egui).
 */
data class DarkroomPalette(
    val id: String,
    val label: String,
    val canvas: Color,
    val topBar: Color,
    val panel: Color,
    val card: Color,
    val elevated: Color,
    val recessed: Color,
    val border: Color,
    val accent: Color,
    val secondary: Color,
    val textPrimary: Color,
    val textMuted: Color,
    val danger: Color = Color(0xFFF26D6D)
)

data class TactileDisplayOptions(
    val tactileShadows: Boolean = false,
    val canvasCardShadow: Boolean = false,
    val glassUi: Boolean = true,
    val glassOpacity: Float = 0.78f
)

private fun glassAlpha(options: TactileDisplayOptions, scale: Float): Float =
    if (!options.glassUi) 1f else (options.glassOpacity.coerceIn(0.45f, 1.0f) * scale).coerceIn(0.32f, 0.98f)

fun DarkroomPalette.topBarSurface(options: TactileDisplayOptions): Color =
    topBar.copy(alpha = glassAlpha(options, 1.02f))

fun DarkroomPalette.panelSurface(options: TactileDisplayOptions): Color =
    panel.copy(alpha = glassAlpha(options, 0.96f))

fun DarkroomPalette.cardSurface(options: TactileDisplayOptions): Color =
    card.copy(alpha = glassAlpha(options, 0.84f))

fun DarkroomPalette.elevatedSurface(options: TactileDisplayOptions): Color =
    elevated.copy(alpha = glassAlpha(options, 0.94f))

fun DarkroomPalette.glassBorder(options: TactileDisplayOptions): Color =
    if (options.glassUi) Color.White.copy(alpha = 0.14f) else border

/** Per-tab Rainbow smoked-glass accents synchronized with Laterna Magica Desktop v1.2.0. */
object RainbowTabAccents {
    val Film = Color(0xFFF05858)
    val Optics = Color(0xFFF58C38)
    val Grain = Color(0xFFEEC444)
    val Match = Color(0xFF8ED648)
    val Double = Color(0xFF2ECC98)
    val Darkroom = Color(0xFFE86F51)
    val Frame = Color(0xFF2CC6EE)
    val Scanner = Color(0xFF7D9BF2)
    val Defects = Color(0xFFA662F6)
    val Lut = Color(0xFFEE5EA2)
    val Setup = Color(0xFF9AA8BC)
}

object StudioPalettes {
    val LaternaTactile = DarkroomPalette(
        id = "laterna_tactile",
        label = "Laterna Tactile",
        canvas = Color(0xFF141517),
        topBar = Color(0xFF1C1E22),
        panel = Color(0xFF1E2024),
        card = Color(0xFF24272B),
        elevated = Color(0xFF2C2F35),
        recessed = Color(0xFF15171A),
        border = Color(0xFF363A42),
        accent = Color(0xFFE6A94A),
        secondary = Color(0xFF6EB2D4),
        textPrimary = Color(0xFFECEAE4),
        textMuted = Color(0xFF91969E)
    )

    val StudioMint = DarkroomPalette(
        id = "studio_mint",
        label = "Studio Mint",
        canvas = Color(0xFF141517),
        topBar = Color(0xFF1C1E21),
        panel = Color(0xFF1E2023),
        card = Color(0xFF24262A),
        elevated = Color(0xFF2C2F34),
        recessed = Color(0xFF151619),
        border = Color(0xFF363940),
        accent = Color(0xFF5BB875),
        secondary = Color(0xFF74B6D2),
        textPrimary = Color(0xFFEEF0EE),
        textMuted = Color(0xFF90969C)
    )

    val LeicaGraphite = DarkroomPalette(
        id = "leica_graphite",
        label = "Leica Graphit",
        canvas = Color(0xFF131416),
        topBar = Color(0xFF1B1C20),
        panel = Color(0xFF1D1E22),
        card = Color(0xFF24262B),
        elevated = Color(0xFF2D3036),
        recessed = Color(0xFF141519),
        border = Color(0xFF383B44),
        accent = Color(0xFFDE5C4A),
        secondary = Color(0xFF78BAA2),
        textPrimary = Color(0xFFF0F1F4),
        textMuted = Color(0xFF969AA4)
    )

    // Backwards-compatible alias
    val DarkroomWarm = LaternaTactile

    val All = listOf(LaternaTactile, StudioMint, LeicaGraphite)

    fun byId(id: String): DarkroomPalette = All.firstOrNull { it.id == id } ?: LaternaTactile
}

val LocalDarkroomPalette = staticCompositionLocalOf { StudioPalettes.LaternaTactile }
val LocalTactileOptions = staticCompositionLocalOf { TactileDisplayOptions() }

@Composable
fun SpektrafilmStudioTheme(
    palette: DarkroomPalette = StudioPalettes.LaternaTactile,
    tactileOptions: TactileDisplayOptions = TactileDisplayOptions(),
    appLang: String = "en",
    content: @Composable () -> Unit
) {
    val colorScheme = darkColorScheme(
        primary = palette.accent,
        onPrimary = Color(0xFF12110F),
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
        small = RoundedCornerShape(9.dp),
        medium = RoundedCornerShape(12.dp),
        large = RoundedCornerShape(16.dp)
    )

    CompositionLocalProvider(
        LocalDarkroomPalette provides palette,
        LocalTactileOptions provides tactileOptions,
        LocalAppLang provides appLang
    ) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = typography,
            shapes = shapes,
            content = content
        )
    }
}
