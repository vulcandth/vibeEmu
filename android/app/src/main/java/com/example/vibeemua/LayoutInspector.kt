package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.example.vibeemua.ui.theme.*
import kotlin.math.roundToInt

@Composable
internal fun AddButtonDialog(available: List<Control>, close: () -> Unit, add: (Control) -> Unit) {
    AlertDialog(onDismissRequest = close, title = { Text("Add button") },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                for (key in available) {
                    Row(Modifier.fillMaxWidth().clip(itemShape).clickable { add(key) }.heightIn(min = 52.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        val side = TOOL_SIZE_DP.dp
                        ControlArt(key, false, Modifier.size(side, if (key.menu) 32.dp else side)
                            .clearAndSetSemantics {})
                        Text(key.label, Modifier.weight(1f).padding(horizontal = 12.dp), color = Paper,
                            style = MaterialTheme.typography.bodyLarge)
                        Icon(Icons.Default.Add, null, tint = Sky)
                    }
                }
            }
        },
        confirmButton = { TextButton(close) { Text("Cancel") } })
}

@Composable
internal fun LayoutInspector(
    canvas: LayoutCanvas, edits: LayoutHistory, scene: LayoutScene, selection: Set<Control>, primary: Control,
    modifier: Modifier, snap: Boolean, snapInMenu: Boolean, toggleSnap: () -> Unit, redoInMenu: Boolean,
    duplicate: Control?, insert: (Control) -> Unit, lcd: LayoutLcd, setInteger: (Boolean) -> Unit,
) {
    val layout = scene.layout
    val spec = layout.parts.getValue(primary)
    var turbo by rememberSaveable { mutableStateOf(false) }
    val group = selection.size > 1
    val linked = group && layout.members(primary) == selection
    val canGroup = !primary.required
    val screen = primary == Control.Screen
    val controls: @Composable () -> Unit = {
        if (group) {
            TextButton({
                edits.commit(layout.grouped(selection, !linked), if (linked) setOf(primary) else selection)
            }, contentPadding = PaddingValues(horizontal = 6.dp)) {
                Text(if (linked) "Ungroup" else "Group")
            }
        } else if (primary.turbo) {
            TextButton({ turbo = true }, contentPadding = PaddingValues(horizontal = 6.dp)) { Text("Turbo") }
        }
        if (canGroup) {
            ToggleTool(PlayerIcons.Multiple, "Select multiple", edits.multiple) {
                if (edits.multiple) {
                    edits.multiple = false
                    edits.select(layout, primary)
                } else edits.multiple = true
            }
            ToolButton(Icons.Default.Delete, "Remove", {
                edits.commit(layout.without(selection))
            }, tint = Sunset)
        }
        LayoutOptions(canvas, edits, snap, snapInMenu, toggleSnap, redoInMenu, duplicate, insert)
    }
    Surface(modifier, color = Shell) {
        BoxWithConstraints(Modifier.padding(horizontal = 10.dp)) {
            val fontScale = LocalDensity.current.fontScale
            // Reserve space for the selection and the overflow button. On small
            // phones the label can wrap beside its switch. With large text or
            // a narrow side panel use a separate row below the size slider.
            val scale = fontScale.coerceAtLeast(1f)
            val switchSpace = maxWidth - 130.dp * scale - 48.dp
            val roomForSwitch = switchSpace >= 120.dp * scale
            // Keep the stage stationary during a drag, even when selecting
            // another control. Reserve another touch row when the switch wraps.
            val height = if (canvas.wide) Modifier else Modifier.height(
                158.dp * scale + if (roomForSwitch) 0.dp else 48.dp
            )
            val scaling: @Composable () -> Unit = {
                IntegerScalingRow(lcd.integer, compact = true, change = setInteger)
            }
            val twoRows = canGroup && maxWidth < (if (group || primary.turbo || fontScale > 1.25f) 324.dp else 260.dp)
            key(selection) {
                Column(height.widthIn(max = 680.dp).align(Alignment.TopCenter).fillMaxWidth()
                    .verticalScroll(rememberScrollState()).padding(vertical = 3.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        SelectionMenu(edits, scene, selection, primary, Modifier.weight(1f))
                        if (screen && roomForSwitch) Box(Modifier.widthIn(max = switchSpace).width(IntrinsicSize.Max)) {
                            scaling()
                        }
                        if (!twoRows) controls()
                    }
                    if (twoRows) {
                        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                            verticalAlignment = Alignment.CenterVertically) { controls() }
                    }
                    HorizontalDivider()
                    SizeSlider(canvas, edits, scene, selection, primary, lcd)
                    if (screen) {
                        if (!roomForSwitch) scaling()
                        ToggleRow("Allow buttons over screen", layout.overlay, compact = true) {
                            edits.commit(layout.copy(overlay = it), selection)
                        }
                    } else {
                        LayoutSlider("Opacity", spec.opacity, 20..100, { value ->
                            edits.preview(layout.change(selection) { it.copy(opacity = value) }, selection)
                        }, edits::finish)
                    }
                }
            }
        }
    }
    if (turbo && primary.turbo) {
        TurboDialog(primary, spec, { turbo = false }) { value ->
            edits.commit(layout.change(setOf(primary)) { value }, selection)
            turbo = false
        }
    }
}

@Composable
private fun SizeSlider(canvas: LayoutCanvas, edits: LayoutHistory, scene: LayoutScene,
                       selection: Set<Control>, primary: Control, lcd: LayoutLcd) {
    // Use the initial center and surrounding controls throughout one gesture.
    var original by remember(canvas, lcd.integer) { mutableStateOf<LayoutScene?>(null) }
    val start = original ?: scene
    val density = LocalDensity.current.density
    val stops = if (primary == Control.Screen && lcd.integer) {
        remember(canvas, start, lcd.frame, density) { canvas.screenStops(start, lcd.frame, density) }
    } else null
    val range = if (stops == null) canvas.range(start, selection, primary)
        else stops.keys.first()..stops.keys.last()
    val value = if (stops == null) canvas.scale(primary, scene.boxes.getValue(primary)).roundToInt()
        else lcd.multiple
    LayoutSlider("Size", value, range, { selected ->
        original = start
        val next = stops?.getValue(selected) ?: canvas.resize(start, selection, primary, selected)
        if (next != start.layout || start != scene) edits.preview(next, selection)
    }, {
        edits.finish()
        original = null
    }, if (stops == null) null else lcd.scaleLabel)
}

@Composable
private fun SelectionMenu(edits: LayoutHistory, scene: LayoutScene, selection: Set<Control>,
                          primary: Control, modifier: Modifier) {
    var menu by remember { mutableStateOf(false) }
    Box(modifier) {
        Row(Modifier.fillMaxWidth().clip(itemShape).clickable { menu = true }.heightIn(min = 48.dp)
            .padding(start = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            val label = when {
                selection.size == 1 -> primary.label
                selection == setOf(Control.A, Control.B) -> "A + B"
                else -> "${selection.size} buttons"
            }
            Column(Modifier.weight(1f, false)) {
                Text("Selected", color = Paper, style = MaterialTheme.typography.labelSmall)
                Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    color = Sky, style = MaterialTheme.typography.titleMedium)
            }
            Icon(Icons.Default.ArrowDropDown, "Select control", tint = Sky)
        }
        DropdownMenu(menu, { menu = false }) {
            Text("Select control", Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                style = MaterialTheme.typography.labelLarge)
            for (key in Control.entries.filter { it in scene.boxes }) {
                DropdownMenuItem(text = { Text(key.label) }, trailingIcon = {
                    if (key in selection) Icon(Icons.Default.Check, null, tint = Sky)
                }, onClick = {
                    menu = false
                    edits.select(scene.layout, key, toggle = true)
                })
            }
        }
    }
}

@Composable
private fun LayoutOptions(canvas: LayoutCanvas, edits: LayoutHistory,
                          snap: Boolean, snapInMenu: Boolean, toggleSnap: () -> Unit, redoInMenu: Boolean,
                          duplicate: Control?, insert: (Control) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        ToolButton(Icons.Default.MoreVert, "Layout options", { open = true })
        DropdownMenu(open, { open = false }) {
            if (duplicate != null) DropdownMenuItem(text = { Text("Duplicate ${duplicate.duplicate!!.label}") },
                onClick = { open = false; insert(duplicate) })
            if (snapInMenu) DropdownMenuItem(text = { Text("Snap to grid") },
                trailingIcon = { Checkbox(snap, null) }, onClick = { toggleSnap(); open = false })
            if (redoInMenu) DropdownMenuItem(text = { Text("Redo") }, enabled = edits.canRedo,
                onClick = { edits.redo(); open = false })
            DropdownMenuItem(text = { Text("Reset ${canvas.orientation} layout") }, onClick = {
                edits.commit(PadLayout.Automatic)
                open = false
            })
        }
    }
}

@Composable
private fun LayoutSlider(title: String, value: Int, range: IntRange, preview: (Int) -> Unit,
                         finish: () -> Unit, scaleLabel: String? = null) {
    val label = scaleLabel ?: "$value%"
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 6.dp)) {
        val stack = maxWidth < 230.dp * LocalDensity.current.fontScale
        val slider: @Composable (Modifier) -> Unit = { modifier ->
            Slider(value.toFloat(), { preview(it.roundToInt().coerceIn(range)) },
                modifier.semantics { contentDescription = title; stateDescription = label },
                steps = if (scaleLabel == null) 0 else (range.last - range.first - 1).coerceAtLeast(0),
                enabled = range.first < range.last, onValueChangeFinished = finish,
                valueRange = range.first.toFloat()..maxOf(range.last, range.first + 1).toFloat())
        }
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(title, if (stack) Modifier.weight(1f) else Modifier.width(76.dp * LocalDensity.current.fontScale),
                style = MaterialTheme.typography.bodyMedium)
            if (!stack) slider(Modifier.weight(1f))
            Text(label, Modifier.width(56.dp * LocalDensity.current.fontScale), textAlign = TextAlign.End,
                style = MaterialTheme.typography.labelLarge, color = Sky)
        }
        if (stack) Box(Modifier.padding(top = 26.dp * LocalDensity.current.fontScale)) {
            slider(Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun TurboDialog(key: Control, spec: ControlSpec, close: () -> Unit, change: (ControlSpec) -> Unit) {
    var rate by rememberSaveable { mutableIntStateOf(spec.rate) }
    var toggle by rememberSaveable { mutableStateOf(spec.toggle) }
    AlertDialog(onDismissRequest = close, title = { Text(key.label) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            RangeRow("Presses per second", rate, 2..15, label = { it.toString() }) { rate = it }
            ChoiceList(toggle, listOf(false, true), { if (it) "Tap to toggle turbo" else "Hold for turbo" }) {
                toggle = it
            }
        }
    }, confirmButton = {
        TextButton({ change(spec.copy(rate = rate, toggle = toggle)) }) { Text("Done") }
    }, dismissButton = { TextButton(close) { Text("Cancel") } })
}
