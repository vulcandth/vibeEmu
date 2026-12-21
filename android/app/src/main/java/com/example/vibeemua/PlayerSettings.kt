package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/** One picker for thumb, D-pad and keyboard navigation. The list scrolls
 * within the dialog even when the option names wrap on a narrow phone. */
@Composable
internal fun <T> ChoiceRow(
    title: String,
    value: T,
    choices: List<T>,
    display: (T) -> String,
    changed: (T) -> Unit,
) {
    var visible by rememberSaveable { mutableStateOf(false) }
    ItemRow(title, detail = display(value), action = { visible = true }) {
        Icon(Icons.Default.ArrowDropDown, null)
    }
    if (visible) {
        AlertDialog(onDismissRequest = { visible = false }, title = { Text(title) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    choices.forEach { option ->
                        val selected = option == value
                        Row(Modifier.fillMaxWidth().selectable(selected,
                            role = Role.RadioButton, onClick = { visible = false; changed(option) })
                            .heightIn(min = 48.dp).padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            RadioButton(selected, null)
                            Text(display(option))
                        }
                    }
                }
            }, confirmButton = { TextButton({ visible = false }) { Text("Cancel") } })
    }
}

@Composable
internal fun RangeRow(
    title: String,
    value: Int,
    range: IntRange,
    label: (Int) -> String = { "$it%" },
    preview: (Int) -> Unit = {},
    change: (Int) -> Unit,
) {
    var draft by remember { mutableStateOf<Int?>(null) }
    val number = draft ?: value
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            Text(label(number), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
        }
        Slider(number.toFloat(), { draft = it.roundToInt().also(preview) },
            modifier = Modifier.semantics { contentDescription = title; stateDescription = label(number) },
            valueRange = range.first.toFloat()..range.last.toFloat(),
            onValueChangeFinished = { draft?.let(change); draft = null })
    }
}

@Composable
internal fun AudioSettings(options: AppOptions, update: (AppOptions) -> Unit) {
    Panel {
        ToggleRow("Enable sound", options.soundEnabled) { update(options.copy(soundEnabled = it)) }
        RangeRow("Volume", options.volume, 0..100) { update(options.copy(volume = it)) }
        ToggleRow("Mono output", options.mono, "Mix the left and right channels.") { update(options.copy(mono = it)) }
    }
    Note("Sound follows Android’s audio output and mutes at speeds other than 100%.")
}

@Composable
internal fun GeneralSettings(options: AppOptions, update: (AppOptions) -> Unit) {
    Panel {
        ChoiceRow("Appearance", options.theme, ThemeChoice.entries, { it.label }) { update(options.copy(theme = it)) }
        ToggleRow("Full screen", options.immersive, "Hide the system bars while playing.") { update(options.copy(immersive = it)) }
    }
    SectionTitle("Speed")
    Panel {
        val presets = listOf(25, 50, 75, 100, 125, 150, 200, 300, 400)
        var custom by rememberSaveable { mutableStateOf(false) }
        ChoiceRow("Gameplay speed", options.speedPercent, presets + 0,
            { if (it == 0) "Custom…" else "$it%" }) {
            if (it == 0) custom = true else update(options.copy(speedPercent = it))
        }
        if (custom) {
            var input by rememberSaveable { mutableStateOf(options.speedPercent.toString()) }
            val speed = input.toIntOrNull()?.takeIf { it in 1..400 }
            AlertDialog(onDismissRequest = { custom = false }, title = { Text("Gameplay speed") },
                text = {
                    OutlinedTextField(input, { input = it.filter(Char::isDigit).take(3) },
                        label = { Text("Percent (1–400)") }, isError = speed == null,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number), singleLine = true)
                },
                confirmButton = { TextButton(enabled = speed != null, onClick = {
                    speed?.let { update(options.copy(speedPercent = it)) }
                    custom = false
                }) { Text("Apply") } },
                dismissButton = { TextButton({ custom = false }) { Text("Cancel") } })
        }
        ChoiceRow("Fast-forward", options.fastForward, listOf(200, 300, 400, 800, 0),
            { if (it == 0) "Unlimited" else "${it / 100}×" }) { update(options.copy(fastForward = it)) }
        ToggleRow("Show speed", options.showSpeed, "Display actual speed as a percentage.") { update(options.copy(showSpeed = it)) }
    }
    Note("Tap fast-forward to toggle it or hold it for a short burst. Tab on a keyboard and R2 on a controller also work if they’re unassigned.")
    Note("The game pauses when you leave the app or open a menu. Battery saves are written every 30 seconds and when you leave the game.")
}

@Composable
internal fun VideoSettings(options: AppOptions, update: (AppOptions) -> Unit) {
    Panel {
        ToggleRow("Integer scaling", options.integerScale, "Use whole pixels where the screen allows. Extra space stays black.") {
            update(options.copy(integerScale = it))
        }
        ChoiceRow("Display filter", options.screenFilter, ScreenFilter.entries, { it.label }) {
            update(options.copy(screenFilter = it))
        }
        ToggleRow("Show SGB border", options.showSgbBorder, "Show the frame supplied by a Super Game Boy game.") {
            update(options.copy(showSgbBorder = it))
        }
    }
    Note("Scanlines and the LCD grid appear when each Game Boy pixel can occupy at least three screen pixels.")
    PaletteSettings(options.dmgPalette) { update(options.copy(dmgPalette = it)) }
}
