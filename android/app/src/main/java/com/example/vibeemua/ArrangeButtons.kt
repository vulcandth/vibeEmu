package com.example.vibeemua

import android.os.Bundle
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.Saver
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import com.example.vibeemua.ui.theme.*

/** Save the two drafts across rotation without writing the player's settings. */
internal val buttonLayoutSaver = Saver<ButtonLayout, Bundle>(
    // An empty bundle means Reset layout was pressed. A null saved value
    // would restore the old preference when the phone rotates.
    save = { layout ->
        Bundle().apply {
            layout.forEach { (group, pos) ->
                putFloatArray(group.storageKey, floatArrayOf(pos.x, pos.y, pos.percent.toFloat()))
            }
        }
    },
    restore = { saved ->
        buildMap {
            for (group in TouchGroup.entries) {
                val pos = saved.getFloatArray(group.storageKey)?.takeIf { it.size == 3 } ?: continue
                put(group, ButtonPosition(pos[0], pos[1], pos[2].toInt()))
            }
        }
    },
)

/** Use the LCD area for the editor so all controls stay at playing size. */
@Composable
internal fun ArrangeButtons(
    style: TouchStyle,
    frame: FrameSize,
    selected: TouchGroup,
    select: (TouchGroup) -> Unit,
    edit: (wide: Boolean, layout: ButtonLayout) -> Unit,
    test: () -> Unit,
    cancel: () -> Unit,
    apply: () -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxSize().background(Shell),
        contentAlignment = AbsoluteAlignment.TopLeft) {
        val board = remember(maxWidth, maxHeight, frame, style.size, style.height, style.mirror) {
            TouchBoard(maxWidth.value, maxHeight.value, frame.aspect, style)
        }
        val layout = style.layout(board.wide)
        val bounds = remember(board, layout) { board.bounds(layout) }
        fun update(next: ButtonLayout) { edit(board.wide, next) }

        Canvas(Modifier.fillMaxSize()) {
            val step = 16.dp.toPx()
            for (area in board.regions) {
                var x = area.left.dp.toPx() + step / 2
                while (x < area.right.dp.toPx()) {
                    var y = area.top.dp.toPx() + step / 2
                    while (y < area.bottom.dp.toPx()) {
                        drawCircle(Paper.copy(alpha = .14f), .85.dp.toPx(), Offset(x, y))
                        y += step
                    }
                    x += step
                }
            }
        }

        for ((group, box) in bounds) {
            MoveTarget(group, box, style, group == selected, { select(group) }) { point ->
                update(board.place(layout, bounds, group, point))
            }
        }
        VibeEmuATheme(darkTheme = true) {
            Box(Modifier.atBounds(board.game).background(Bezel, RoundedCornerShape(12.dp)),
                contentAlignment = Alignment.Center) {
                val range = board.sizes(selected, bounds)
                val percent = (layout[selected]?.percent ?: 100).coerceIn(range)
                ArrangementPanel(
                    wide = board.wide,
                    group = selected,
                    range = range,
                    percent = percent,
                    resize = { value ->
                        update(board.place(layout, bounds, selected, bounds.getValue(selected).center, value))
                    },
                    nearButtons = { update(board.nearActions(layout, bounds)) },
                    resetButton = if (selected in layout) ({ update(layout - selected) }) else null,
                    resetLayout = if (layout.isEmpty()) null else ({ update(emptyMap()) }),
                    test = test,
                    cancel = cancel,
                    apply = apply,
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ArrangementPanel(
    wide: Boolean,
    group: TouchGroup,
    range: IntRange,
    percent: Int,
    resize: (Int) -> Unit,
    nearButtons: () -> Unit,
    resetButton: (() -> Unit)?,
    resetLayout: (() -> Unit)?,
    test: () -> Unit,
    cancel: () -> Unit,
    apply: () -> Unit,
) {
    val orientation = if (wide) "Landscape" else "Portrait"
    Column(Modifier.widthIn(max = 420.dp).fillMaxWidth()
        .verticalScroll(rememberScrollState()).padding(horizontal = 6.dp, vertical = 4.dp)) {
        FlowRow(Modifier.fillMaxWidth().padding(start = 10.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(orientation, Modifier.align(Alignment.CenterVertically),
                style = MaterialTheme.typography.titleMedium, color = Paper)
            TextButton(test) { Text("Test layout") }
        }
        Text("Drag a control to move it.", Modifier.padding(horizontal = 10.dp),
            style = MaterialTheme.typography.bodyMedium, color = Paper.copy(alpha = .8f))
        Surface(Modifier.padding(vertical = 8.dp), shape = itemShape, color = Shell) {
            Column {
                key(group) {
                    if (range.first < range.last) {
                        RangeRow(group.label, percent, range, preview = resize, change = resize)
                    } else {
                        ItemRow(group.label, detail = "$percent%")
                    }
                }
                FlowRow(Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                    horizontalArrangement = Arrangement.SpaceBetween) {
                    if (group == TouchGroup.FastForward) TextButton(nearButtons) { Text("Near A/B") }
                    TextButton({ resetButton?.invoke() }, enabled = resetButton != null) { Text("Reset button") }
                }
            }
        }
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            TextButton({ resetLayout?.invoke() }, enabled = resetLayout != null) { Text("Reset layout") }
            TextButton(cancel) { Text("Cancel") }
            Button(apply, shape = itemShape) { Text("Apply") }
        }
    }
}

@Composable
private fun MoveTarget(
    group: TouchGroup,
    bounds: Rect,
    style: TouchStyle,
    chosen: Boolean,
    choose: () -> Unit,
    move: (Offset) -> Unit,
) {
    // Do not restart the gesture when a snap or a size limit moves the target
    // under the pointer. Accumulate travel from the original center instead.
    val origin by rememberUpdatedState(bounds.center)
    val relocate by rememberUpdatedState(move)
    val nudges = remember {
        mapOf(
            Key.DirectionLeft to ("left" to Offset(-12f, 0f)),
            Key.DirectionRight to ("right" to Offset(12f, 0f)),
            Key.DirectionUp to ("up" to Offset(0f, -12f)),
            Key.DirectionDown to ("down" to Offset(0f, 12f)),
        )
    }
    fun nudge(delta: Offset) {
        choose()
        // One downward step must clear the toolbar's 52 dp snap area.
        val fromBar = group == TouchGroup.FastForward && origin.y < 52f && delta.y > 0f
        move(origin + if (fromBar) Offset(0f, 52f) else delta)
    }
    val edge = if (chosen) Sky else Paper.copy(alpha = .48f)
    Box(Modifier.atBounds(bounds)
        .drawWithContent {
            drawContent()
            val stroke = if (chosen) 2.dp.toPx() else 1.dp.toPx()
            val dots = if (chosen) null else PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))
            drawRoundRect(edge, cornerRadius = CornerRadius(10.dp.toPx()),
                style = Stroke(stroke, pathEffect = dots))
        }
        .pointerInput(group) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                choose()
                val start = origin
                var distance = Offset.Zero
                var moving = false
                drag(down.id) { change ->
                    distance += change.positionChange()
                    if (!moving && distance.getDistance() > viewConfiguration.touchSlop) moving = true
                    if (moving) relocate(start + distance / density)
                    change.consume()
                }
            }
        }
        .onKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
            if (event.key == Key.Enter || event.key == Key.DirectionCenter || event.key == Key.Spacebar) {
                choose()
                return@onKeyEvent true
            }
            // Plain arrows still navigate to Test, Apply or another control.
            if (!event.isShiftPressed) return@onKeyEvent false
            nudge(nudges[event.key]?.second ?: return@onKeyEvent false)
            true
        }
        .focusable()
        .clearAndSetSemantics {
            testTag = "move-${group.name}"
            role = Role.Button
            contentDescription = group.label
            selected = chosen
            onClick("Select") { choose(); true }
            customActions = nudges.values.map { (label, delta) ->
                CustomAccessibilityAction("Move $label") { nudge(delta); true }
            }
        }, contentAlignment = Alignment.Center) {
        val pad = group.kind
        if (pad == null) SpeedGlyph(false)
        else TouchPad(pad, style, 0, {}, Modifier.fillMaxSize(), enabled = false)
    }
}
