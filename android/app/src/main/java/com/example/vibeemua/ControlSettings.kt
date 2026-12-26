package com.example.vibeemua

import android.view.KeyEvent
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.imageResource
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
        PageLink("Edit controls", "Layout, D-pad diagonals and haptics") { editing = true }
    }
    if (editing) TouchSettings(touch, frame, options.immersive, ::change) { editing = false }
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
private fun TouchSettings(style: TouchStyle, frame: FrameSize, immersive: Boolean,
                          change: (TouchStyle) -> Unit, close: () -> Unit) {
    var testing by rememberSaveable { mutableStateOf(false) }
    var arranging by rememberSaveable { mutableStateOf(false) }
    var portrait by rememberSaveable(stateSaver = buttonLayoutSaver) { mutableStateOf(style.portrait) }
    var landscape by rememberSaveable(stateSaver = buttonLayoutSaver) { mutableStateOf(style.landscape) }
    var selected by rememberSaveable { mutableStateOf(TouchGroup.FastForward) }
    var selectedAction by rememberSaveable { mutableStateOf(InputAction.A) }
    val draft = if (arranging) style.copy(portrait = portrait, landscape = landscape) else style
    val touch = remember { TouchInput() }
    var boost by remember { mutableStateOf(false) }
    fun endTest() { touch.release(); testing = false; boost = false }
    fun back() {
        when {
            testing -> endTest()
            arranging -> arranging = false
            else -> close()
        }
    }
    val fullSize = testing || arranging
    EditorWindow(::back, if (fullSize) Shell else MaterialTheme.colorScheme.background,
        immersive = fullSize && immersive) {
        if (testing) {
            PlayerLayout("Test controls", frame, touch, draft, true, true, ::endTest, boost, { boost = it }, null) {
                Box(it, contentAlignment = Alignment.Center) {
                    Image(ImageBitmap.imageResource(R.drawable.cloudrise), null,
                        Modifier.fillMaxSize(), filterQuality = FilterQuality.None)
                    Button(::endTest, Modifier.align(Alignment.BottomCenter).padding(8.dp)) { Text("Done testing") }
                }
            }
        } else if (arranging) {
            ArrangeButtons(draft, frame, selected, selectedAction,
                select = { group, action -> selected = group; selectedAction = action ?: InputAction.A },
                edit = { wide, layout -> if (wide) landscape = layout else portrait = layout },
                test = { testing = true }, cancel = ::back,
                apply = { change(draft); arranging = false })
        } else {
            BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                val viewport = Size(maxWidth.value, maxHeight.value)
                Column(Modifier.widthIn(max = 1060.dp).fillMaxSize()) {
                    AppBar("Edit controls", close) {
                        TextButton({ testing = true; touch.release() }) { Text("Test layout") }
                    }
                    TouchEditor(style, change, viewport, frame) {
                        portrait = style.portrait
                        landscape = style.landscape
                        selected = TouchGroup.FastForward
                        selectedAction = InputAction.A
                        arranging = true
                    }
                }
            }
        }
    }
}

@Composable
private fun TouchEditor(style: TouchStyle, change: (TouchStyle) -> Unit, viewport: Size,
                        frame: FrameSize, arrange: () -> Unit) {
    // Sliders redraw the buttons while dragging. Only commit preferences when
    // the gesture finishes so storage and the emulator stay out of this path.
    var draft by remember(style) { mutableStateOf(style) }
    var confirmReset by rememberSaveable { mutableStateOf(false) }
    if (confirmReset) {
        Prompt("Restore touch controls?", "This resets both layouts and all touch settings.", "Restore",
            { confirmReset = false }) { confirmReset = false; change(TouchStyle()) }
    }
    val board = remember(viewport, frame, draft.size, draft.height, draft.mirror) {
        TouchBoard(viewport.width, viewport.height, frame.aspect, draft)
    }
    @Composable fun settings() {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Panel {
                PageLink("Arrange buttons", "Move or resize the pads and fast-forward", PlayerIcons.Controller, arrange)
            }
            Panel {
                RangeRow("D-pad diagonals", style.diagonal, diagonalWidths, label = {
                    when (it) {
                        0 -> "Four-way"
                        DEFAULT_DIAGONAL -> "$it° · Default"
                        else -> "$it°"
                    }
                }, preview = { draft = style.copy(diagonal = it) }) { change(style.copy(diagonal = it)) }
            }
            Panel {
                RangeRow("Size", style.size, 70..120, preview = { draft = style.copy(size = it) }) {
                    change(style.copy(size = it))
                }
                RangeRow("Height", style.height, -100..100, label = {
                    when { it == 0 -> "Center"; it < 0 -> "${-it}% down"; else -> "$it% up" }
                }, preview = { draft = style.copy(height = it) }) { change(style.copy(height = it)) }
                RangeRow("Opacity", style.opacity, 30..100, preview = { draft = style.copy(opacity = it) }) {
                    change(style.copy(opacity = it))
                }
            }
            Panel {
                ToggleRow("Swap sides", style.mirror, "Put A and B on the left.") { change(style.copy(mirror = it)) }
                ToggleRow("Haptic feedback", style.haptics) { change(style.copy(haptics = it)) }
            }
            OutlinedButton({
                if (style.portrait.isEmpty() && style.landscape.isEmpty()) change(TouchStyle())
                else confirmReset = true
            }, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Text("Restore defaults")
            }
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val scroll = rememberScrollState()
        if (maxWidth >= 620.dp && maxHeight >= 180.dp) {
            Row(Modifier.fillMaxSize()) {
                TouchPreview(board, draft, Modifier.weight(1f).fillMaxHeight())
                Column(Modifier.weight(1f).verticalScroll(scroll)) { settings() }
            }
        } else if (maxHeight >= 420.dp) {
            val previewHeight = minOf(maxHeight * .43f, 340.dp)
            Column(Modifier.fillMaxSize()) {
                TouchPreview(board, draft, Modifier.fillMaxWidth().height(previewHeight))
                Column(Modifier.weight(1f).verticalScroll(scroll)) { settings() }
            }
        } else {
            Column(Modifier.verticalScroll(scroll)) {
                TouchPreview(board, draft, Modifier.fillMaxWidth().height(214.dp))
                settings()
            }
        }
    }
}

@Composable
private fun TouchPreview(board: TouchBoard, style: TouchStyle, modifier: Modifier) {
    val input = remember { TouchInput() }
    var boost by remember { mutableStateOf(false) }
    BoxWithConstraints(modifier.background(Shell).padding(10.dp), contentAlignment = AbsoluteAlignment.TopLeft) {
        val layout = style.layout(board.wide)
        val buttons = remember(board, layout, maxWidth, maxHeight) {
            board.preview(layout, Size(maxWidth.value, maxHeight.value))
        }
        input.Buttons(buttons, style, true, boost, { boost = it }, showZones = true)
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
