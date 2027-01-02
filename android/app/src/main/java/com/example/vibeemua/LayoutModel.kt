package com.example.vibeemua

import androidx.compose.ui.geometry.Offset
import org.json.JSONObject

/** Side of a round shortcut's touch target at 100%, including the header controls. */
internal const val TOOL_SIZE_DP = 48f

/** Stable keys are independent of labels and order. An extra key may share a
 * Game Boy input with another key, but has its own touch and layout state. */
enum class Control(val id: String, val label: String, val action: InputAction? = null) {
    Screen("screen", "Game screen"),
    DPad("dpad", "D-pad"),
    A("a", "A", InputAction.A),
    B("b", "B", InputAction.B),
    Select("select", "Select", InputAction.Select),
    Start("start", "Start", InputAction.Start),
    FastForward("ff", "Fast-forward"),
    TurboA("turbo_a", "Turbo A", InputAction.A),
    TurboB("turbo_b", "Turbo B", InputAction.B),
    QuickSave("save", "Quick save"),
    QuickLoad("load", "Quick load"),
    ExtraA("a2", "Second A", InputAction.A),
    ExtraB("b2", "Second B", InputAction.B),
    ExtraSelect("select2", "Second Select", InputAction.Select),
    ExtraStart("start2", "Second Start", InputAction.Start),
    Pause("pause", "Pause"),
    Screenshot("screenshot", "Screenshot"),
    Slow("slow", "Slow down"),
    Restart("restart", "Restart game"),
    Mute("mute", "Mute");

    internal val turbo get() = this == TurboA || this == TurboB
    internal val face get() = !turbo && (action == InputAction.A || action == InputAction.B)
    internal val menu get() = action == InputAction.Start || action == InputAction.Select
    internal val quick get() = this == QuickSave || this == QuickLoad
    internal val shortcut get() = quick || this == Screenshot || this == Restart || this == Mute
    internal val roundTool get() = shortcut || this == Pause || this == FastForward || this == Slow
    internal val required get() = this == Screen || this == Pause
    internal val duplicate get() = when (this) {
        ExtraA -> A
        ExtraB -> B
        ExtraStart -> Start
        ExtraSelect -> Select
        else -> null
    }
}

/** Coordinates are fractions of the safe area. Scale is a percentage of the
 * same control in the automatic layout, before rounding to device pixels. */
data class ControlSpec(
    val center: Offset, val scale: Float = 100f, val opacity: Int = 100,
    val group: Int = 0, val rate: Int = 8, val toggle: Boolean = false,
    // Earlier landscape presets changed the width of Start/Select but kept their height.
    val heightRatio: Float = 1f, val inHeader: Boolean = false,
    // Preview 5 used a fixed 72 dp reference for Turbo instead of A/B.
    // Retain that geometry until the player actually edits its size.
    val legacyTurbo: Boolean = false,
)

data class PadLayout(val parts: Map<Control, ControlSpec>, val overlay: Boolean = false) {
    internal fun members(key: Control): Set<Control> {
        val group = parts[key]?.group ?: return emptySet()
        return if (group == 0) setOf(key) else parts.filterValues { it.group == group }.keys
    }

    internal fun change(keys: Set<Control>, edit: (ControlSpec) -> ControlSpec) =
        copy(parts = parts.mapValues { (key, value) -> if (key in keys) edit(value) else value })

    internal fun grouped(keys: Set<Control>, together: Boolean): PadLayout {
        val id = if (together) (1..Control.entries.size).first { n -> parts.values.none { it.group == n } } else 0
        return change(keys.filterNot { it.required }.toSet()) { it.copy(group = id) }.trimGroups()
    }

    internal fun without(keys: Set<Control>) = copy(parts = parts - keys.filterNot { it.required }.toSet()).trimGroups()

    private fun trimGroups(): PadLayout {
        val counts = parts.values.groupingBy { it.group }.eachCount()
        return copy(parts = parts.mapValues { (_, spec) ->
            if (spec.group != 0 && counts[spec.group] == 1) spec.copy(group = 0) else spec
        })
    }

    internal fun available() = Control.entries.filter { key ->
        !key.required && key !in parts && (key.duplicate == null || key.duplicate in parts)
    }

    // One value per orientation. An empty record is an explicit reset to
    // automatic geometry. An absent record continues to use the original
    // preferences, including any A/B offsets from before the layout editor.
    internal fun encode(): String {
        val data = JSONObject().put("schema", 1).put("overlay", overlay)
        for ((key, value) in parts) {
            val part = JSONObject()
                .put("x", value.center.x.toDouble()).put("y", value.center.y.toDouble())
                .put("scale", value.scale.toDouble()).put("opacity", value.opacity)
            if ((key == Control.FastForward || key == Control.Pause) && value.inHeader) part.put("header", true)
            if (key.menu && value.heightRatio != 1f) part.put("heightRatio", value.heightRatio.toDouble())
            if (value.group > 0) part.put("group", value.group)
            if (key.turbo) {
                part.put("rate", value.rate).put("toggle", value.toggle)
                if (!value.legacyTurbo) part.put("matchFace", true)
            }
            data.put(key.id, part)
        }
        return data.toString()
    }

    companion object {
        internal val Automatic = PadLayout(emptyMap())

        internal fun decode(text: String?): PadLayout? {
            if (text == null) return null
            return try {
                val data = JSONObject(text)
                if (data.optInt("schema") != 1) return null
                val parts = buildMap {
                    for (key in Control.entries) {
                        if (!data.has(key.id)) continue
                        val item = data.getJSONObject(key.id)
                        val point = Offset(item.getDouble("x").toFloat(), item.getDouble("y").toFloat())
                        val scale = item.getDouble("scale").toFloat()
                        // A truncated or malformed layout must not silently hide keys.
                        if (point.x !in 0f..1f || point.y !in 0f..1f || scale !in .1f..500f) return null
                        put(key, ControlSpec(point, scale, item.getInt("opacity").coerceIn(20, 100),
                            if (key.required) 0 else item.optInt("group").coerceIn(0, Control.entries.size),
                            item.optInt("rate", 8).coerceIn(2, 15), item.optBoolean("toggle", false),
                            if (key.menu) item.optDouble("heightRatio", 1.0).toFloat()
                                .takeIf { it in .6f..1.6f } ?: 1f else 1f,
                            (key == Control.FastForward || key == Control.Pause) && item.optBoolean("header", false),
                            legacyTurbo = key.turbo && !item.optBoolean("matchFace", false)))
                    }
                }
                if (parts.isNotEmpty() && Control.Screen !in parts) return null
                PadLayout(parts, data.optBoolean("overlay")).trimGroups()
            } catch (_: org.json.JSONException) {
                null
            }
        }
    }
}

internal fun TouchStyle.custom(wide: Boolean) = if (wide) customLandscape else customPortrait
