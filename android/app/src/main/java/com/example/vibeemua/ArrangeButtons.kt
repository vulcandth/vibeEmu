package com.example.vibeemua

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.imageResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import com.example.vibeemua.ui.theme.*
import kotlinx.coroutines.launch

@Composable
internal fun LayoutEditor(style: TouchStyle, frame: FrameSize, immersive: Boolean,
                          save: (TouchStyle) -> Unit, close: () -> Unit) {
    val portrait = rememberSaveable(saver = LayoutHistory.saver) { LayoutHistory(style.customPortrait) }
    val landscape = rememberSaveable(saver = LayoutHistory.saver) { LayoutHistory(style.customLandscape) }
    var snap by rememberSaveable { mutableStateOf(style.snap) }
    var testing by rememberSaveable { mutableStateOf(false) }
    var discard by rememberSaveable { mutableStateOf(false) }
    fun edited() = style.copy(customPortrait = portrait.record, customLandscape = landscape.record, snap = snap)
    fun back() {
        when {
            testing -> testing = false
            edited() != style -> discard = true
            else -> close()
        }
    }
    VibeEmuATheme(darkTheme = true) {
        EditorWindow(::back, if (testing) Shell else Bezel, immersive) {
            if (testing) TestLayout(edited(), frame) { testing = false }
            else BoxWithConstraints(Modifier.fillMaxSize()) {
                val canvas = remember(maxWidth, maxHeight, frame, style) {
                    LayoutCanvas(maxWidth.value, maxHeight.value, frame.aspect, style)
                }
                val edits = if (canvas.wide) landscape else portrait
                key(edits) {
                    ArrangeButtons(canvas, edits, snap, { snap = !snap }, ::back,
                        test = { testing = true },
                        apply = { save(edited()); close() })
                }
            }
            if (discard) Prompt("Discard layout changes?", "Both orientations will keep their saved layouts.",
                "Discard", { discard = false }, destructive = true, cancelLabel = "Keep editing", onConfirm = close)
        }
    }
}

@Composable
internal fun LayoutImage(modifier: Modifier) {
    Image(ImageBitmap.imageResource(R.drawable.cloudrise), null, modifier, filterQuality = FilterQuality.None)
}

@Composable
private fun TestLayout(style: TouchStyle, frame: FrameSize, done: () -> Unit) {
    val touch = remember { TouchInput() }
    var boost by remember { mutableStateOf(false) }
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    // Use a local input session and sample image. A quick key here must
    // never reach the open game's save slots.
    PlayerLayout("Test layout", frame, touch, style, true, true, done, boost, { boost = it }, null,
        onQuick = { key ->
            scope.launch {
                snackbar.currentSnackbarData?.dismiss()
                snackbar.showSnackbar(key.label, duration = SnackbarDuration.Short)
            }
        }) {
        Box(it, contentAlignment = Alignment.Center) {
            LayoutImage(Modifier.fillMaxSize())
            Button(done, Modifier.align(Alignment.BottomCenter).padding(6.dp)) { Text("Done testing") }
            SnackbarHost(snackbar, Modifier.align(Alignment.TopCenter))
        }
    }
}

@Composable
internal fun ArrangeButtons(
    canvas: LayoutCanvas, edits: LayoutHistory, snap: Boolean, toggleSnap: () -> Unit,
    cancel: () -> Unit, test: () -> Unit, apply: () -> Unit,
) {
    val scene = remember(canvas, edits.record) { canvas.resolve(edits.record) }
    val selection = edits.selection(scene.layout)
    val primary = selection.first()
    var add by rememberSaveable { mutableStateOf(false) }
    var noRoom by rememberSaveable { mutableStateOf<String?>(null) }
    val compact = canvas.width < 340f
    val tiny = canvas.width < 288f
    val inspector: @Composable (Modifier) -> Unit = { modifier ->
        LayoutInspector(canvas, edits, scene, selection, primary, modifier,
            snap = snap, snapInMenu = compact, toggleSnap = toggleSnap, redoInMenu = tiny)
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
                ToolButton(Icons.Default.Add, "Add button", { add = true }, enabled = scene.layout.available().isNotEmpty())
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
                LayoutStage(canvas, scene, edits, snap, Modifier.weight(1f).fillMaxHeight())
                inspector(Modifier.width((canvas.width * .34f).coerceIn(182f, 310f).dp).fillMaxHeight())
            }
        } else {
            LayoutStage(canvas, scene, edits, snap, Modifier.weight(1f).fillMaxWidth())
            inspector(Modifier.fillMaxWidth().height(minOf(158f, canvas.height * .43f).dp))
        }
    }
    if (add) AddButtonDialog(scene.layout.available(), { add = false }) { key ->
        add = false
        val next = canvas.add(scene, key)
        if (next != null) edits.commit(next, setOf(key))
        else noRoom = key.label
    }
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
