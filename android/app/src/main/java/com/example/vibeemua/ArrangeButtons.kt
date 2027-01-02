package com.example.vibeemua

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.imageResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import com.example.vibeemua.ui.theme.*
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

@Composable
internal fun LayoutEditor(options: AppOptions, frame: FrameSize, save: (AppOptions) -> Unit, close: () -> Unit) {
    val style = options.touch
    val portrait = rememberSaveable(saver = LayoutHistory.saver) { LayoutHistory(style.customPortrait) }
    val landscape = rememberSaveable(saver = LayoutHistory.saver) { LayoutHistory(style.customLandscape) }
    var snap by rememberSaveable { mutableStateOf(style.snap) }
    // Scaling belongs to both orientations. Keep it in the draft until Apply.
    var integer by rememberSaveable { mutableStateOf(options.integerScale) }
    var testing by rememberSaveable { mutableStateOf(false) }
    var discard by rememberSaveable { mutableStateOf(false) }
    fun edited() = options.copy(
        touch = style.copy(customPortrait = portrait.record, customLandscape = landscape.record, snap = snap),
        integerScale = integer,
    )
    fun back() {
        when {
            testing -> testing = false
            edited() != options -> discard = true
            else -> close()
        }
    }
    VibeEmuATheme(darkTheme = true) {
        EditorWindow(::back, if (testing) Shell else Bezel, options.immersive) {
            if (testing) TestLayout(edited(), frame) { testing = false }
            else BoxWithConstraints(Modifier.fillMaxSize()) {
                val canvas = remember(maxWidth, maxHeight, frame, style) {
                    LayoutCanvas(maxWidth.value, maxHeight.value, frame.aspect, style)
                }
                val edits = if (canvas.wide) landscape else portrait
                key(edits) {
                    ArrangeButtons(canvas, edits, snap, { snap = !snap }, ::back,
                        frame = frame, integer = integer, setInteger = { integer = it },
                        test = { testing = true },
                        apply = { save(edited()); close() })
                }
            }
            if (discard) Prompt("Discard layout changes?", "Both orientations will keep their saved layouts.",
                "Discard", { discard = false }, destructive = true, cancelLabel = "Keep editing", onConfirm = close)
        }
    }
}

/** The library preview uses the bundled sample, a dual-mode cartridge with an
 * SGB border. During play we use the actual renderer's dimensions instead. */
internal fun AppOptions.sampleFrame(): FrameSize {
    if (!showSgbBorder) return FrameSize.LCD
    return when (emulationMode) {
        EmulationMode.ForceSgb, EmulationMode.ForceSgb2, EmulationMode.CgbSgb,
        EmulationMode.CgbInitialBorder, EmulationMode.AutoPreferSgb -> FrameSize.BORDERED
        else -> FrameSize.LCD
    }
}

/** Fit the LCD in physical player pixels before shrinking the editor's preview.
 * Doing this in the miniature's coordinates can lose a whole scale step. */
internal class LayoutLcd(val frame: FrameSize, val width: Int, val height: Int, val integer: Boolean) {
    val content = frame.fit(width, height, integer)
    val multiple = minOf(width / frame.width, height / frame.height)
    val scaleLabel = if (!integer) null else if (multiple == 0) "Fit" else "${multiple}×"
}

@Composable
internal fun LayoutImage(modifier: Modifier, lcd: LayoutLcd) {
    val sample = ImageBitmap.imageResource(R.drawable.cloudrise)
    Canvas(modifier.background(Color.Black)) {
        if (lcd.width == 0 || lcd.height == 0) return@Canvas
        val (x, y, w, h) = lcd.content
        val sx = size.width / lcd.width
        val sy = size.height / lcd.height
        // Leave room around the sample for the Super Game Boy border.
        val dw = w * sx * sample.width / lcd.frame.width
        val dh = h * sy * sample.height / lcd.frame.height
        if (lcd.frame.width > sample.width) {
            drawRect(Bezel, Offset(x * sx, y * sy), Size(w * sx, h * sy))
        }
        drawImage(sample,
            dstOffset = IntOffset(((x + w * .5f) * sx - dw * .5f).roundToInt(),
                ((y + h * .5f) * sy - dh * .5f).roundToInt()),
            dstSize = IntSize(dw.roundToInt(), dh.roundToInt()), filterQuality = FilterQuality.None)
    }
}

@Composable
private fun TestLayout(draft: AppOptions, frame: FrameSize, done: () -> Unit) {
    val touch = remember { TouchInput() }
    var boost by remember { mutableStateOf(false) }
    var sound by rememberSaveable { mutableStateOf(draft.soundEnabled) }
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    // Use a local input session and sample image. A quick key here must
    // never reach the open game's save slots.
    PlayerLayout("Test layout", frame, touch, draft.touch, true, true, done, boost, { boost = it }, null,
        soundEnabled = sound,
        onShortcut = { key ->
            if (key == Control.Mute) sound = !sound else scope.launch {
                snackbar.currentSnackbarData?.dismiss()
                snackbar.showSnackbar(key.label, duration = SnackbarDuration.Short)
            }
        }) {
        BoxWithConstraints(it, contentAlignment = Alignment.Center) {
            LayoutImage(Modifier.fillMaxSize(),
                LayoutLcd(frame, constraints.maxWidth, constraints.maxHeight, draft.integerScale))
            Button(done, Modifier.align(Alignment.BottomCenter).padding(6.dp)) { Text("Done testing") }
            SnackbarHost(snackbar, Modifier.align(Alignment.TopCenter))
        }
    }
}

@Composable
internal fun ArrangeButtons(
    canvas: LayoutCanvas, edits: LayoutHistory, snap: Boolean, toggleSnap: () -> Unit,
    cancel: () -> Unit, test: () -> Unit, apply: () -> Unit,
    integer: Boolean, setInteger: (Boolean) -> Unit, frame: FrameSize = FrameSize.LCD,
) {
    val scene = remember(canvas, edits.record) { canvas.resolve(edits.record) }
    val lcd = with(LocalDensity.current) {
        LayoutLcd(frame, scene.game.width.dp.roundToPx(), scene.game.height.dp.roundToPx(), integer)
    }
    val selection = edits.selection(scene.layout)
    val primary = selection.first()
    var add by rememberSaveable { mutableStateOf(false) }
    var noRoom by rememberSaveable { mutableStateOf<String?>(null) }
    val available = scene.layout.available()
    val addable = available.filter { it.duplicate == null }
    fun insert(key: Control) {
        add = false
        val next = canvas.add(scene, key)
        if (next != null) edits.commit(next, setOf(key))
        else noRoom = key.label
    }
    val compact = canvas.width < 340f
    val tiny = canvas.width < 288f
    val inspector: @Composable (Modifier) -> Unit = { modifier ->
        LayoutInspector(canvas, edits, scene, selection, primary, modifier,
            lcd = lcd, setInteger = setInteger,
            snap = snap, snapInMenu = compact, toggleSnap = toggleSnap, redoInMenu = tiny,
            duplicate = available.firstOrNull { it.duplicate == primary && selection.size == 1 },
            insert = ::insert)
    }
    Column(Modifier.fillMaxSize()) {
        Surface(color = Shell) {
            Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = if (compact) 0.dp else 2.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceEvenly) {
                ToolButton(Icons.Default.Close, "Cancel", cancel)
                if (canvas.width >= 580f && LocalDensity.current.fontScale <= 1.55f) {
                    Text(if (canvas.wide) "Landscape" else "Portrait", Modifier.weight(1f).padding(start = 8.dp),
                        style = MaterialTheme.typography.titleMedium, maxLines = 1)
                }
                ToolButton(PlayerIcons.Undo, "Undo", edits::undo, enabled = edits.canUndo)
                if (!tiny) ToolButton(PlayerIcons.Redo, "Redo", edits::redo, enabled = edits.canRedo)
                if (!compact) ToggleTool(PlayerIcons.Snap, "Snap to grid", snap, toggleSnap)
                ToolButton(Icons.Default.Add, "Add button", { add = true }, enabled = addable.isNotEmpty())
                ToolButton(Icons.Default.PlayArrow, "Test layout", test)
                IconHint("Apply") {
                    IconButton(apply, Modifier.size(48.dp)) {
                        Surface(shape = itemShape, color = Sky, modifier = Modifier.size(38.dp)) {
                            Icon(Icons.Default.Check, "Apply", Modifier.padding(7.dp), tint = Ink)
                        }
                    }
                }
            }
        }
        if (canvas.wide) {
            Row(Modifier.fillMaxSize()) {
                LayoutStage(canvas, scene, edits, snap, lcd, Modifier.weight(1f).fillMaxHeight())
                inspector(Modifier.width((canvas.width * .34f).coerceIn(182f, 310f).dp).fillMaxHeight())
            }
        } else {
            LayoutStage(canvas, scene, edits, snap, lcd, Modifier.weight(1f).fillMaxWidth())
            inspector(Modifier.fillMaxWidth().heightIn(max = (canvas.height * .43f).dp))
        }
    }
    if (add) AddButtonDialog(addable, { add = false }, ::insert)
    noRoom?.let {
        AlertDialog(onDismissRequest = { noRoom = null }, title = { Text("No room for $it") },
            text = { Text("Move or shrink a control, or allow buttons over the game screen.") },
            confirmButton = { TextButton({ noRoom = null }) { Text("OK") } })
    }
}

@Composable
internal fun ToggleTool(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, checked: Boolean,
                        toggle: () -> Unit) {
    IconHint(label) {
        IconToggleButton(checked, { toggle() }, Modifier.size(48.dp).semantics {
            stateDescription = if (checked) "On" else "Off"
        }) {
            Surface(shape = itemShape, color = if (checked) MaterialTheme.colorScheme.primaryContainer else Shell,
                modifier = Modifier.size(38.dp)) {
                Icon(icon, label, Modifier.padding(7.dp), tint = if (checked) Sky else Paper)
            }
        }
    }
}
