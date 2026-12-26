package com.example.vibeemua

import androidx.compose.ui.geometry.Size
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.tan

/** Active-high masks until the final write to JOYP. Opposing directions cancel
 * even when one is held on a controller and the other on the touchscreen. */
internal fun playableMask(pressed: Int): Int {
    var bits = pressed and 0xff
    if (bits and 3 == 3) bits = bits and 3.inv()
    if (bits and 12 == 12) bits = bits and 12.inv()
    return bits
}

internal enum class PadKind(val tag: String) {
    Cross("touch-dpad"), Face("touch-actions"), Menu("touch-start-select"),
}

internal data class KeyPosition(val action: InputAction, val x: Float, val y: Float)

internal val PadKind.keys: List<KeyPosition> get() = when (this) {
    PadKind.Cross -> directions
    PadKind.Face -> ActionPair.Default.keys
    PadKind.Menu -> meta
}

private val directions = listOf(
    KeyPosition(InputAction.Up, .5f, .18f),
    KeyPosition(InputAction.Down, .5f, .82f),
    KeyPosition(InputAction.Left, .18f, .5f),
    KeyPosition(InputAction.Right, .82f, .5f),
)
// The original A/B hit circles span only the middle 77.6% of the square.
// Keep their centers, radius and overlap while freeing the two unused strips
// for other controls on short landscape screens.
private const val ACTION_RADIUS = .273f

/** A's offset from B in units of the original pad width. Linking only affects
 * editing. Drawing, touch and accessibility always use the same two centers. */
data class ActionPair(val dx: Float, val dy: Float, val linked: Boolean) {
    companion object {
        internal val buttonSize = Size(.55f, 2 * ACTION_RADIUS)
        val Default = ActionPair(.45f, -.23f, true)

        internal fun restore(dx: Float?, dy: Float?, linked: Boolean?): ActionPair {
            if (dx == null || dy == null || linked == null) return Default
            val distanceSquared = dx * dx + dy * dy
            // Allow rounding when dragging along the other button's rim.
            return if (distanceSquared.isFinite() && distanceSquared >= MIN_GAP * MIN_GAP - .0001f)
                ActionPair(dx, dy, linked) else Default
        }

        // The visible rims have radius .232. Allow the larger hit circles
        // to overlap for a one-thumb A+B press, but keep both caps clear.
        internal const val MIN_GAP = .49f
    }

    internal val width = buttonSize.width + abs(dx)
    internal val height = buttonSize.height + abs(dy)
    internal val keys = listOf(
        KeyPosition(InputAction.B, .5f - dx / (2 * width), .5f - dy / (2 * height)),
        KeyPosition(InputAction.A, .5f + dx / (2 * width), .5f + dy / (2 * height)),
    )
}

internal val ACTION_HEIGHT = ActionPair.Default.height
private val meta = listOf(
    KeyPosition(InputAction.Select, .25f, .5f),
    KeyPosition(InputAction.Start, .75f, .5f),
)

internal const val DEFAULT_DIAGONAL = 45
internal const val PAD_DEAD_ZONE = .095f
internal val diagonalWidths = 0..70

// Each diagonal straddles 45°. Cache the boundary slope so dragging a thumb
// needs only a multiply, and the preview can draw the exact same boundaries.
private val slopes = FloatArray(diagonalWidths.last + 1) { degrees ->
    if (degrees == DEFAULT_DIAGONAL) .4142f // Original eight-way threshold.
    else tan(Math.toRadians((90 - degrees) / 2.0)).toFloat()
}

internal fun diagonalSlope(degrees: Int) = slopes[degrees.coerceIn(diagonalWidths)]

/** Art, accessibility bounds and finger movement all use these normalized positions. */
internal fun PadKind.hit(x: Float, y: Float, diagonal: Int = DEFAULT_DIAGONAL,
                         pair: ActionPair = ActionPair.Default): Int {
    if (x !in 0f..1f || y !in 0f..1f) return 0
    return when (this) {
        PadKind.Cross -> {
            val dx = x - .5f
            val dy = y - .5f
            if (max(abs(dx), abs(dy)) < PAD_DEAD_ZONE) return 0
            val horizontal = if (dx < 0) InputAction.Left.mask else InputAction.Right.mask
            val vertical = if (dy < 0) InputAction.Up.mask else InputAction.Down.mask
            val slope = diagonalSlope(diagonal)
            when {
                // Four-way mode also needs a single direction on an exact tie.
                diagonal <= 0 -> if (abs(dx) >= abs(dy)) horizontal else vertical
                abs(dx) < abs(dy) * slope -> vertical
                abs(dy) < abs(dx) * slope -> horizontal
                else -> horizontal or vertical
            }
        }
        PadKind.Face -> {
            // Slight overlap lets one thumb roll from B to A through A+B.
            var mask = 0
            for (key in pair.keys) {
                val dx = (x - key.x) * pair.width
                val dy = (y - key.y) * pair.height
                if (dx * dx + dy * dy <= ACTION_RADIUS * ACTION_RADIUS) mask = mask or key.action.mask
            }
            mask
        }
        PadKind.Menu -> if (x < .5f) InputAction.Select.mask else InputAction.Start.mask
    }
}
