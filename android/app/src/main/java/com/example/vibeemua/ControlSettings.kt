package com.example.vibeemua

import android.view.KeyEvent
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import com.example.vibeemua.ui.theme.Shell

@Composable
internal fun ControlSettings(options: AppOptions, update: (AppOptions) -> Unit, controllers: List<String>,
                             frame: FrameSize) {
    var editing by rememberSaveable { mutableStateOf(false) }
    var mapping by rememberSaveable { mutableStateOf<Boolean?>(null) }
    val touch = options.touch
    fun change(style: TouchStyle) { update(options.copy(touch = style)) }
    SectionTitle("Touchscreen")
    Panel {
        ToggleRow("Show touch controls", options.showTouch) { update(options.copy(showTouch = it)) }
        ToggleRow("Hide with a gamepad", options.hideTouchWithController, enabled = options.showTouch) {
            update(options.copy(hideTouchWithController = it))
        }
        ToggleRow("Haptic feedback", touch.haptics) { change(touch.copy(haptics = it)) }
        PageLink("Edit layout") { editing = true }
    }
    DirectionSettings(touch, ::change)
    if (editing) LayoutEditor(touch, frame, options.immersive, ::change) { editing = false }
    SectionTitle("Physical controls")
    Panel {
        PageLink("Gamepad buttons") { mapping = true }
        PageLink("Keyboard keys") { mapping = false }
    }
    mapping?.let { MappingDialog(it) { mapping = null } }
    val connected = controllers.withIndex().filter { it.value != "No controller" }
    SectionTitle("Controllers")
    if (connected.isEmpty()) {
        Note("No gamepad connected.")
    } else {
        Panel { connected.forEach { (index, name) -> ItemRow("Player ${index + 1}", detail = name) } }
    }
    Note("Super Game Boy supports four gamepads. Touch and keyboard control player 1.")
}

@Composable
private fun DirectionSettings(style: TouchStyle, change: (TouchStyle) -> Unit) {
    var pressed by remember { mutableIntStateOf(0) }
    var degrees by remember(style.diagonal) { mutableIntStateOf(style.diagonal) }
    Panel {
        BoxWithConstraints(Modifier.fillMaxWidth().padding(12.dp), contentAlignment = Alignment.Center) {
            val pad: @Composable () -> Unit = {
                TouchDPad(style.copy(diagonal = degrees), pressed, { pressed = it },
                    Modifier.size(132.dp).background(Shell, itemShape).padding(6.dp), showZones = true)
            }
            val settings: @Composable () -> Unit = {
                RangeRow("D-pad diagonals", style.diagonal, diagonalWidths, label = {
                    when (it) {
                        0 -> "Four-way"
                        DEFAULT_DIAGONAL -> "$it° · Default"
                        else -> "$it°"
                    }
                }, preview = { degrees = it }) { change(style.copy(diagonal = it)) }
            }
            if (maxWidth < 316.dp) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                pad()
                settings()
            } else Row(verticalAlignment = Alignment.CenterVertically) {
                pad()
                Box(Modifier.weight(1f)) { settings() }
            }
        }
    }
}

private fun keyName(code: Int): String = KeyEvent.keyCodeToString(code).removePrefix("KEYCODE_")
    .removePrefix("BUTTON_").replace('_', ' ')

@Composable
private fun MappingDialog(pad: Boolean, close: () -> Unit) {
    val context = LocalContext.current
    val repository = remember(context) { InputMappingsRepository(context) }
    var mappings by remember { mutableStateOf(repository.load()) }
    var binding by rememberSaveable { mutableStateOf<InputAction?>(null) }
    var waiting by rememberSaveable { mutableStateOf<Int?>(null) }
    var reset by rememberSaveable { mutableStateOf(false) }
    fun cancel() { binding = null; waiting = null }
    fun commit(next: InputMappings) { InputMappingStore.set(context, next); mappings = next; cancel() }

    Dialog(onDismissRequest = close) {
        Surface(shape = panelShape, color = MaterialTheme.colorScheme.surface) {
            Column {
                AppBar(if (pad) "Gamepad" else "Keyboard", close)
                Column(Modifier.weight(1f, false).verticalScroll(rememberScrollState())) {
                    InputAction.entries.forEach { action ->
                        ItemRow(action.label, action = { binding = action }) {
                            Text(keyName(mappings.bindings(pad).getValue(action)), color = MaterialTheme.colorScheme.primary)
                        }
                    }
                }
                TextButton({ reset = true }, Modifier.fillMaxWidth()) { Text("Restore defaults") }
            }
        }
    }
    if (reset) Prompt("Restore bindings?", "This resets only the selected input device.", "Restore",
        { reset = false }) {
        val defaults = repository.defaults()
        commit(if (pad) mappings.copy(controller = defaults.controller) else mappings.copy(keyboard = defaults.keyboard))
        reset = false
    }
    val target = binding ?: return
    val code = waiting
    val conflict = code?.let { mappings.conflicting(target, pad, it) }
    if (code != null && conflict != null) {
        Prompt("Swap buttons?", "${keyName(code)} controls ${conflict.label}. Swap it with ${target.label}?", "Swap",
            ::cancel) { commit(mappings.assign(target, pad, code)) }
    } else {
        CaptureKey(pad, target, ::cancel) { candidate ->
            if (mappings.conflicting(target, pad, candidate) == null) commit(mappings.assign(target, pad, candidate))
            else waiting = candidate
        }
    }
}

@Composable
private fun CaptureKey(pad: Boolean, action: InputAction, cancel: () -> Unit, bind: (Int) -> Unit) {
    val focus = remember { FocusRequester() }
    val device = if (pad) "gamepad button" else "keyboard key"
    var tip by remember { mutableStateOf("Press a $device for ${action.label}.") }
    Dialog(onDismissRequest = cancel) {
        Surface(Modifier.onPreviewKeyEvent { key ->
            val event = key.nativeKeyEvent
            val code = event.keyCode
            when {
                code == KeyEvent.KEYCODE_BACK -> false
                code == KeyEvent.KEYCODE_ESCAPE -> { cancel(); true }
                event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0 -> true
                code in listOf(KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_BUTTON_MODE, KeyEvent.KEYCODE_UNKNOWN,
                    KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_POWER) -> {
                    tip = "That key is reserved. Try another $device."
                    true
                }
                isGameControllerDevice(event.device) != pad -> { tip = "Use a $device for this binding."; true }
                else -> { bind(code); true }
            }
        }.focusRequester(focus).focusable(), shape = panelShape) {
            Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("Assign ${action.label}", style = MaterialTheme.typography.titleLarge)
                Text(tip)
                TextButton(cancel, Modifier.align(Alignment.End)) { Text("Cancel") }
            }
            LaunchedEffect(Unit) { focus.requestFocus() }
        }
    }
}
