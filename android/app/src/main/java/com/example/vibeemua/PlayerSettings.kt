package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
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
    enabled: Boolean = true,
    changed: (T) -> Unit,
) {
    var visible by rememberSaveable { mutableStateOf(false) }
    ItemRow(title, detail = display(value), enabled = enabled, action = { visible = true }) {
        Icon(Icons.Default.ArrowDropDown, null)
    }
    if (visible && enabled) {
        AlertDialog(onDismissRequest = { visible = false }, title = { Text(title) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    ChoiceList(value, choices, display) { option -> visible = false; changed(option) }
                }
            }, confirmButton = { TextButton({ visible = false }) { Text("Cancel") } })
    }
}

@Composable
internal fun <T> ChoiceList(value: T, choices: List<T>, display: (T) -> String, changed: (T) -> Unit) {
    Column(Modifier.selectableGroup()) {
        for (option in choices) {
            val selected = option == value
            Row(Modifier.fillMaxWidth().selectable(selected, role = Role.RadioButton, onClick = { changed(option) })
                .heightIn(min = 48.dp).padding(vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                RadioButton(selected, null)
                Text(display(option))
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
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
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(title, Modifier.align(Alignment.CenterVertically).padding(end = 8.dp),
                style = MaterialTheme.typography.bodyLarge)
            Text(label(number), Modifier.align(Alignment.CenterVertically),
                color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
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
        ToggleRow("Mono output", options.mono) { update(options.copy(mono = it)) }
        ChoiceRow("Fast-forward", options.fastForwardAudio, FastForwardAudio.entries, { it.label }) {
            update(options.copy(fastForwardAudio = it))
        }
    }
}

@Composable
internal fun GeneralSettings(options: AppOptions, update: (AppOptions) -> Unit, hardcore: Boolean = false) {
    Panel {
        ChoiceRow("Appearance", options.theme, ThemeChoice.entries, { it.label }) { update(options.copy(theme = it)) }
        ToggleRow("Full screen", options.immersive) { update(options.copy(immersive = it)) }
        ToggleRow("Save session automatically", options.saveSession) { update(options.copy(saveSession = it)) }
        ToggleRow("Keep clock running on load", options.keepClockRunningOnLoad) {
            update(options.copy(keepClockRunningOnLoad = it))
        }
    }
    SectionTitle("Speed")
    Panel {
        val minimum = if (hardcore) 100 else 1
        val selected = options.speedPercent.coerceAtLeast(minimum)
        val presets = listOf(25, 50, 75, 100, 125, 150, 200, 300, 400).filter { it >= minimum }
        var custom by rememberSaveable { mutableStateOf(false) }
        ChoiceRow("Gameplay speed", selected, presets + 0,
            { if (it == 0) "Custom…" else "$it%" }) {
            if (it == 0) custom = true else update(options.copy(speedPercent = it))
        }
        if (custom) {
            var input by rememberSaveable(minimum) { mutableStateOf(selected.toString()) }
            val speed = input.toIntOrNull()?.takeIf { it in minimum..400 }
            AlertDialog(onDismissRequest = { custom = false }, title = { Text("Gameplay speed") },
                text = {
                    OutlinedTextField(input, { input = it.filter(Char::isDigit).take(3) },
                        label = { Text("Percent ($minimum–400)") }, isError = speed == null,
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
        ToggleRow("Show speed", options.showSpeed) { update(options.copy(showSpeed = it)) }
    }
}

@Composable
internal fun IntegerScalingRow(checked: Boolean, compact: Boolean = false, change: (Boolean) -> Unit) {
    ToggleRow("Integer scaling", checked, compact = compact, changed = change)
}

@Composable
internal fun VideoSettings(options: AppOptions, update: (AppOptions) -> Unit) {
    Panel {
        IntegerScalingRow(options.integerScale) {
            update(options.copy(integerScale = it))
        }
        ChoiceRow("Display filter", options.screenFilter, ScreenFilter.entries, { it.label }) {
            update(options.copy(screenFilter = it))
        }
        ChoiceRow("CGB colors", options.cgbColors, CgbColors.entries, { it.label }) {
            update(options.copy(cgbColors = it))
        }
        ToggleRow("Show SGB border", options.showSgbBorder) {
            update(options.copy(showSgbBorder = it))
        }
    }
    if (options.screenFilter == ScreenFilter.Scanlines || options.screenFilter == ScreenFilter.Grid) {
        Note("Minimum scale for this filter is 3×.")
    }
    PaletteSettings(options.dmgPalette) { update(options.copy(dmgPalette = it)) }
}
