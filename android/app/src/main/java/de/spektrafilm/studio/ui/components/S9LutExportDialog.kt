package de.spektrafilm.studio.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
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

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun S9LutExportDialog(
    selectedSpace: String,
    selectedSize: Int,
    onSelectSpace: (String) -> Unit,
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
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = tr("lut.export_dialog_sub"),
                    color = palette.textMuted,
                    fontSize = 12.sp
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
                    for ((id, key) in listOf(
                        "vlog" to "lut.space_vlog",
                        "srgb" to "lut.space_srgb",
                        "adobe_rgb" to "lut.space_adobe_rgb"
                    )) {
                        PillChip(
                            label = tr(key),
                            selected = selectedSpace.equals(id, ignoreCase = true),
                            onClick = { onSelectSpace(id) }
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
                    for (sz in listOf(17, 33)) {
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
