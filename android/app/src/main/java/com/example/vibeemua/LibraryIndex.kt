package com.example.vibeemua

import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Keep the existing file layout and keys so upgrades retain names, stars and saves. */
internal class LibraryIndex(private val directory: File) {
    private val file = File(directory, "instances.json")
    private val interrupted = File(directory, "instances.json.tmp")

    private fun JSONObject.optionalTime(key: String): Long? = if (isNull(key)) null else getLong(key)

    fun read(): List<GameInstance> {
        val source = when {
            file.exists() -> file
            // Older installations could exit between deletion and rename.
            interrupted.exists() -> interrupted
            else -> return emptyList()
        }
        try {
            val array = JSONArray(source.readText())
            val seen = mutableSetOf<String>()
            return List(array.length()) { index ->
                val item = array.getJSONObject(index)
                val id = item.getString("id")
                require(validId(id) && seen.add(id))
                GameInstance(
                    id = id,
                    nickname = item.getString("nickname").ifBlank { error("Missing game name") },
                    romDisplayName = item.getString("romDisplayName").ifBlank { "rom.gb" },
                    createdAtMillis = item.optLong("createdAtMillis"),
                    lastSavExportMillis = item.optionalTime("lastSavExportMillis"),
                    favorite = item.optBoolean("favorite"),
                    lastPlayedMillis = item.optionalTime("lastPlayedMillis"),
                    demo = item.optBoolean("demo"),
                    features = item.optJSONObject("features")?.let(::features),
                )
            }
        } catch (error: Exception) {
            throw IllegalStateException("Your library index could not be read. Your games and saves are still on this device.", error)
        }
    }

    fun write(games: List<GameInstance>) {
        check(directory.isDirectory || directory.mkdirs()) { "Could not open library storage." }
        val array = JSONArray()
        games.forEach { game ->
            array.put(JSONObject().apply {
                put("id", game.id)
                put("nickname", game.nickname)
                put("romDisplayName", game.romDisplayName)
                put("createdAtMillis", game.createdAtMillis)
                put("favorite", game.favorite)
                put("lastPlayedMillis", game.lastPlayedMillis)
                put("lastSavExportMillis", game.lastSavExportMillis)
                put("demo", game.demo)
                game.features?.let { features ->
                    put("features", JSONObject()
                        .put("title", features.title).put("cgb", features.color).put("sgb", features.superGameBoy)
                        .put("battery", features.battery).put("rtc", features.clock).put("ram", features.ramBytes))
                }
            })
        }
        file.replaceContents { it.write(array.toString().toByteArray()) }
        interrupted.delete()
    }

    companion object {
        private val safeId = Regex("[a-zA-Z0-9_-]+")
        fun validId(id: String) = id.matches(safeId)

        fun features(data: JSONObject) = CartridgeFeatures(
            data.getString("title"), data.getBoolean("cgb"), data.getBoolean("sgb"),
            data.getBoolean("battery"), data.getBoolean("rtc"), data.getInt("ram"),
        )
    }
}
