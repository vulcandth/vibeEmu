package com.example.vibeemua

import androidx.compose.runtime.*
import kotlinx.coroutines.*
import org.json.JSONObject

internal fun interface CheatPort {
    fun request(message: String): String
}

internal data class CheatEntry(
    val name: String = "",
    val codes: String = "",
    val enabled: Boolean = true,
    val frames: Int? = null,
) {
    val validDuration get() = frames == null || frames in 1..999_999
    val title get() = name.ifBlank { codes.substringBefore('\n') }
    val caption: String? get() {
        val extra = codes.count { it == '\n' }
        val description = when {
            extra > 0 && name.isBlank() -> "${extra + 1} codes"
            extra > 0 -> "${codes.substringBefore('\n')}  +$extra"
            name.isNotBlank() -> codes
            else -> null
        }
        val duration = when (frames) {
            null -> return description
            1 -> "1 frame"
            else -> "$frames frames"
        }
        return if (description == null) duration else "$description · $duration"
    }
}

internal data class CheatDraft(val index: Int?, val entry: CheatEntry)
internal data class CheatCheck(val summary: String = "", val warning: String? = null, val error: String? = null)

/** The ViewModel retains the draft through rotation. Native code owns the
 * active list, validates the group and saves before changing any rules. */
internal class CheatSession(private val worker: CoroutineDispatcher, private val scope: CoroutineScope) {
    private var port: CheatPort? = null
    private var checkJob: Job? = null
    private var refreshOnCancel = false
    var entries by mutableStateOf(emptyList<CheatEntry>()); private set
    var enabled by mutableStateOf(true); private set
    var busy by mutableStateOf(false); private set
    var problem by mutableStateOf<String?>(null); private set
    var draft by mutableStateOf<CheatDraft?>(null); private set
    var check by mutableStateOf(CheatCheck()); private set
    val activeCount get() = if (enabled) entries.count { it.enabled } else 0

    fun open(game: CheatPort) {
        close()
        port = game
        submit("list")
    }

    fun close() {
        port = null
        busy = false
        enabled = true
        entries = emptyList()
        discardDraft()
    }

    fun reload() = submit("reload")
    // The core counts emulated frames. Fetch the result on pause only.
    fun refreshTimers() {
        if (enabled && draft == null && problem == null && entries.any { it.enabled && it.frames != null }) {
            submit("list")
        }
    }

    fun master(on: Boolean) = submit("master") { put("enabled", on) }
    fun toggle(index: Int, on: Boolean) = submit("toggle") { put("index", index).put("enabled", on) }

    fun edit(index: Int?) {
        if (busy) return
        discardDraft()
        draft = CheatDraft(index, if (index == null) CheatEntry() else entries[index])
        validate(draft!!.entry.codes)
    }

    fun change(entry: CheatEntry) {
        val old = draft ?: return
        if (busy) return
        problem = null
        draft = old.copy(entry = entry)
        if (old.entry.codes != entry.codes) validate(entry.codes)
    }

    fun leaveEditor() {
        if (busy) return
        val failed = refreshOnCancel
        discardDraft()
        if (failed) submit("list")
    }

    private fun discardDraft() {
        checkJob?.cancel()
        refreshOnCancel = false
        check = CheatCheck()
        draft = null
        problem = null
    }

    fun save() {
        val current = draft ?: return
        if (!current.entry.validDuration) return
        submit("save") {
            current.index?.let { put("index", it) }
            val entry = current.entry
            put("entry", JSONObject().put("name", entry.name).put("codes", entry.codes)
                .put("enabled", entry.enabled).put("frames", entry.frames))
        }
    }

    fun delete() {
        val index = draft?.index ?: return
        submit("delete") { put("index", index) }
    }

    private fun validate(codes: String) {
        checkJob?.cancel()
        check = CheatCheck()
        if (codes.isBlank()) return
        val game = port ?: return
        checkJob = scope.launch {
            delay(140)
            val result = request(game, JSONObject().put("op", "check").put("codes", codes))
            if (game === port && codes == draft?.entry?.codes) {
                check = CheatCheck(result.optString("summary"), result.text("warning"), result.text("error"))
            }
        }
    }

    private fun JSONObject.text(key: String) = if (isNull(key)) null else getString(key)

    private suspend fun request(game: CheatPort, input: JSONObject): JSONObject = try {
        withContext(worker) { JSONObject(game.request(input.toString())) }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        JSONObject().put("error", "Could not access cheats.")
    }

    private fun submit(op: String, fields: JSONObject.() -> Unit = {}) {
        val game = port ?: return
        if (busy) return
        busy = true
        problem = null
        val input = JSONObject().put("op", op).apply(fields)
        scope.launch {
            val reply = request(game, input)
            if (game !== port) return@launch
            busy = false
            problem = reply.text("error") ?: reply.text("problem")
            if (problem != null) {
                // The next keystroke clears the field error, but a stale list
                // still needs its Reload action when the draft is discarded.
                refreshOnCancel = draft != null
                return@launch
            }
            val list = reply.getJSONObject("list")
            val rows = list.getJSONArray("entries")
            enabled = list.getBoolean("enabled")
            entries = List(rows.length()) { i ->
                val row = rows.getJSONObject(i)
                CheatEntry(row.getString("name"), row.getString("codes"), row.getBoolean("enabled"),
                    row.optInt("frames").takeIf { it > 0 })
            }
            discardDraft()
        }
    }
}
