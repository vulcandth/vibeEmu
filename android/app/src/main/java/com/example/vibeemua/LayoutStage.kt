package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import com.example.vibeemua.ui.theme.*

@Composable
internal fun LayoutStage(canvas: LayoutCanvas, scene: LayoutScene, edits: LayoutHistory, snap: Boolean,
                         modifier: Modifier) {
    BoxWithConstraints(modifier.padding(8.dp), contentAlignment = Alignment.Center) {
        val zoom = minOf(maxWidth.value / canvas.width, maxHeight.value / canvas.height)
        if (zoom <= 0f) return@BoxWithConstraints
        fun Rect.scaled() = Rect(topLeft * zoom, size * zoom)
        val selection = edits.selection(scene.layout)
        val shell = RoundedCornerShape(9.dp)
        Box(Modifier.size((canvas.width * zoom).dp, (canvas.height * zoom).dp).background(Shell, shell)
            .border(1.dp, Paper.copy(alpha = .22f), shell).testTag("layout-stage"),
            contentAlignment = AbsoluteAlignment.TopLeft) {
            val game = scene.game.scaled()
            if (!canvas.wide) {
                Box(Modifier.atBounds(game.inflate(7f * zoom)).background(Bezel, RoundedCornerShape(7.dp)))
            }
            LayoutImage(Modifier.atBounds(game))
            Canvas(Modifier.atBounds(canvas.menu.scaled())) {
                val u = size.minDimension / 48
                drawCircle(Paper.copy(alpha = .10f), 17 * u)
                for (x in listOf(19f, 26f)) {
                    drawRoundRect(Paper.copy(alpha = .65f), Offset(x * u, 17 * u), Size(3 * u, 14 * u), CornerRadius(u))
                }
            }
            if (snap) Canvas(Modifier.fillMaxSize()) {
                val step = GRID_DP.dp.toPx() * zoom
                val dot = .95.dp.toPx()
                var x = step
                while (x < size.width) {
                    var y = step
                    while (y < size.height) {
                        drawCircle(Paper.copy(alpha = .42f), dot, Offset(x, y))
                        y += step
                    }
                    x += step
                }
            }
            for (control in Control.entries) {
                val box = scene.boxes[control] ?: continue
                key(control) {
                    MoveTarget(canvas, scene, edits, control, box.scaled(), zoom, snap, control in selection)
                }
            }
        }
    }
}

private val nudges = mapOf(
    Key.DirectionLeft to ("left" to Offset(-1f, 0f)),
    Key.DirectionRight to ("right" to Offset(1f, 0f)),
    Key.DirectionUp to ("up" to Offset(0f, -1f)),
    Key.DirectionDown to ("down" to Offset(0f, 1f)),
)

@Composable
private fun MoveTarget(
    canvas: LayoutCanvas, scene: LayoutScene, edits: LayoutHistory, control: Control,
    bounds: Rect, zoom: Float, snap: Boolean, chosen: Boolean,
) {
    val current by rememberUpdatedState(scene)
    val grid by rememberUpdatedState(snap)
    val square = control.menu || control == Control.Screen
    fun choose() { edits.select(current.layout, control, toggle = true) }
    fun nudge(delta: Offset) {
        val selected = edits.select(scene.layout, control)
        val origin = scene.boxes.getValue(control).center
        val step = when {
            control == Control.FastForward && canvas.isDocked(scene) && delta.y > 0f -> 52f
            snap -> GRID_DP
            else -> 1f
        }
        val next = canvas.move(scene, selected, control, origin + delta * step, snap)
        if (next != scene.layout) edits.commit(next, selected)
    }
    Box(Modifier.atBounds(bounds)
        .drawWithContent {
            drawContent()
            val color = if (chosen) Sky else Paper.copy(alpha = .46f)
            val stroke = if (chosen) 2.dp.toPx() else 1.dp.toPx()
            val dots = if (chosen) null else PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))
            val outline = Stroke(stroke, pathEffect = dots)
            if (square) drawRoundRect(color, cornerRadius = CornerRadius(if (control.menu) 9.dp.toPx() else 1f),
                style = outline)
            else drawCircle(color, (size.minDimension - stroke).coerceAtLeast(0f) / 2, style = outline)
        }
        .pointerInput(canvas, control, zoom, edits) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                val start = current
                val origin = start.boxes.getValue(control).center
                var travel = Offset.Zero
                var selected = emptySet<Control>()
                try {
                    val ended = drag(down.id) { change ->
                        travel += change.positionChange()
                        if (selected.isEmpty() && travel.getDistance() > viewConfiguration.touchSlop)
                            selected = edits.select(start.layout, control)
                        if (selected.isNotEmpty()) {
                            val point = origin + travel / (density * zoom)
                            val next = canvas.move(start, selected, control, point, grid)
                            if (next != start.layout || edits.record != null) edits.preview(next, selected)
                        }
                        change.consume()
                    }
                    if (ended && selected.isEmpty()) choose()
                } finally { edits.finish() }
            }
        }
        .onKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
            if (event.key == Key.Enter || event.key == Key.DirectionCenter || event.key == Key.Spacebar) {
                choose()
                return@onKeyEvent true
            }
            if (!event.isShiftPressed) return@onKeyEvent false
            nudge(nudges[event.key]?.second ?: return@onKeyEvent false)
            true
        }
        .focusable()
        .clearAndSetSemantics {
            testTag = "move-${control.name}"
            role = Role.Button
            contentDescription = control.label
            selected = chosen
            onClick("Select") { choose(); true }
            customActions = nudges.values.map { (label, delta) ->
                CustomAccessibilityAction("Move $label") { nudge(delta); true }
            }
        }) {
        if (control != Control.Screen) {
            val opacity = scene.layout.parts.getValue(control).opacity
            ControlArt(control, false, Modifier.fillMaxSize().alpha(opacity / 100f))
        }
    }
}
