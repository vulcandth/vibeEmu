package com.example.vibeemua

import kotlin.math.abs
import kotlin.math.max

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
    PadKind.Face -> actions
    PadKind.Menu -> meta
}

private val directions = listOf(
    KeyPosition(InputAction.Up, .5f, .18f),
    KeyPosition(InputAction.Down, .5f, .82f),
    KeyPosition(InputAction.Left, .18f, .5f),
    KeyPosition(InputAction.Right, .82f, .5f),
)
private val actions = listOf(
    KeyPosition(InputAction.B, .275f, .615f),
    KeyPosition(InputAction.A, .725f, .385f),
)
private val meta = listOf(
    KeyPosition(InputAction.Select, .25f, .5f),
    KeyPosition(InputAction.Start, .75f, .5f),
)

/** Art, accessibility bounds and finger movement all use these normalized positions. */
internal fun PadKind.hit(x: Float, y: Float): Int {
    if (x !in 0f..1f || y !in 0f..1f) return 0
    return when (this) {
        PadKind.Cross -> {
            val dx = x - .5f
            val dy = y - .5f
            if (max(abs(dx), abs(dy)) < .095f) return 0
            // A small dead zone at the center and eight equal angular sectors.
            val horizontal = if (abs(dx) < abs(dy) * .4142f) 0
                else if (dx < 0) InputAction.Left.mask else InputAction.Right.mask
            val vertical = if (abs(dy) < abs(dx) * .4142f) 0
                else if (dy < 0) InputAction.Up.mask else InputAction.Down.mask
            horizontal or vertical
        }
        PadKind.Face -> {
            // Slight overlap lets one thumb roll from B to A through A+B.
            var mask = 0
            for (key in actions) {
                val dx = x - key.x
                val dy = y - key.y
                if (dx * dx + dy * dy <= .273f * .273f) mask = mask or key.action.mask
            }
            mask
        }
        PadKind.Menu -> if (x < .5f) InputAction.Select.mask else InputAction.Start.mask
    }
}
