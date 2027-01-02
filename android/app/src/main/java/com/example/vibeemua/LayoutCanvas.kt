package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import com.example.vibeemua.Control.*
import kotlin.math.abs
import kotlin.math.round
import kotlin.math.roundToInt

internal const val GRID_DP = 16f
private val legacyTurboSize = Size(72f, 72f)

/** The player's requested positions stay separate from the fitted ones.
 * Resizing a window or changing a cartridge must not write fitted values back. */
internal data class LayoutScene(
    val layout: PadLayout, val boxes: ControlBoxes, val reflowed: Boolean = false,
) {
    val game get() = boxes.getValue(Screen)
}

private fun centered(center: Offset, size: Size) =
    Rect(center - Offset(size.width, size.height) * .5f, size)

// Subtracting translated Float edges can turn 60 dp into 59.999992 dp.
// At 420 dpi that rounds to 157 px instead of 158 px. Drop the noise only
// when drawing buttons, so moving a button cannot change its pixel size.
internal fun Rect.buttonSize(): Size {
    fun stable(dp: Float) = round(dp * 1000f) / 1000f
    return Size(stable(width), stable(height))
}

private fun ButtonPlacement.separate(game: Rect): ControlBoxes = buildMap {
    put(Screen, game)
    put(DPad, boxes.getValue(TouchGroup.DPad))
    for (button in listOf(A, B)) {
        put(button, centered(actionCenter(button.action!!), ActionPair.buttonSize * unit))
    }
    val row = boxes.getValue(TouchGroup.StartSelect)
    put(Select, row.copy(right = row.center.x))
    put(Start, row.copy(left = row.center.x))
    put(FastForward, boxes.getValue(TouchGroup.FastForward))
}

/** All coordinates are dp within the player's safe insets. The editor uses
 * the same virtual surface at a smaller zoom, including the header and menu. */
internal class LayoutCanvas(
    val width: Float, val height: Float, aspect: Float, style: TouchStyle,
) {
    private val base = TouchBoard(width, height, aspect, TouchStyle())
    val wide = base.wide
    val orientation = if (wide) "landscape" else "portrait"
    private val bounds = Rect(0f, 0f, width, height)
    // Anchor the lattice at the center. Any space left over from the last
    // whole interval is shared equally by the two edges on each axis.
    val gridStart = Offset(bounds.center.x % GRID_DP, bounds.center.y % GRID_DP)

    fun snapPoint(target: Offset): Offset {
        val delta = (target - bounds.center) / GRID_DP
        return bounds.center + Offset(round(delta.x), round(delta.y)) * GRID_DP
    }
    // Older size presets could give the left rail a different width.
    // Preserve space for its menu and status without displacing the LCD.
    private val legacy = if (style.size == 100 && style.height == 0 && !style.mirror) base
        else TouchBoard(width, height, aspect, style)
    val statusWidth = minOf(legacy.game.left, base.game.left)
    private val toolSize = Size(TOOL_SIZE_DP, TOOL_SIZE_DP)
    val menu = if (wide) centered(Offset(statusWidth / 2, TOOL_SIZE_DP / 2), toolSize)
        else Rect(Offset(width - 8f - TOOL_SIZE_DP, 2f), toolSize)
    private val defaults = base.defaults.separate(base.game) + (Pause to menu)
    private val dock = defaults.getValue(FastForward)
    private val automatic by lazy { fromBoard(base, TouchStyle()) }
    private val original by lazy { fromBoard(legacy, style) }
    private val hasPositions = style.layout(wide).isNotEmpty()

    private fun fromBoard(board: TouchBoard, style: TouchStyle): LayoutScene {
        val positions = style.layout(wide)
        val buttons = board.arrange(positions)
        val boxes = buttons.separate(board.game) + (Pause to menu)
        val linked = positions[TouchGroup.Actions]?.pair?.let { it.linked && it != ActionPair.Default } == true
        val parts = boxes.mapValues { (key, box) ->
            val inHeader = key == Pause || key == FastForward && !wide && box == dock
            spec(key, box, ControlSpec(Offset.Zero, opacity = if (key == Screen || inHeader) 100 else style.opacity,
                group = if (linked && key.face) 1 else 0))
        }
        return LayoutScene(PadLayout(parts), boxes)
    }

    private fun baseSize(key: Control) = when {
        key.roundTool -> toolSize
        key.turbo -> defaults.getValue(A).size
        else -> defaults.getValue(key.duplicate ?: key).size
    }

    private fun spec(key: Control, box: Rect, old: ControlSpec): ControlSpec {
        val keepSize = old.legacyTurbo && abs(box.width - legacyTurboSize.width * (old.scale / 100)) < .01f
        return old.copy(
            center = Offset(box.center.x / width, box.center.y / height),
            scale = if (keepSize) old.scale else scale(key, box).coerceIn(.1f, 500f),
            legacyTurbo = keepSize,
            inHeader = key == Pause && box == menu || !wide && key == FastForward && box == dock,
            heightRatio = if (key.menu) (box.height * baseSize(key).width) / (box.width * baseSize(key).height) else 1f,
        )
    }

    fun scale(key: Control, box: Rect) = box.width * 100 / baseSize(key).width

    // Status text and unlocks use empty space. They never reserve an invisible
    // strip above the LCD or obscure a custom control.
    fun statusBox(scene: LayoutScene): Rect? {
        val depth = 52f
        if (height < depth) return null
        val boxes = scene.boxes.values.sortedBy { it.left }
        val edges = if (wide) listOf(height - depth, 0f) else listOf(0f, height - depth)
        val candidates = edges + boxes.flatMap { listOf(it.bottom, it.top - depth) }
        var fallback: Rect? = null
        for (y in candidates.distinct()) {
            if (y < 0f || y > height - depth) continue
            var x = 0f
            val gaps = buildList {
                for (b in boxes) {
                    if (b.bottom <= y + .01f || b.top >= y + depth - .01f) continue
                    if (b.left > x) add(Rect(x, y, b.left, y + depth))
                    x = maxOf(x, b.right)
                }
                if (x < width) add(Rect(x, y, width, y + depth))
            }
            val gap = gaps.maxByOrNull { it.width } ?: continue
            if (gap.width >= if (wide) 86f else minOf(width * .5f, 188f)) return gap
            if (gap.width > (fallback?.width ?: 48f)) fallback = gap
        }
        return fallback
    }

    fun showSpeaker(layout: PadLayout?) = !wide && when (layout) {
        null -> !hasPositions && legacy.speaker
        else -> layout.parts.isEmpty() && base.speaker
    }

    private fun place(key: Control, requested: Rect, fixed: ControlBoxes, overlay: Boolean): Rect? {
        val shift = closestShift(mapOf(key to requested), fixed, bounds, overlay)
        return shift?.let { requested.translate(it) }
    }

    private fun fit(key: Control, wanted: Rect, fixed: ControlBoxes, overlay: Boolean, minimum: Float): Rect? {
        place(key, wanted, fixed, overlay)?.let { return it }
        fun smaller(fraction: Float) = place(key, centered(wanted.center, wanted.size * fraction), fixed, overlay)
        var low = minimum
        var high = 1f
        var result = smaller(low) ?: return null
        repeat(10) {
            val mid = (low + high) / 2
            val attempt = smaller(mid)
            if (attempt == null) high = mid else {
                result = attempt
                low = mid
            }
        }
        return result
    }

    fun resolve(saved: PadLayout?): LayoutScene {
        if (saved == null) return original
        if (saved.parts.isEmpty()) return automatic
        // The pause button was implicit before it became movable. Supply its
        // old position in memory without rewriting the stored layout.
        val record = if (Pause in saved.parts) saved else
            saved.copy(parts = saved.parts + (Pause to spec(Pause, menu, ControlSpec(Offset.Zero))))
        val wanted = record.parts.mapValues { (key, value) ->
            if (key == Pause && value.inHeader) return@mapValues menu
            if (!wide && key == FastForward && value.inHeader) return@mapValues dock
            val size = (if (value.legacyTurbo) legacyTurboSize else baseSize(key)) * (value.scale / 100)
            centered(Offset(width * value.center.x, height * value.center.y), Size(size.width, size.height * value.heightRatio))
        }
        // A saved layout often needs no changes. In a narrower window place
        // the LCD first, then the largest controls, breaking ties by stable ID.
        val order = wanted.keys.sortedWith(compareByDescending<Control> { it == Pause }
            .thenByDescending { !wide && it == FastForward && record.parts.getValue(it).inHeader }
            .thenByDescending { it == Screen }
            .thenByDescending { wanted.getValue(it).width * wanted.getValue(it).height }.thenBy { it.id })
        val boxes = mutableMapOf<Control, Rect>()
        for (key in order) {
            val box = wanted.getValue(key)
            val minimum = minOf(1f, 36f / box.size.minDimension)
            boxes[key] = fit(key, box, boxes, record.overlay, minimum) ?: return compact(record)
        }
        val reflowed = boxes.any { (key, box) ->
            val saved = wanted.getValue(key)
            (box.center - saved.center).getDistanceSquared() > .01f || kotlin.math.abs(box.width - saved.width) > .1f
        }
        return LayoutScene(record, boxes, reflowed)
    }

    // If a resized window would reduce keys to slivers, restore the
    // automatic rails for this window only. Give extra keys the free space.
    private fun compact(record: PadLayout): LayoutScene {
        val boxes = defaults.filterKeys { it in record.parts }.toMutableMap()
        if (!wide && record.parts[FastForward]?.inHeader == false) boxes.remove(FastForward)
        for (key in record.parts.keys - boxes.keys) {
            val wanted = centered(Offset(width * .75f, height * .75f), baseSize(key))
            boxes[key] = fit(key, wanted, boxes, record.overlay, .5f) ?: return tiled(record)
        }
        return LayoutScene(record, boxes, reflowed = true)
    }

    // Last resort for a crowded split-screen. Never hide a control or silently
    // enable overlay. Divide the space beside/below the LCD into equal cells.
    private fun tiled(record: PadLayout): LayoutScene {
        val lcd = base.game
        val boxes = mutableMapOf(Screen to lcd, Pause to menu)
        if (!wide && record.parts[FastForward]?.inHeader == true) boxes[FastForward] = dock
        val keys = Control.entries.filter { it in record.parts && it !in boxes }
        val areas = if (wide) base.regions else listOf(Rect(0f, lcd.bottom, width, height))
        for ((index, area) in areas.withIndex()) {
            val rowKeys = keys.filterIndexed { i, _ -> i % areas.size == index }
            if (rowKeys.isEmpty()) continue
            val columns = (1..rowKeys.size).maxBy { n ->
                minOf(area.width / n, area.height / ((rowKeys.size + n - 1) / n))
            }
            val cellW = area.width / columns
            val cellH = area.height / ((rowKeys.size + columns - 1) / columns)
            for ((i, key) in rowKeys.withIndex()) {
                val size = baseSize(key)
                val center = Offset(area.left + (i % columns + .5f) * cellW,
                    area.top + (i / columns + .5f) * cellH)
                boxes[key] = centered(center, size * minOf(1f, cellW / size.width, cellH / size.height))
            }
        }
        return LayoutScene(record, boxes, reflowed = true)
    }

    private fun update(scene: LayoutScene, changed: ControlBoxes): PadLayout {
        if (changed.all { (key, box) -> box == scene.boxes[key] }) return scene.layout
        // A deliberate move/resize in a resized window starts from the
        // visible geometry. Otherwise stale collisions can undo the edit on
        // the next frame. Merely viewing this layout never commits the fit.
        val parts = scene.layout.parts.toMutableMap()
        if (scene.reflowed) {
            for ((key, box) in scene.boxes) parts[key] = spec(key, box, parts.getValue(key))
        }
        for ((key, box) in changed) {
            if (box != scene.boxes[key]) parts[key] = spec(key, box, parts[key] ?: ControlSpec(Offset.Zero))
        }
        return scene.layout.copy(parts = parts)
    }

    fun move(scene: LayoutScene, keys: Set<Control>, primary: Control, target: Offset, snap: Boolean): PadLayout {
        val anchor = scene.boxes[primary]?.center ?: return scene.layout
        val point = if (snap) snapPoint(target) else target
        val selected = scene.boxes.filterKeys { it in keys }
        val shift = closestShift(selected, scene.boxes - keys, bounds, scene.layout.overlay, point - anchor)
            ?: return scene.layout
        return update(scene, selected.mapValues { it.value.translate(shift) })
    }

    /** Reachable integer sizes in player pixels. The editor itself is scaled
     * down. Rounding to a whole percentage here can lose an entire LCD step. */
    fun screenStops(scene: LayoutScene, frame: FrameSize, density: Float): Map<Int, PadLayout> = buildMap {
        val fixed = scene.boxes - Screen
        val current = minOf((scene.game.width * density).roundToInt() / frame.width,
            (scene.game.height * density).roundToInt() / frame.height)
        // Keep an existing sub-1× fit until the player chooses a larger size.
        if (current == 0) put(0, scene.layout)
        val maximum = minOf((width * density).roundToInt() / frame.width,
            (height * density).roundToInt() / frame.height)
        for (n in 1..maximum) {
            val size = Size(n * frame.width / density, n * frame.height / density)
            val box = place(Screen, centered(scene.game.center, size), fixed, scene.layout.overlay)
            if (box == null || scale(Screen, box) > 500f) {
                // A fractional dp at an edge can already round to this many pixels.
                if (n == current) put(n, scene.layout)
                break
            }
            put(n, update(scene, mapOf(Screen to box)))
        }
    }

    fun range(scene: LayoutScene, keys: Set<Control>, primary: Control): IntRange {
        val factor = scale(primary, scene.boxes.getValue(primary))
        val selected = scene.boxes.filterKeys { it in keys }
        val low = selected.maxOf { (key, box) ->
            val minSide = minOf(if (key == Screen) 100f else 44f, baseSize(key).minDimension)
            minOf(1f, minSide / box.size.minDimension) * factor
        }
        val high = selected.minOf { (key, box) ->
            val base = baseSize(key)
            val maxScale = if (key == Screen) 5f else 2.5f
            maxOf(1f, minOf(width / box.width, bounds.height / box.height, base.width * maxScale / box.width)) * factor
        }
        val min = maxOf(1, kotlin.math.ceil(low - .001f).toInt())
        return min..maxOf(min, (high + .001f).toInt())
    }

    fun resize(scene: LayoutScene, keys: Set<Control>, primary: Control, percent: Int): PadLayout {
        val selected = scene.boxes.filterKeys { it in keys }
        val fixed = scene.boxes - keys
        val center = selected.envelope().center
        val factor = percent.coerceIn(range(scene, keys, primary)) / scale(primary, selected.getValue(primary))
        fun sized(by: Float): ControlBoxes? {
            val boxes = selected.mapValues { (_, box) ->
                centered(center + (box.center - center) * by, box.size * by)
            }
            val shift = closestShift(boxes, fixed, bounds, scene.layout.overlay) ?: return null
            return boxes.mapValues { it.value.translate(shift) }
        }
        sized(factor)?.let { return update(scene, it) }
        var good = 1f
        var bad = factor
        var best = selected
        repeat(10) {
            val middle = (good + bad) / 2
            val boxes = sized(middle)
            if (boxes == null) bad = middle else {
                best = boxes
                good = middle
            }
        }
        return update(scene, best)
    }

    fun add(scene: LayoutScene, key: Control): PadLayout? {
        if (key !in scene.layout.available()) return null
        val size = baseSize(key)
        val anchor = when {
            key in defaults -> defaults.getValue(key).center
            key.duplicate != null -> scene.boxes.getValue(key.duplicate!!).center + Offset(0f, size.height)
            else -> {
                val action = scene.boxes[if (key == TurboB) B else A] ?: defaults.getValue(A)
                Offset(action.center.x, action.bottom + size.height / 2 + 6f)
            }
        }
        val box = fit(key, centered(anchor, size), scene.boxes, scene.layout.overlay,
            minOf(1f, 44f / size.minDimension)) ?: return null
        return update(scene, mapOf(key to box))
    }
}
