package com.example.vibeemua

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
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
)

@Composable
internal fun TouchPad(
    kind: PadKind,
    style: TouchStyle,
    pressed: Int,
    onChange: (Int) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    showZones: Boolean = false,
    pair: ActionPair = ActionPair.Default,
) {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val report by rememberUpdatedState(onChange)
    val vibrate by rememberUpdatedState(style.haptics)
    val diagonal by rememberUpdatedState(style.diagonal)
    // Touch and accessibility clicks have independent lifetimes. A delayed
    // release from one must never let go of a button held by another source.
    val sources = remember(kind, enabled) { mutableMapOf<Any, Int>() }
    fun combined(): Int {
        val bits = playableMask(sources.values.fold(0, Int::or))
        // A second finger (or a TalkBack press) must not reintroduce
        // diagonals in four-way mode. Other input devices are independent.
        return if (kind == PadKind.Cross && diagonal == 0) bits.takeLowestOneBit() else bits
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

    BoxWithConstraints(modifier.testTag(kind.tag).alpha(style.opacity / 100f)
        .pointerInput(kind, enabled, pair) {
            if (!enabled) return@pointerInput
            try {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent()
                        var mask = 0
                        for (pointer in event.changes) {
                            if (pointer.pressed) {
                                val at = pointer.position
                                mask = mask or kind.hit(at.x / size.width, at.y / size.height, diagonal, pair)
                            }
                            pointer.consume()
                        }
                        update(kind, mask)
                    }
                }
            } finally {
                sources.clear()
                report(0)
            }
        }
    ) {
        Canvas(Modifier.fillMaxSize()) {
            when (kind) {
                PadKind.Cross -> {
                    drawCross(pressed)
                    if (showZones) drawDiagonalZones(style.diagonal, pressed)
                }
                PadKind.Face -> drawButtons(pressed, pair)
                PadKind.Menu -> drawMenuKeys(pressed)
            }
        }
        val w = maxWidth
        val h = maxHeight
        val density = LocalDensity.current
        val keys = if (kind == PadKind.Face) pair.keys else kind.keys
        val unit = when (kind) {
            PadKind.Face -> w / pair.width
            PadKind.Cross -> w
            PadKind.Menu -> h
        }
        keys.forEach { key ->
            val held = pressed and key.action.mask != 0
            val menu = kind == PadKind.Menu
            val width = when (kind) {
                PadKind.Cross -> w * .34f
                PadKind.Face -> unit * .46f
                PadKind.Menu -> w * .5f
            }
            val height = if (menu) h else width
            val travel = if (held) unit * (if (menu) .04f else .018f) else 0.dp
            Box(Modifier.absoluteOffset(w * key.x - width / 2, h * key.y - height / 2)
                .size(width, height).semantics(mergeDescendants = true) {
                    role = Role.Button
                    if (kind == PadKind.Cross) contentDescription = key.action.label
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
                }, contentAlignment = Alignment.Center) {
                if (kind != PadKind.Cross) {
                    val textSize = with(density) {
                        (if (menu) minOf(14.dp, width * .18f, h * .31f) else unit * .146f).toSp()
                    }
                    Text(key.action.label, Modifier.absoluteOffset(y = travel - unit * .016f),
                        color = if (menu) Color(0xFFE9F0FF) else Color(0xFF4B112B),
                        fontSize = textSize, lineHeight = textSize * 1.12f,
                        letterSpacing = 0.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                }
            }
        }
    }
}

private val recess = Color(0xFF090D19)
private val lip = Color(0xFF384159)

/** Each highlighted corner extends to the square hit area's edges. Leave
 * the square neutral center exactly as it is in [PadKind.hit]. */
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

private fun DrawScope.drawButtons(mask: Int, pair: ActionPair) {
    val u = size.width / pair.width
    for (key in pair.keys) {
        val down = mask and key.action.mask != 0
        val at = Offset(key.x * size.width, key.y * size.height)
        val cap = at + Offset(0f, u * if (down) .002f else -.016f)
        val r = u * .184f
        val colors = when {
            down -> listOf(Color(0xFFFFAC9F), Color(0xFFFF7692))
            key.action == InputAction.A -> listOf(Color(0xFFFFA083), Color(0xFFFF596C))
            else -> listOf(Color(0xFFFF869E), Color(0xFFF95089))
        }
        drawCircle(lip, u * .232f, at + Offset(0f, u * .008f))
        drawCircle(recess, u * .232f, at)
        drawCircle(Color(0xFF7F244D), r, at + Offset(0f, .024f * u))
        drawCircle(Brush.verticalGradient(colors, cap.y - r, cap.y + r), r, cap)
        drawCircle(Color.White.copy(alpha = if (down) .24f else .47f), r * .94f, cap, style = Stroke(u * .006f))
    }
}

private fun DrawScope.drawMenuKeys(mask: Int) {
    for (key in PadKind.Menu.keys) {
        val down = mask and key.action.mask != 0
        val w = size.width * .43f
        val h = size.height * .63f
        val start = Offset(size.width * key.x - w / 2, (size.height - h) / 2)
        val inset = h * .09f
        drawRoundRect(recess, start, Size(w, h), CornerRadius(h))
        val front = start + Offset(inset, inset + if (down) h * .046f else -h * .032f)
        drawRoundRect(Brush.verticalGradient(listOf(
            if (down) Color(0xFF347787) else Color(0xFF45546D), Color(0xFF263049))),
            front, Size(w - 2 * inset, h - 2 * inset), CornerRadius(h))
    }
}
