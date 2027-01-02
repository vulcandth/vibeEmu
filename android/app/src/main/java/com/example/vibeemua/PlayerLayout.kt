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

internal fun Modifier.atBounds(box: Rect) =
    absoluteOffset(box.left.dp, box.top.dp).size(box.width.dp, box.height.dp)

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
    quickSave: Boolean = true,
    quickLoad: Boolean = true,
    soundEnabled: Boolean = true,
    indicator: String = "",
    hardcore: Boolean = false,
    onShortcut: (Control) -> Unit = {},
    screen: @Composable (Modifier) -> Unit,
) {
    BoxWithConstraints(modifier.fillMaxSize().background(Shell), contentAlignment = AbsoluteAlignment.TopLeft) {
        val width = maxWidth
        val height = maxHeight
        if (showTouch) {
            val canvas = remember(width, height, frame, style) {
                LayoutCanvas(width.value, height.value, frame.aspect, style)
            }
            val layout = style.custom(canvas.wide)
            val scene = remember(canvas, layout) { canvas.resolve(layout) }
            val status = remember(canvas, scene) { canvas.statusBox(scene) }
            // Rotating to a layout without the shortcut must not strand a latched boost.
            if (boost && Control.FastForward !in scene.boxes) SideEffect { onBoost(false) }
            Box(Modifier.fillMaxSize().testTag("${canvas.orientation}-layout"),
                contentAlignment = AbsoluteAlignment.TopLeft) {
                if (!canvas.wide) {
                    Box(Modifier.atBounds(scene.game.inflate(7f)).background(Bezel, RoundedCornerShape(11.dp)))
                    if (canvas.showSpeaker(layout)) {
                        Speaker(Modifier.align(Alignment.BottomEnd).padding(end = 22.dp, bottom = 16.dp))
                    }
                }
                if (status != null) {
                    Row(Modifier.atBounds(status).padding(horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        PlayStatus(indicator.ifEmpty { name }, boost, speed, unlock,
                            indicator.isNotEmpty() || (!canvas.wide && status.width >= 160f))
                    }
                }
                screen(Modifier.atBounds(scene.game).testTag("${canvas.orientation}-game"))
                touch.Buttons(scene, style, enabled, onPause, boost, onBoost, quickSave, quickLoad, soundEnabled, onShortcut,
                    allowSlow = !hardcore)
                if (status == null && unlock == null && indicator.isNotEmpty()) {
                    Indicator(indicator, Modifier.align(Alignment.TopCenter).padding(4.dp))
                }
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
                SpeedButton(boost, onBoost, Modifier.align(Alignment.TopEnd).padding(4.dp), enabled)
                val rail = Modifier.width((width - w) / 2).align(Alignment.BottomStart)
                if (unlock != null) UnlockBanner(unlock, rail.padding(4.dp))
                else if (indicator.isNotEmpty()) Indicator(indicator, rail.padding(4.dp))
                else if (speed != null) SpeedLabel(speed, rail.padding(horizontal = 3.dp, vertical = 10.dp))
            } else PlayBar(indicator.ifEmpty { name }, onPause, boost, onBoost, speed, unlock, enabled = enabled)
        }
    }
}

@Composable
private fun Indicator(message: String, modifier: Modifier) {
    Text(message, modifier.background(Shell.copy(alpha = 0.92f), RoundedCornerShape(6.dp)).padding(4.dp),
        color = Paper, style = MaterialTheme.typography.labelMedium, maxLines = 3, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun PlayBar(name: String, pause: () -> Unit, boost: Boolean, change: (Boolean) -> Unit, speed: Int?,
                    unlock: AchievementUnlock?, enabled: Boolean = true) {
    Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        PlayStatus(name, boost, speed, unlock, true)
        SpeedButton(boost, change, Modifier, enabled)
        PauseButton(pause)
    }
}

@Composable
private fun RowScope.PlayStatus(name: String, boost: Boolean, speed: Int?, unlock: AchievementUnlock?, title: Boolean) {
    if (unlock != null) {
        UnlockBanner(unlock, Modifier.weight(1f))
    } else if (title) {
        Box(Modifier.padding(horizontal = 8.dp).size(7.dp).background(if (boost) Sunset else Sky, CircleShape))
        Text(name, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis, color = Paper,
            style = MaterialTheme.typography.titleSmall)
        if (speed != null) SpeedLabel(speed)
    } else if (speed != null) SpeedLabel(speed, Modifier.fillMaxWidth())
}

@Composable
private fun SpeedLabel(speed: Int, modifier: Modifier = Modifier) {
    Text(if (speed > 0) "$speed%" else "Max", modifier, color = Sky,
        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelMedium)
}

@Composable
internal fun PauseButton(onPause: () -> Unit, modifier: Modifier = Modifier) {
    Box(modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onPause)
        .semantics { contentDescription = "Menu" }, contentAlignment = Alignment.Center) { PauseGlyph() }
}

@Composable
internal fun PauseGlyph() {
    Canvas(Modifier.fillMaxSize(34f / 48f)) {
        drawCircle(Color(0xFF2B3852))
        val unit = size.width / 34
        for (x in listOf(11.5f, 19f)) {
            drawRoundRect(Paper, Offset(x * unit, 10 * unit), Size(3.5f * unit, 14 * unit), CornerRadius(unit))
        }
    }
}

@Composable
internal fun SpeedButton(active: Boolean, change: (Boolean) -> Unit, modifier: Modifier, enabled: Boolean,
                         slowMotion: Boolean = false) {
    val current by rememberUpdatedState(active)
    val update by rememberUpdatedState(change)
    Box(modifier.size(48.dp).clip(CircleShape).semantics {
        role = Role.Switch
        contentDescription = if (slowMotion) Control.Slow.label else Control.FastForward.label
        stateDescription = if (active) "On" else "Off"
        if (enabled) onClick { change(!active); true } else disabled()
    }.onKeyEvent { event ->
        if (!enabled || event.key !in listOf(Key.Enter, Key.DirectionCenter, Key.Spacebar)) false else {
            if (event.type == KeyEventType.KeyUp) change(!active)
            true
        }
    }.focusable(enabled).pointerInput(enabled) {
        if (!enabled) return@pointerInput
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
        SpeedGlyph(active, slowMotion)
    }
}

@Composable
internal fun SpeedGlyph(active: Boolean, slowMotion: Boolean = false) {
    Canvas(Modifier.fillMaxSize(34f / 48f)) {
        drawCircle(if (active) Sky else Color(0xFF2B3852))
        val u = size.width / 34
        val ink = if (active) Bezel else Paper
        if (slowMotion) for (x in listOf(8f, 12f)) {
            drawRoundRect(ink, Offset(x * u, 10.5f * u), Size(2f * u, 13f * u), CornerRadius(u))
        }
        for (x in if (slowMotion) listOf(17f) else listOf(8f, 17f)) drawPath(Path().apply {
            moveTo(x * u, 10.5f * u)
            lineTo((x + 9) * u, 17 * u)
            lineTo(x * u, 23.5f * u)
            close()
        }, ink)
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
