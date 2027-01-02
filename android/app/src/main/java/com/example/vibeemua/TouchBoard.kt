package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size

/** The original four control regions are still used to read saved preferences. */
enum class TouchGroup(internal val storageKey: String) {
    DPad("dpad"), Actions("ab"), StartSelect("select_start"), FastForward("fast_forward");

    internal val sizes get() = if (this == FastForward) 100..180 else 70..140
}

/** Center relative to the available control area, size relative to automatic sizing. */
data class ButtonPosition(
    val x: Float, val y: Float, val percent: Int,
    val pair: ActionPair = ActionPair.Default,
)

typealias ButtonLayout = Map<TouchGroup, ButtonPosition>
internal typealias ButtonBounds = Map<TouchGroup, Rect>

/** The effective pair can differ from the saved one in a narrow window. */
internal data class ButtonPlacement(val boxes: ButtonBounds, val pair: ActionPair = ActionPair.Default) {
    private val face get() = boxes.getValue(TouchGroup.Actions)
    val unit get() = face.width / pair.width

    fun actionCenter(key: InputAction): Offset {
        val at = pair.keys.first { it.action == key }
        return face.topLeft + Offset(at.x * face.width, at.y * face.height)
    }
}

internal fun TouchStyle.layout(wide: Boolean) = if (wide) landscape else portrait

internal fun widePlayer(width: Float, height: Float) = width > height && width >= 360f

private fun rect(x: Float, y: Float, w: Float, h: Float = w) = Rect(x, y, x + w, y + h)

/** Automatic layout and read-only conversion of older four-region layouts.
 * New edits use individual keys in [LayoutCanvas]. */
internal class TouchBoard(
    private val width: Float,
    private val height: Float,
    aspect: Float,
    style: TouchStyle,
) {
    val wide = widePlayer(width, height)
    val game: Rect
    val defaults: ButtonPlacement
    val regions: List<Rect>
    val speaker: Boolean
    private val mirror = style.mirror
    private val controlsTop: Float
    private val controlsHeight get() = height - controlsTop

    init {
        val scale = style.size / 100f
        val position = style.height / 100f
        val left: Rect
        val right: Rect
        val menu: Rect
        val boost: Rect
        if (wide) {
            val rail = (minOf(width * .27f, 220f, (height * .47f).coerceAtLeast(118f))
                * scale.coerceIn(.85f, 1.12f)).coerceAtLeast(96f)
            val w = minOf((width - rail * 2).coerceAtLeast(0f), height * aspect)
            val h = w / aspect
            val area = (width - w) / 2
            game = rect(area, (height - h) / 2, w, h)
            val available = (height - TOOL_SIZE_DP - 52f).coerceAtLeast(1f)
            val size = minOf(214f * scale, available, (area - 10f).coerceAtLeast(20f), area * (.86f * scale))
            val inset = minOf((area - size) / 2, 45f)
            val y = TOOL_SIZE_DP + (available - size) * (.5f - position * .5f)
            val menuWidth = minOf(area, 202f)
            left = rect(inset, y, size)
            right = rect(width - inset - size, y, size)
            menu = rect(width - (area + menuWidth) / 2, height - 51f, menuWidth, 50f)
            boost = rect(width - (area + TOOL_SIZE_DP) / 2, 0f, TOOL_SIZE_DP)
            // Reserve the menu above the left pad and the speed/unlock banner below it.
            controlsTop = 0f
            regions = listOf(Rect(0f, TOOL_SIZE_DP, area, height - 52f), Rect(game.right, 0f, width, height))
            speaker = false
        } else {
            val usable = (height - 52f).coerceAtLeast(1f)
            val strip = minOf(62f, usable * .15f)
            val h = minOf((width - 24f).coerceAtLeast(1f) / aspect, usable * .58f)
            val space = usable - h - strip
            val size = minOf(222f * scale, width * .42f * scale, width * .466f, space * .94f)
            val slack = (space - size).coerceAtLeast(0f)
            val margin = minOf((width / 2 - size) / 2, 64f)
            val start = 52f + slack * .13f
            val w = h * aspect
            game = rect((width - w) / 2, start, w, h)
            val y = start + h + slack * (.43f - position * .31f)
            val menuWidth = minOf(width * .56f, 252f)
            left = rect(margin, y, size)
            right = rect(width - margin - size, y, size)
            menu = rect((width - menuWidth) / 2, y + size + slack * .07f, menuWidth, strip)
            boost = rect(width - 8f - 2 * TOOL_SIZE_DP, 2f, TOOL_SIZE_DP)
            controlsTop = game.bottom
            regions = listOf(Rect(0f, controlsTop, width, height))
            speaker = slack > 132f && width >= 300f
        }
        val actions = if (mirror) left else right
        val trim = actions.height * (1 - ACTION_HEIGHT) / 2
        defaults = ButtonPlacement(mapOf(
            TouchGroup.DPad to if (mirror) right else left,
            TouchGroup.Actions to actions.copy(top = actions.top + trim, bottom = actions.bottom - trim),
            TouchGroup.StartSelect to menu,
            TouchGroup.FastForward to boost,
        ))
    }

    private fun normalizedX(x: Float) = if (mirror) 1f - x else x

    // Split the usable area into free rectangles. They may overlap each other,
    // so the closest placement can slide along any edge without grid rounding.
    private fun vacancies(group: TouchGroup, others: ButtonBounds): List<Rect> {
        var free = regions
        for ((other, box) in others) {
            if (other == group) continue
            free = free.flatMap { area ->
                if (!area.overlaps(box)) listOf(area) else buildList {
                    if (box.left > area.left) add(area.copy(right = box.left))
                    if (box.right < area.right) add(area.copy(left = box.right))
                    if (box.top > area.top) add(area.copy(bottom = box.top))
                    if (box.bottom < area.bottom) add(area.copy(top = box.bottom))
                }
            }
        }
        return free
    }

    private fun baseSize(group: TouchGroup, pair: ActionPair): Size =
        if (group == TouchGroup.Actions) Size(pair.width, pair.height) * defaults.unit
        else defaults.boxes.getValue(group).size

    private fun capacity(base: Size, free: List<Rect>): Int =
        free.maxOfOrNull { area ->
            (minOf(area.width / base.width, area.height / base.height) * 100 + .001f).toInt()
        } ?: 0

    private fun fit(group: TouchGroup, center: Offset, scale: Int, others: ButtonBounds, pair: ActionPair): Rect? {
        val free = vacancies(group, others)
        val base = baseSize(group, pair)
        val percent = minOf(scale, capacity(base, free))
        if (percent < group.sizes.first) return null
        val size = base * (percent / 100f)
        return free.mapNotNull { it.closest(size, center) }
            .minByOrNull { (it.center - center).getDistanceSquared() }
    }

    private fun Rect.closest(size: Size, center: Offset): Rect? {
        if (width + .001f < size.width || height + .001f < size.height) return null
        val x = (center.x - size.width / 2).coerceIn(left, maxOf(left, right - size.width))
        val y = (center.y - size.height / 2).coerceIn(top, maxOf(top, bottom - size.height))
        return Rect(Offset(x, y), size)
    }

    fun arrange(layout: ButtonLayout): ButtonPlacement {
        if (layout.isEmpty()) return defaults
        var pair = layout[TouchGroup.Actions]?.pair ?: ActionPair.Default
        fun requested(group: TouchGroup, pos: ButtonPosition, obstacles: ButtonBounds): Rect {
            val center = Offset(normalizedX(pos.x) * width, controlsTop + pos.y * controlsHeight)
            fit(group, center, pos.percent, obstacles, pair)?.let { return it }
            if (group == TouchGroup.Actions) {
                // A wide custom pair may not fit in split screen. Use the
                // original spacing here without rewriting the saved offsets.
                pair = ActionPair.Default.copy(linked = pair.linked)
                fit(group, center, pos.percent, obstacles, pair)?.let { return it }
            }
            return defaults.boxes.getValue(group)
        }

        // Try the whole arrangement together first. This allows the user to
        // move a pad into a space vacated by another one, in either order.
        val result = defaults.boxes.toMutableMap()
        for ((group, pos) in layout) result[group] = requested(group, pos, emptyMap())
        if (result.none { (a, box) ->
                result.any { (b, other) -> a != b && box.deflate(.001f).overlaps(other) }
            }) return ButtonPlacement(result, pair)

        // A shorter window, a new scale or an SGB frame can cause a collision.
        // Start from known working positions, retaining the user's saved layout.
        result.putAll(defaults.boxes)
        for (group in TouchGroup.entries) {
            val pos = layout[group] ?: continue
            result[group] = requested(group, pos, result)
        }
        return ButtonPlacement(result, pair)
    }
}
