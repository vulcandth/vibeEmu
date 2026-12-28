package com.example.vibeemua

import org.json.JSONObject

/** Include only the controls. Network addresses, boot paths, update choices
 * and account details never go through the backup writer. */
internal fun TouchStyle.backup(): JSONObject {
    fun positions(layout: ButtonLayout) = JSONObject().apply {
        layout.forEach { (group, button) ->
            put(group.storageKey, JSONObject().apply {
                put("x", button.x.toDouble())
                put("y", button.y.toDouble())
                put("size", button.percent)
                if (group == TouchGroup.Actions) {
                    put("dx", button.pair.dx.toDouble())
                    put("dy", button.pair.dy.toDouble())
                    put("linked", button.pair.linked)
                }
            })
        }
    }
    return JSONObject().apply {
        put("size", size)
        put("opacity", opacity)
        put("height", height)
        put("mirror", mirror)
        put("diagonal", diagonal)
        put("haptics", haptics)
        put("snap", snap)
        // A player can have a legacy arrangement in one orientation and
        // an individually edited layout in the other.
        put("portrait", positions(portrait))
        put("landscape", positions(landscape))
        put("customPortrait", customPortrait?.encode())
        put("customLandscape", customLandscape?.encode())
    }
}

internal fun JSONObject.backedUpControls(): TouchStyle {
    fun JSONObject.integer(key: String, range: IntRange) = getInt(key).also { require(it in range) }
    fun positions(key: String): ButtonLayout = buildMap {
        val positions = getJSONObject(key)
        for (group in TouchGroup.entries) {
            if (!positions.has(group.storageKey)) continue
            val value = positions.getJSONObject(group.storageKey)
            val x = value.getDouble("x").toFloat()
            val y = value.getDouble("y").toFloat()
            require(x in 0f..1f && y in 0f..1f)
            val pair = if (group == TouchGroup.Actions) ActionPair.restore(
                value.getDouble("dx").toFloat(), value.getDouble("dy").toFloat(), value.getBoolean("linked"),
            ) else ActionPair.Default
            put(group, ButtonPosition(x, y, value.integer("size", group.sizes), pair))
        }
    }
    fun custom(key: String): PadLayout? {
        if (!has(key)) return null
        return requireNotNull(PadLayout.decode(getString(key))) { "Cannot read the control layout." }
    }
    return TouchStyle(
        size = integer("size", 70..120), opacity = integer("opacity", 30..100),
        height = integer("height", -100..100), mirror = getBoolean("mirror"),
        haptics = getBoolean("haptics"), snap = getBoolean("snap"),
        diagonal = integer("diagonal", diagonalWidths),
        portrait = positions("portrait"), landscape = positions("landscape"),
        customPortrait = custom("customPortrait"), customLandscape = custom("customLandscape"),
    )
}
