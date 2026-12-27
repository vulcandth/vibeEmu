package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import kotlin.math.sqrt

internal typealias ControlBoxes = Map<Control, Rect>

internal fun ControlBoxes.envelope() = Rect(values.minOf { it.left }, values.minOf { it.top },
    values.maxOf { it.right }, values.maxOf { it.bottom })

private const val SLOP = .001f

private data class Rim(val origin: Offset, val radius: Float) {
    fun blocks(point: Offset) = (point - origin).getDistanceSquared() < (radius - SLOP) * (radius - SLOP)
}

/**
 * Move a selection as a rigid unit. In translation space the viewport becomes
 * one rectangle and each fixed key excludes a rectangle of possible offsets.
 * The closest open point lies at the target, on an edge, or at an intersection.
 * Keep the circular rims of regular A and B separate but let their slightly
 * larger touch areas intersect so a thumb can roll through A+B.
 */
internal fun closestShift(
    moving: ControlBoxes,
    fixed: ControlBoxes,
    bounds: Rect,
    reserved: List<Rect>,
    overlay: Boolean,
    target: Offset = Offset.Zero,
): Offset? {
    val extent = moving.envelope()
    if (extent.width > bounds.width + SLOP || extent.height > bounds.height + SLOP) return null
    val left = bounds.left - extent.left
    val top = bounds.top - extent.top
    val right = maxOf(left, bounds.right - extent.right)
    val bottom = maxOf(top, bounds.bottom - extent.bottom)
    val aim = Offset(target.x.coerceIn(left, right), target.y.coerceIn(top, bottom))
    val blocked = mutableListOf<Rect>()
    val rims = mutableListOf<Rim>()
    fun exclude(a: Rect, b: Rect) {
        val area = Rect(b.left - a.right, b.top - a.bottom, b.right - a.left, b.bottom - a.top)
        if (area.right > left && area.left < right && area.bottom > top && area.top < bottom) blocked.add(area)
    }
    for ((key, box) in moving) {
        for (area in reserved) exclude(box, area)
        for ((other, that) in fixed) {
            if (overlay && (key == Control.Screen || other == Control.Screen)) continue
            if (key.face && other.face) {
                val radius = (box.width + that.width) * (.5f * ActionPair.MIN_GAP / ActionPair.buttonSize.width)
                rims.add(Rim(that.center - box.center, radius))
            } else exclude(box, that)
        }
    }

    var best: Offset? = null
    var score = Float.POSITIVE_INFINITY
    fun consider(x: Float, y: Float) {
        if (x < left - SLOP || x > right + SLOP || y < top - SLOP || y > bottom + SLOP) return
        val p = Offset(x, y)
        val distance = (p - target).getDistanceSquared()
        if (distance >= score) return
        if (blocked.any { x > it.left + SLOP && x < it.right - SLOP &&
                y > it.top + SLOP && y < it.bottom - SLOP }) return
        if (rims.any { it.blocks(p) }) return
        best = p
        score = distance
    }
    consider(aim.x, aim.y)
    if (best != null) return best
    val xs = mutableSetOf(aim.x, left, right)
    val ys = mutableSetOf(aim.y, top, bottom)
    for (area in blocked) {
        if (area.left in left..right) xs.add(area.left)
        if (area.right in left..right) xs.add(area.right)
        if (area.top in top..bottom) ys.add(area.top)
        if (area.bottom in top..bottom) ys.add(area.bottom)
    }
    for (x in xs) for (y in ys) consider(x, y)
    for ((i, rim) in rims.withIndex()) {
        val (center, r) = rim
        val delta = target - center
        val d = delta.getDistance()
        val nearest = center + if (d > SLOP) delta * (r / d) else Offset(r, 0f)
        consider(nearest.x, nearest.y)
        for (x in xs) {
            val dx = x - center.x
            val dy = sqrt(r * r - dx * dx)
            if (!dy.isNaN()) {
                consider(x, center.y + dy)
                consider(x, center.y - dy)
            }
        }
        for (y in ys) {
            val dy = y - center.y
            val dx = sqrt(r * r - dy * dy)
            if (!dx.isNaN()) {
                consider(center.x + dx, y)
                consider(center.x - dx, y)
            }
        }
        for (j in 0 until i) {
            val other = rims[j]
            val line = other.origin - center
            val length = line.getDistance()
            if (length <= SLOP) continue
            val along = (r * r - other.radius * other.radius + length * length) / (2 * length)
            val across = sqrt(r * r - along * along)
            if (across.isNaN()) continue
            val mid = center + line * (along / length)
            val normal = Offset(-line.y, line.x) * (across / length)
            consider(mid.x + normal.x, mid.y + normal.y)
            consider(mid.x - normal.x, mid.y - normal.y)
        }
    }
    return best
}
