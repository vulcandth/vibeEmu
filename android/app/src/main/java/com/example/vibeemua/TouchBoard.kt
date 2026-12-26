package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size

/** Keep A and B on one surface so a thumb can still roll through A+B. */
enum class TouchGroup(val label: String, internal val kind: PadKind?, internal val storageKey: String) {
    // Keep storage keys stable if labels or enum constants change.
    DPad("D-pad", PadKind.Cross, "dpad"),
    Actions("A / B", PadKind.Face, "ab"),
    StartSelect("Select / Start", PadKind.Menu, "select_start"),
    FastForward("Fast-forward", null, "fast_forward");

    internal val sizes get() = if (this == FastForward) 100..180 else 70..140
}

/** Center relative to the available control area, size relative to automatic sizing. */
data class ButtonPosition(val x: Float, val y: Float, val percent: Int)

typealias ButtonLayout = Map<TouchGroup, ButtonPosition>
internal typealias ButtonBounds = Map<TouchGroup, Rect>

internal fun TouchStyle.layout(wide: Boolean) = if (wide) landscape else portrait

internal fun widePlayer(width: Float, height: Float) = width > height && width >= 360f

private fun rect(x: Float, y: Float, w: Float, h: Float = w) = Rect(x, y, x + w, y + h)

/** All dimensions are dp inside the player's safe insets. Play, test and
 * arrangement use one set of screen, artwork and touch rectangles. */
internal class TouchBoard(
    private val width: Float,
    private val height: Float,
    aspect: Float,
    style: TouchStyle,
) {
    val wide = widePlayer(width, height)
    val game: Rect
    val defaults: ButtonBounds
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
            val available = (height - 100f).coerceAtLeast(1f)
            val size = minOf(214f * scale, available, (area - 10f).coerceAtLeast(20f), area * (.86f * scale))
            val inset = minOf((area - size) / 2, 45f)
            val y = 48f + (available - size) * (.5f - position * .5f)
            val menuWidth = minOf(area, 202f)
            left = rect(inset, y, size)
            right = rect(width - inset - size, y, size)
            menu = rect(width - (area + menuWidth) / 2, height - 51f, menuWidth, 50f)
            boost = rect(width - (area + 48f) / 2, 0f, 48f)
            // Reserve the menu above the left pad and the speed/unlock banner below it.
            controlsTop = 0f
            regions = listOf(Rect(0f, 48f, area, height - 52f), Rect(game.right, 0f, width, height))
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
            boost = rect(width - 104f, 2f, 48f)
            controlsTop = game.bottom
            regions = listOf(Rect(0f, controlsTop, width, height))
            speaker = slack > 132f && width >= 300f
        }
        val actions = if (mirror) left else right
        val trim = actions.height * (1 - ACTION_HEIGHT) / 2
        defaults = mapOf(
            TouchGroup.DPad to if (mirror) right else left,
            TouchGroup.Actions to actions.copy(top = actions.top + trim, bottom = actions.bottom - trim),
            TouchGroup.StartSelect to menu,
            TouchGroup.FastForward to boost,
        )
    }

    private fun normalizedX(x: Float) = if (mirror) 1f - x else x

    /** Fast-forward lives in the title bar until moved in portrait. */
    fun controls(layout: ButtonLayout): ButtonBounds {
        val buttons = bounds(layout)
        return if (!wide && buttons[TouchGroup.FastForward] == defaults[TouchGroup.FastForward])
            buttons - TouchGroup.FastForward else buttons
    }

    /** Fit the playable controls in the settings preview. Remove just the
     * LCD between the landscape rails, or the title bar and LCD in portrait. */
    fun preview(layout: ButtonLayout, viewport: Size): ButtonBounds {
        val visible = controls(layout)
        val skip = if (wide) game.width else 0f
        val top = visible.values.minOf { it.top }
        val bottom = visible.values.maxOf { it.bottom }
        val zoom = minOf(viewport.width / (width - skip), viewport.height / (bottom - top), 1f)
        val dx = (viewport.width - (width - skip) * zoom) / 2
        // Center the pads at the default height. Use the remaining space to
        // show how far the group has moved up or down, without clipping it.
        val spare = (viewport.height - (bottom - top) * zoom).coerceAtLeast(0f)
        val fraction = if (wide) .5f else ((top - controlsTop) / (controlsHeight - (bottom - top)).coerceAtLeast(1f))
        val dy = spare * fraction.coerceIn(0f, 1f) - top * zoom
        return visible.mapValues { (_, box) ->
            val x = if (wide && box.center.x > width / 2) box.left - skip else box.left
            Rect(Offset(dx + x * zoom, dy + box.top * zoom), box.size * zoom)
        }
    }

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

    private fun capacity(group: TouchGroup, free: List<Rect>): Int {
        val base = defaults.getValue(group)
        return free.maxOfOrNull { area ->
            (minOf(area.width / base.width, area.height / base.height) * 100 + .001f).toInt()
        } ?: 0
    }

    fun sizes(group: TouchGroup, others: ButtonBounds): IntRange {
        val range = group.sizes
        return range.first..capacity(group, vacancies(group, others)).coerceIn(range)
    }

    /** Prefer the Select/Start row on a phone, or the gap under A/B on
     * a side rail. Keep the shortcut on the same side as the action pad. */
    fun nearActions(layout: ButtonLayout, bounds: ButtonBounds): ButtonLayout {
        val face = bounds.getValue(TouchGroup.Actions)
        val button = bounds.getValue(TouchGroup.FastForward)
        val menu = bounds.getValue(TouchGroup.StartSelect)
        val left = face.center.x < width / 2
        val aboveMenu = wide && face.center.x in menu.left..menu.right && face.bottom <= menu.top
        val x = when {
            aboveMenu -> menu.left + menu.width * (if (left) .25f else .75f)
            left -> face.left + button.width / 2
            else -> face.right - button.width / 2
        }
        val below = face.bottom + button.height / 2
        val y = when {
            !wide && menu.center.y in below..(below + 72f) -> menu.center.y
            aboveMenu -> minOf((face.bottom + menu.top) / 2, below + 24f)
            else -> below + 6f
        }
        return place(layout, bounds, TouchGroup.FastForward, Offset(x, y))
    }

    private fun fit(group: TouchGroup, center: Offset, scale: Int, others: ButtonBounds): Rect? {
        val free = vacancies(group, others)
        val percent = minOf(scale, capacity(group, free))
        if (percent < group.sizes.first) return null
        val size = defaults.getValue(group).size * (percent / 100f)
        return free.mapNotNull { it.closest(size, center) }
            .minByOrNull { (it.center - center).getDistanceSquared() }
    }

    private fun Rect.closest(size: Size, center: Offset): Rect? {
        if (width + .001f < size.width || height + .001f < size.height) return null
        val x = (center.x - size.width / 2).coerceIn(left, maxOf(left, right - size.width))
        val y = (center.y - size.height / 2).coerceIn(top, maxOf(top, bottom - size.height))
        return Rect(Offset(x, y), size)
    }

    /** Resize or drag one item without moving its neighbors. */
    fun place(layout: ButtonLayout, bounds: ButtonBounds, group: TouchGroup, center: Offset,
              percent: Int = layout[group]?.percent ?: 100): ButtonLayout {
        if (!wide && group == TouchGroup.FastForward && center.y <= 52f && percent == 100)
            return layout - group
        val scale = percent.coerceIn(sizes(group, bounds))
        val box = fit(group, center, scale, bounds) ?: return layout
        return layout + (group to ButtonPosition(
            normalizedX(box.center.x / width), (box.center.y - controlsTop) / controlsHeight, scale,
        ))
    }

    fun bounds(layout: ButtonLayout): ButtonBounds {
        if (layout.isEmpty()) return defaults
        fun requested(group: TouchGroup, pos: ButtonPosition, obstacles: ButtonBounds) =
            fit(group, Offset(normalizedX(pos.x) * width, controlsTop + pos.y * controlsHeight),
                pos.percent, obstacles) ?: defaults.getValue(group)

        // Try the whole arrangement together first. This allows the user to
        // move a pad into a space vacated by another one, in either order.
        val result = defaults.toMutableMap()
        for ((group, pos) in layout) result[group] = requested(group, pos, emptyMap())
        if (result.none { (a, box) ->
                result.any { (b, other) -> a != b && box.deflate(.001f).overlaps(other) }
            }) return result

        // A shorter window, a new scale or an SGB frame can cause a collision.
        // Start from known working positions, retaining the user's saved layout.
        result.putAll(defaults)
        for (group in TouchGroup.entries) {
            val pos = layout[group] ?: continue
            result[group] = requested(group, pos, result)
        }
        return result
    }
}
