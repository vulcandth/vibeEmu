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

/** Live play and the editor place and read the same three control groups.
 * Handedness is a physical preference, independent of text direction. */
@Composable
internal fun BoxScope.PlayerButtons(
    touch: TouchInput,
    style: TouchStyle,
    enabled: Boolean,
    size: Dp,
    top: Dp,
    margin: Dp,
    modifier: Modifier,
    showZones: Boolean = false,
) {
    @Composable fun pad(left: Boolean) {
        val cross = left != style.mirror
        val edge = if (left) AbsoluteAlignment.TopLeft else AbsoluteAlignment.TopRight
        TouchPad(
            if (cross) PadKind.Cross else PadKind.Face, style,
            if (cross) touch.directions else touch.buttons,
            { if (cross) touch.directions = it else touch.buttons = it },
            Modifier.align(edge).absoluteOffset(if (left) margin else -margin, top).size(size), enabled, showZones,
        )
    }
    pad(true)
    pad(false)
    TouchPad(PadKind.Menu, style, touch.menu, { touch.menu = it },
        modifier.align(AbsoluteAlignment.TopLeft), enabled)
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
        val wide = width > height && width >= 360.dp
        val scale = style.size / 100f
        val position = style.height / 100f

        if (wide && showTouch) {
            Box(Modifier.fillMaxSize().testTag("landscape-layout"), contentAlignment = AbsoluteAlignment.TopLeft) {
                val rail = (minOf(width * .27f, 220.dp, (height * .47f).coerceAtLeast(118.dp))
                    * scale.coerceIn(.85f, 1.12f)).coerceAtLeast(96.dp)
                val displayWidth = minOf((width - rail * 2).coerceAtLeast(0.dp), height * frame.aspect)
                val displayHeight = displayWidth / frame.aspect
                val area = (width - displayWidth) / 2
                screen(Modifier.align(Alignment.Center).size(displayWidth, displayHeight).testTag("landscape-game"))
                val available = (height - 100.dp).coerceAtLeast(28.dp)
                val size = minOf(214.dp * scale, available, (area - 10.dp).coerceAtLeast(20.dp),
                    area * (.86f * scale))
                val inset = minOf((area - size) / 2, 45.dp)
                val y = 48.dp + (available - size) * (.5f - position * .5f)
                val metaWidth = minOf(area, 202.dp)
                PlayerButtons(touch, style, enabled, size, y, inset,
                    Modifier.absoluteOffset(width - (area + metaWidth) / 2, height - 51.dp).size(metaWidth, 50.dp))
                PauseButton(onPause, Modifier.absoluteOffset((area - 48.dp) / 2, 0.dp))
                SpeedButton(boost, onBoost, Modifier.absoluteOffset(width - (area + 48.dp) / 2, 0.dp))
                if (unlock != null) {
                    UnlockBanner(unlock, Modifier.width(area).align(AbsoluteAlignment.BottomLeft).padding(4.dp))
                } else if (speed != null) SpeedLabel(speed, Modifier.width(area).align(AbsoluteAlignment.BottomLeft).padding(bottom = 16.dp))
            }
        } else if (showTouch) {
            val top = 52.dp
            val usable = (height - top).coerceAtLeast(1.dp)
            val strip = minOf(62.dp, usable * .15f)
            val maxGame = minOf((width - 24.dp).coerceAtLeast(1.dp) / frame.aspect, usable * .58f)
            val space = usable - maxGame - strip
            val padSize = minOf(222.dp * scale, width * .42f * scale, width * .466f, space * .94f)
            val slack = (space - padSize).coerceAtLeast(0.dp)
            val margin = minOf((width / 2 - padSize) / 2, 64.dp)
            val start = top + slack * .13f
            val gameWidth = maxGame * frame.aspect
            PlayBar(name, onPause, boost, onBoost, speed, unlock)
            Box(Modifier.absoluteOffset((width - gameWidth) / 2 - 7.dp, start - 7.dp)
                .size(gameWidth + 14.dp, maxGame + 14.dp).background(Bezel, RoundedCornerShape(11.dp)))
            screen(Modifier.absoluteOffset((width - gameWidth) / 2, start).size(gameWidth, maxGame)
                .testTag("portrait-game"))
            val y = start + maxGame + slack * (.43f - position * .31f)
            val metaWidth = minOf(width * .56f, 252.dp)
            val metaY = y + padSize + slack * .07f
            PlayerButtons(touch, style, enabled, padSize, y, margin,
                Modifier.absoluteOffset((width - metaWidth) / 2, metaY).size(metaWidth, strip))
            if (slack > 132.dp && width >= 300.dp) {
                Speaker(Modifier.align(Alignment.BottomEnd).padding(end = 22.dp, bottom = 16.dp))
            }
        } else {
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
                    unlock: AchievementUnlock?) {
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
        SpeedButton(boost, change)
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
        Canvas(Modifier.size(34.dp)) {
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
