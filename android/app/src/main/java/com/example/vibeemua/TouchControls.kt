package com.example.vibeemua

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.example.vibeemua.ui.theme.Bezel
import com.example.vibeemua.ui.theme.Paper
import com.example.vibeemua.ui.theme.Sky
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

data class TouchStyle(
    val size: Int = 100,
    val opacity: Int = 100,
    val height: Int = 0,
    val mirror: Boolean = false,
    val haptics: Boolean = true,
    val diagonal: Int = DEFAULT_DIAGONAL,
    val portrait: ButtonLayout = emptyMap(),
    val landscape: ButtonLayout = emptyMap(),
    val customPortrait: PadLayout? = null,
    val customLandscape: PadLayout? = null,
    val snap: Boolean = false,
)

@Composable
internal fun TouchDPad(
    style: TouchStyle,
    pressed: Int,
    onChange: (Int) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    showZones: Boolean = false,
) {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val report by rememberUpdatedState(onChange)
    val vibrate by rememberUpdatedState(style.haptics)
    val diagonal by rememberUpdatedState(style.diagonal)
    // Touch and accessibility clicks have independent lifetimes. A delayed
    // release from one must never let go of a button held by another source.
    val sources = remember(enabled) { mutableMapOf<Any, Int>() }
    fun combined(): Int {
        val bits = playableMask(sources.values.fold(0, Int::or))
        // A second finger (or a TalkBack press) must not reintroduce
        // diagonals in four-way mode. Other input devices are independent.
        return if (diagonal == 0) bits.takeLowestOneBit() else bits
    }
    fun update(source: Any, bits: Int) {
        val old = combined()
        if (bits == 0) sources.remove(source) else sources[source] = bits
        val current = combined()
        if (old == current) return
        if (vibrate && current and old.inv() != 0) {
            view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        }
        report(current)
    }

    BoxWithConstraints(modifier.testTag(if (showZones) "touch-zones" else "touch-dpad")
        .pointerInput(enabled) {
            if (!enabled) return@pointerInput
            try {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent()
                        var mask = 0
                        for (pointer in event.changes) {
                            if (pointer.pressed) {
                                val at = pointer.position
                                mask = mask or dPadHit(at.x / size.width, at.y / size.height, diagonal)
                            }
                            pointer.consume()
                        }
                        update(Unit, mask)
                    }
                }
            } finally {
                sources.clear()
                report(0)
            }
        }
    ) {
        Canvas(Modifier.fillMaxSize()) {
            drawCross(pressed)
            if (showZones) drawDiagonalZones(style.diagonal, pressed)
        }
        for (key in directions) {
            val held = pressed and key.action.mask != 0
            val width = maxWidth * .34f
            Box(Modifier.absoluteOffset(maxWidth * key.x - width / 2, maxHeight * key.y - width / 2)
                .size(width).semantics {
                    role = Role.Button
                    contentDescription = key.action.label
                    stateDescription = if (held) "Pressed" else "Released"
                    if (enabled) {
                        onClick(label = "Press ${key.action.label}") {
                            scope.launch {
                                val id = Any()
                                update(id, key.action.mask)
                                try { delay(100) } finally { update(id, 0) }
                            }
                            true
                        }
                    } else disabled()
                })
        }
    }
}

/** Shared by play and the layout editor. Labels scale with the artwork
 * even if the phone's text size differs from the display size. */
@Composable
internal fun ControlArt(key: Control, held: Boolean, modifier: Modifier = Modifier, mask: Int = 0,
                        soundEnabled: Boolean = true) {
    BoxWithConstraints(modifier, contentAlignment = Alignment.Center) {
        when {
            key == Control.DPad -> Canvas(Modifier.fillMaxSize()) { drawCross(mask) }
            key == Control.Pause -> PauseGlyph()
            key == Control.FastForward || key == Control.Slow -> SpeedGlyph(held, key == Control.Slow)
            key.quick -> RoundControlFace(held) { drawQuick(key == Control.QuickSave, held) }
            key.shortcut -> {
                RoundControlFace(held)
                val icon = when (key) {
                    Control.Mute -> if (soundEnabled) PlayerIcons.Sound else PlayerIcons.Muted
                    Control.Restart -> Icons.Default.Refresh
                    else -> PlayerIcons.Screenshot
                }
                Icon(icon, null, Modifier.fillMaxSize(.45f), tint = if (held) Bezel else Paper)
            }
            else -> {
                Canvas(Modifier.fillMaxSize()) {
                    if (key.menu) drawMenuKey(held) else drawFace(key, held)
                }
                val unit = if (key.menu) maxHeight else maxWidth / ActionPair.buttonSize.width
                val travel = if (held) unit * (if (key.menu) .04f else .018f) else 0.dp
                val textSize = with(LocalDensity.current) {
                    when {
                        key.menu -> minOf(14.dp, maxWidth * .18f, maxHeight * .31f)
                        key.turbo -> unit * .117f
                        else -> unit * .146f
                    }.toSp()
                }
                val letter = key.action!!.label
                Text(if (key.turbo) "$letter»" else letter, Modifier.absoluteOffset(y = travel - unit * .016f),
                    color = when {
                        key.menu -> Color(0xFFE9F0FF)
                        key.turbo -> Color(0xFF003442)
                        else -> Color(0xFF4B112B)
                    }, fontSize = textSize, lineHeight = textSize * 1.12f,
                    letterSpacing = 0.sp, fontWeight = FontWeight.Bold, maxLines = 1)
            }
        }
    }
}

private val recess = Color(0xFF090D19)
private val lip = Color(0xFF384159)

/** Each highlighted corner extends to the square hit area's edges. Leave
 * the square neutral center exactly as it is in [dPadHit]. */
private fun DrawScope.drawDiagonalZones(degrees: Int, pressed: Int) {
    val slope = diagonalSlope(degrees)
    val r = size.minDimension / 2
    val gap = PAD_DEAD_ZONE * size.minDimension
    val corner = Path().apply {
        moveTo(r + gap, r - gap * slope)
        lineTo(r * 2, r - r * slope)
        lineTo(r * 2, 0f)
        lineTo(r + r * slope, 0f)
        lineTo(r + gap * slope, r - gap)
        lineTo(r + gap, r - gap)
        close()
    }
    for ((turn, bits) in listOf(5, 9, 10, 6).withIndex()) {
        rotate(turn * 90f) {
            if (degrees > 0) {
                drawPath(corner, Sky.copy(alpha = if (pressed == bits) .54f else .16f))
            }
            drawPath(corner, Sky.copy(alpha = .8f), style = Stroke(1.dp.toPx()))
        }
    }
}

private fun DrawScope.drawCross(mask: Int) {
    val u = size.minDimension
    val dx = when { mask and 1 != 0 -> 1f; mask and 2 != 0 -> -1f; else -> 0f }
    val dy = when { mask and 8 != 0 -> 1f; mask and 4 != 0 -> -1f; else -> 0f }
    drawCircle(lip, .492f * u, center + Offset(0f, u * .008f))
    drawCircle(recess, .49f * u)
    drawCircle(Color(0xFF111826), .469f * u)
    // One continuous silhouette keeps the cross free of seams at its center.
    val cross = Path().apply {
        val a = .048f * u
        val b = .346f * u
        val c = u - b
        val d = u - a
        val r = .044f * u
        moveTo(b + r, a)
        lineTo(c - r, a); quadraticTo(c, a, c, a + r)
        lineTo(c, b); lineTo(d - r, b); quadraticTo(d, b, d, b + r)
        lineTo(d, c - r); quadraticTo(d, c, d - r, c)
        lineTo(c, c); lineTo(c, d - r); quadraticTo(c, d, c - r, d)
        lineTo(b + r, d); quadraticTo(b, d, b, d - r)
        lineTo(b, c); lineTo(a + r, c); quadraticTo(a, c, a, c - r)
        lineTo(a, b + r); quadraticTo(a, b, a + r, b)
        lineTo(b, b); lineTo(b, a + r); quadraticTo(b, a, b + r, a)
        close()
    }
    translate(0f, u * .025f) { drawPath(cross, Color(0xFF060912)) }
    translate(dx * u * .012f, (dy * .012f - .015f) * u) {
        drawPath(cross, Brush.linearGradient(listOf(Color(0xFF525D73), Color(0xFF2C354B))))
        drawPath(cross, Color(0xFF65728A), style = Stroke(u * .006f))
        drawCircle(Color(0xFF606A81), u * .101f, center + Offset(0f, u * .008f))
        drawCircle(Brush.verticalGradient(listOf(Color(0xFF232C40), Color(0xFF3B465C))), u * .101f)
        for ((turn, bit) in listOf(4, 1, 8, 2).withIndex()) {
            rotate(90f * turn) {
                val lit = mask and bit != 0
                val arrow = Path().apply {
                    moveTo(.5f * u, .126f * u)
                    lineTo(.565f * u, .208f * u)
                    lineTo(.435f * u, .208f * u)
                    close()
                }
                drawPath(arrow, if (lit) Color(0xFF70F4F3) else Color(0xFFC0CCDE))
            }
        }
    }
}

private fun DrawScope.drawFace(key: Control, down: Boolean) {
    val u = size.width / ActionPair.buttonSize.width
    val cap = center + Offset(0f, u * if (down) .002f else -.016f)
    val r = u * .184f
    val colors = when {
        key.turbo && down -> listOf(Color(0xFFC8FFF7), Sky)
        key.turbo -> listOf(Sky, Color(0xFF3CA8C1))
        down -> listOf(Color(0xFFFFAC9F), Color(0xFFFF7692))
        key.action == InputAction.A -> listOf(Color(0xFFFFA083), Color(0xFFFF596C))
        else -> listOf(Color(0xFFFF869E), Color(0xFFF95089))
    }
    if (key.turbo && down) drawCircle(Sky, u * .253f, style = Stroke(u * .025f))
    drawCircle(lip, u * .232f, center + Offset(0f, u * .008f))
    drawCircle(recess, u * .232f)
    drawCircle(if (key.turbo) Color(0xFF07536B) else Color(0xFF7F244D), r, center + Offset(0f, .024f * u))
    drawCircle(Brush.verticalGradient(colors, cap.y - r, cap.y + r), r, cap)
    drawCircle(Color.White.copy(alpha = if (down) .24f else .47f), r * .94f, cap, style = Stroke(u * .006f))
}

private fun DrawScope.drawMenuKey(down: Boolean) {
    val w = size.width * .86f
    val h = size.height * .63f
    val start = Offset((size.width - w) / 2, (size.height - h) / 2)
    val inset = h * .09f
    drawRoundRect(recess, start, Size(w, h), CornerRadius(h))
    val front = start + Offset(inset, inset + if (down) h * .046f else -h * .032f)
    drawRoundRect(Brush.verticalGradient(listOf(
        if (down) Color(0xFF347787) else Color(0xFF45546D), Color(0xFF263049))),
        front, Size(w - 2 * inset, h - 2 * inset), CornerRadius(h))
}

/** All round tools have a 34 dp face in a 48 dp target at 100%. */
@Composable
internal fun RoundControlFace(pressed: Boolean, glyph: DrawScope.() -> Unit = {}) {
    Canvas(Modifier.fillMaxSize(34f / 48f)) {
        drawCircle(if (pressed) Sky else Color(0xFF2B3852))
        glyph()
    }
}

private fun DrawScope.drawQuick(save: Boolean, pressed: Boolean) {
    val u = size.minDimension / 34
    val arrow = Path().apply {
        moveTo(7 * u, 20 * u)
        lineTo(7 * u, 26 * u)
        lineTo(27 * u, 26 * u)
        lineTo(27 * u, 20 * u)
        moveTo(17 * u, 6 * u)
        lineTo(17 * u, 20 * u)
        val y = if (save) 20f else 6f
        val end = if (save) 14f else 12f
        moveTo(11 * u, end * u)
        lineTo(17 * u, y * u)
        lineTo(23 * u, end * u)
    }
    drawPath(arrow, if (pressed) recess else Color.White, style = Stroke(2.3f * u))
}
