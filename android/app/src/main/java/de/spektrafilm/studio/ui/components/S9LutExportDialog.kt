package de.spektrafilm.studio.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.spektrafilm.studio.ui.i18n.tr
import de.spektrafilm.studio.ui.theme.LocalDarkroomPalette

private val LUT_INPUT_SPACES = listOf(
    "v_log" to "V-Log",
    "s_log3" to "S-Log3",
    "c_log3" to "C-Log3",
    "n_log" to "N-Log",
    "f_log2" to "F-Log2",
    "apple_log" to "Apple Log",
    "display_p3" to "Display P3",
    "srgb" to "sRGB",
    "adobe_rgb" to "Adobe RGB"
)

private val LUT_OUTPUT_SPACES = listOf(
    "srgb" to "sRGB / Rec.709",
    "display_p3" to "Display P3",
    "adobe_rgb" to "Adobe RGB"
)

private val LUT_FORMATS = listOf(
    "cube" to ".cube",
    "vlt" to ".vlt",
    "dl3" to ".3dl",
    "csp" to ".csp",
    "look" to ".look",
    "clf" to ".clf"
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun S9LutExportDialog(
    selectedSpace: String,
    selectedOutputSpace: String,
    selectedFormat: String,
    selectedSize: Int,
    onSelectSpace: (String) -> Unit,
    onSelectOutputSpace: (String) -> Unit,
    onSelectFormat: (String) -> Unit,
    onSelectSize: (Int) -> Unit,
    onDismiss: () -> Unit,
    onConfirmSave: () -> Unit
) {
    val palette = LocalDarkroomPalette.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = palette.panel,
        titleContentColor = palette.textPrimary,
        textContentColor = palette.textMuted,
        title = {
            Text(
                text = tr("lut.export_dialog_title"),
                fontWeight = FontWeight.SemiBold,
                fontSize = 15.sp
            )
        },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(9.dp)
            ) {
                Text(
                    text = tr("lut.export_dialog_sub"),
                    color = palette.textMuted,
                    fontSize = 11.5.sp
                )
                Text(
                    text = tr("lut.export_dialog_space"),
                    color = palette.textPrimary,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in LUT_INPUT_SPACES) {
                        PillChip(
                            label = label,
                            selected = selectedSpace.equals(id, ignoreCase = true),
                            onClick = { onSelectSpace(id) }
                        )
                    }
                }
                Text(
                    text = "Ausgangsfarbraum",
                    color = palette.textPrimary,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in LUT_OUTPUT_SPACES) {
                        PillChip(
                            label = label,
                            selected = selectedOutputSpace.equals(id, ignoreCase = true),
                            onClick = { onSelectOutputSpace(id) }
                        )
                    }
                }
                Text(
                    text = "Format",
                    color = palette.textPrimary,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    for ((id, label) in LUT_FORMATS) {
                        PillChip(
                            label = label,
                            selected = selectedFormat.equals(id, ignoreCase = true),
                            onClick = { onSelectFormat(id) }
                        )
                    }
                }
                Spacer(Modifier.height(2.dp))
                Text(
                    text = tr("lut.export_dialog_size"),
                    color = palette.textPrimary,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium
                )
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (sz in listOf(17, 33, 65)) {
                        PillChip(
                            label = "${sz}³",
                            selected = selectedSize == sz,
                            onClick = { onSelectSize(sz) }
                        )
                    }
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(tr("app.cancel"), color = palette.textMuted)
            }
        },
        confirmButton = {
            Button(
                onClick = onConfirmSave,
                colors = ButtonDefaults.buttonColors(
                    containerColor = palette.accent,
                    contentColor = Color(0xFF100F0D)
                )
            ) {
                Text(tr("lut.export_dialog_confirm"))
            }
        }
    )
}
