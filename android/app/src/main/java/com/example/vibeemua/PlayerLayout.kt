package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.example.vibeemua.ui.theme.*

/** Shared by live play and the interactive layout editor. Keep the input
 * mask for each group independent for multi-touch across different pads. */
@Stable
internal class TouchInput {
    var directions by mutableIntStateOf(0)
    var buttons by mutableIntStateOf(0)
    var menu by mutableIntStateOf(0)
    val mask: Int get() = directions or buttons or menu
    fun release() { directions = 0; buttons = 0; menu = 0 }
}

internal fun Modifier.atBounds(box: Rect) =
    absoluteOffset(box.left.dp, box.top.dp).size(box.width.dp, box.height.dp)

@Composable
private fun TouchInput.Pad(
    kind: PadKind,
    style: TouchStyle,
    modifier: Modifier,
    pair: ActionPair,
    enabled: Boolean = true,
    showZones: Boolean = false,
) {
    val mask = when (kind) {
        PadKind.Cross -> directions
        PadKind.Face -> buttons
        PadKind.Menu -> menu
    }
    TouchPad(kind, style, mask, { pressed ->
        when (kind) {
            PadKind.Cross -> directions = pressed
            PadKind.Face -> buttons = pressed
            PadKind.Menu -> menu = pressed
        }
    }, modifier, enabled, showZones, pair)
}

@Composable
internal fun TouchInput.Buttons(
    buttons: ButtonPlacement,
    style: TouchStyle,
    enabled: Boolean,
    boost: Boolean,
    onBoost: (Boolean) -> Unit,
    showZones: Boolean = false,
) {
    for ((group, box) in buttons.boxes) {
        val at = Modifier.atBounds(box)
        val kind = group.kind
        if (kind != null) Pad(kind, style, at, buttons.pair, enabled, showZones)
        else SpeedButton(boost, onBoost, at.alpha(style.opacity / 100f))
    }
}

@Composable
internal fun PlayerLayout(
    name: String,
    frame: FrameSize,
    touch: TouchInput,
    style: TouchStyle,
    showTouch: Boolean,
    enabled: Boolean,
    onPause: () -> Unit,
    boost: Boolean,
    onBoost: (Boolean) -> Unit,
    speed: Int?,
    modifier: Modifier = Modifier,
    unlock: AchievementUnlock? = null,
    screen: @Composable (Modifier) -> Unit,
) {
    BoxWithConstraints(modifier.fillMaxSize().background(Shell), contentAlignment = AbsoluteAlignment.TopLeft) {
        val width = maxWidth
        val height = maxHeight
        if (showTouch) {
            val board = remember(width, height, frame, style) {
                TouchBoard(width.value, height.value, frame.aspect, style)
            }
            val positions = style.layout(board.wide)
            val buttons = remember(board, positions) { board.controls(positions) }
            val boostInBar = TouchGroup.FastForward !in buttons.boxes
            Box(Modifier.fillMaxSize().testTag(if (board.wide) "landscape-layout" else "portrait-layout"),
                contentAlignment = AbsoluteAlignment.TopLeft) {
                if (board.wide) {
                    val area = board.game.left.dp
                    PauseButton(onPause, Modifier.absoluteOffset((area - 48.dp) / 2, 0.dp))
                    val rail = Modifier.width(area).align(AbsoluteAlignment.BottomLeft)
                    if (unlock != null) UnlockBanner(unlock, rail.padding(4.dp))
                    else if (speed != null) SpeedLabel(speed, rail.padding(bottom = 16.dp))
                } else {
                    PlayBar(name, onPause, boost, onBoost, speed, unlock, boostInBar)
                    Box(Modifier.atBounds(board.game.inflate(7f)).background(Bezel, RoundedCornerShape(11.dp)))
                    if (board.speaker && positions.isEmpty()) {
                        Speaker(Modifier.align(Alignment.BottomEnd).padding(end = 22.dp, bottom = 16.dp))
                    }
                }
                screen(Modifier.atBounds(board.game).testTag(if (board.wide) "landscape-game" else "portrait-game"))
                touch.Buttons(buttons, style, enabled, boost, onBoost)
            }
        } else {
            val wide = widePlayer(width.value, height.value)
            // Use the LCD's side margins only if each fits a 48 dp target with
            // 4 dp of padding on both sides. Split windows can be almost square.
            val toolsAtSides = wide && width - height * frame.aspect >= 112.dp
            val space = if (toolsAtSides) height else (height - 52.dp).coerceAtLeast(1.dp)
            val w = minOf(width, space * frame.aspect)
            val h = w / frame.aspect
            screen(Modifier.absoluteOffset((width - w) / 2, height - space + (space - h) / 2)
                .size(w, h).testTag("controller-game"))
            if (toolsAtSides) {
                PauseButton(onPause, Modifier.align(Alignment.TopStart).padding(4.dp))
                SpeedButton(boost, onBoost, Modifier.align(Alignment.TopEnd).padding(4.dp))
                val rail = Modifier.width((width - w) / 2).align(Alignment.BottomStart)
                if (unlock != null) UnlockBanner(unlock, rail.padding(4.dp))
                else if (speed != null) SpeedLabel(speed, rail.padding(horizontal = 3.dp, vertical = 10.dp))
            } else PlayBar(name, onPause, boost, onBoost, speed, unlock)
        }
    }
}

@Composable
private fun PlayBar(name: String, pause: () -> Unit, boost: Boolean, change: (Boolean) -> Unit, speed: Int?,
                    unlock: AchievementUnlock?, boostInBar: Boolean = true) {
    Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (unlock != null) {
            UnlockBanner(unlock, Modifier.weight(1f))
        } else {
            Box(Modifier.padding(horizontal = 8.dp).size(7.dp).background(if (boost) Sunset else Sky, CircleShape))
            Text(name, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis, color = Paper,
                style = MaterialTheme.typography.titleSmall)
            if (speed != null) SpeedLabel(speed)
        }
        if (boostInBar) SpeedButton(boost, change)
        PauseButton(pause)
    }
}

@Composable
private fun SpeedLabel(speed: Int, modifier: Modifier = Modifier) {
    Text(if (speed > 0) "$speed%" else "…", modifier, color = Sky,
        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelMedium)
}

@Composable
private fun PauseButton(onPause: () -> Unit, modifier: Modifier = Modifier) {
    IconButton(onPause, modifier.size(48.dp).semantics { contentDescription = "Menu" }) {
        Canvas(Modifier.size(34.dp)) {
            drawCircle(Color(0xFF2B3852))
            val unit = size.width / 34
            for (x in listOf(11.5f, 19f)) {
                drawRoundRect(Paper, Offset(x * unit, 10 * unit), Size(3.5f * unit, 14 * unit), CornerRadius(unit))
            }
        }
    }
}

@Composable
private fun SpeedButton(active: Boolean, change: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    val current by rememberUpdatedState(active)
    val update by rememberUpdatedState(change)
    Box(modifier.size(48.dp).clip(CircleShape).semantics {
        role = Role.Switch
        contentDescription = "Fast-forward"
        stateDescription = if (active) "On" else "Off"
        onClick { change(!active); true }
    }.onKeyEvent { event ->
        if (event.key !in listOf(Key.Enter, Key.DirectionCenter, Key.Spacebar)) false else {
            if (event.type == KeyEventType.KeyUp) change(!active)
            true
        }
    }.focusable().pointerInput(Unit) {
        awaitEachGesture {
            val down = awaitFirstDown()
            down.consume()
            val wasActive = current
            update(true)
            var next = wasActive
            try {
                // A slow frame can delay dispatch. Measure the actual gesture
                // so a tap still toggles and a hold only boosts until release.
                val up = waitForUpOrCancellation()
                if (up != null) {
                    up.consume()
                    if (up.uptimeMillis - down.uptimeMillis < 250L) next = !wasActive
                }
            } finally { update(next) }
        }
    }, contentAlignment = Alignment.Center) {
        SpeedGlyph(active)
    }
}

@Composable
internal fun SpeedGlyph(active: Boolean) {
    Canvas(Modifier.fillMaxSize(34f / 48f)) {
        drawCircle(if (active) Sky else Color(0xFF2B3852))
        val u = size.width / 34
        for (x in listOf(8f, 17f)) drawPath(Path().apply {
            moveTo(x * u, 10.5f * u)
            lineTo((x + 9) * u, 17 * u)
            lineTo(x * u, 23.5f * u)
            close()
        }, if (active) Bezel else Paper)
    }
}

@Composable
private fun Speaker(modifier: Modifier) {
    Canvas(modifier.size(62.dp, 30.dp)) {
        repeat(5) {
            val x = (it + .8f) * size.width / 5.5f
            drawLine(Bezel, Offset(x, size.height * .14f), Offset(x - size.width * .11f, size.height * .86f),
                4.dp.toPx(), StrokeCap.Round)
        }
    }
}
