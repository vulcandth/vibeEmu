package com.example.vibeemua

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.runtime.*
import kotlinx.coroutines.*
import org.json.JSONObject
import java.io.File
import java.text.DateFormat
import java.util.Date

data class StateSlot(val id: Int, val label: String, val description: String, val available: Boolean,
                     val present: Boolean, val created: Long, val preview: Bitmap? = null) {
    val title: String get() = when (id) {
        11 -> "Quick save"
        12 -> "Before last load"
        else -> label
    }
    val date: String get() = if (created > 0) DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT)
        .format(Date(created * 1000)) else ""
}

private fun Emulator.stateSlots(reply: JSONObject): List<StateSlot> {
    val array = reply.optJSONArray("rows") ?: return emptyList()
    val pixels by lazy { IntArray(160 * 144) }
    return (0 until array.length()).map { index ->
        val row = array.getJSONObject(index)
        val id = row.getInt("slot")
        val available = row.getBoolean("available")
        val preview = if (available && statePreview(id, pixels))
            Bitmap.createBitmap(pixels, 160, 144, Bitmap.Config.ARGB_8888)
        else null
        StateSlot(id, row.getString("label"), row.getString("description"),
            available, row.getBoolean("present"), row.getLong("created_unix"), preview)
    }.sortedBy { if (it.id == 11) 0 else it.id }
}

internal fun suggestedState(rows: List<StateSlot>): StateSlot? = rows.filter { it.available && it.id != 12 }
    .sortedWith(compareByDescending<StateSlot> { it.created }.thenBy { if (it.id == 11) 0 else it.id }).firstOrNull()

internal fun Emulator.checkedState(root: File, operation: Int, slot: Int = 11, path: File? = null) =
    JSONObject(stateOperation(root.absolutePath, operation, slot, path?.absolutePath.orEmpty())).also {
        check(it.getBoolean("ok")) { it.getString("message") }
    }

internal enum class GameStart { Play, Boot, ChooseState }

internal class SessionSaveFailure(cause: Exception) : Exception("Could not save the session.", cause)

data class PreparedLaunch(val instance: GameInstance, val options: AppOptions, val candidate: Emulator,
                          val root: File, val settings: MachineSettingsStore, val rows: List<StateSlot>,
                          val resumed: Boolean, val resumeError: String?)
data class LaunchedGame(val instance: GameInstance, val options: AppOptions)
data class StateConfirmation(val operation: Int, val slot: StateSlot)
data class StateDocument(val instanceId: String, val generation: Long, val import: Boolean)

/** Owned by the activity ViewModel: JNI completions and picker results survive rotation. */
class SaveStateSession(private val emulator: Emulator, private val dispatcher: CoroutineDispatcher,
                       private val scope: CoroutineScope) {
    var busy by mutableStateOf(false); private set
    var preparing by mutableStateOf(false); private set
    var message by mutableStateOf(""); private set
    var rows by mutableStateOf<List<StateSlot>>(emptyList()); private set
    var prepared by mutableStateOf<PreparedLaunch?>(null); private set
    var launched by mutableStateOf<LaunchedGame?>(null); private set
    var error by mutableStateOf<String?>(null)
    var confirmation by mutableStateOf<StateConfirmation?>(null)
    var document by mutableStateOf<StateDocument?>(null); private set
    var completedLoad by mutableIntStateOf(0); private set
    var completedQuickSave by mutableIntStateOf(0); private set
    private var root: File? = null
    var instanceId by mutableStateOf<String?>(null); private set
    var hardcore by mutableStateOf(false); private set
    private var generation = 0L

    // Change ownership on the same worker as the native handle, before
    // dispatching UI updates. A queued lifecycle flush must never cross games.
    private var running: LastSession? = null

    fun bind(id: String, directory: File) {
        hardcore = emulator.hardcore()
        if (instanceId == id && root == directory) return
        check(!busy && document == null)
        generation++
        instanceId = id
        root = directory
        rows = emptyList()
        message = ""
    }

    internal fun prepare(context: Context, instance: GameInstance, options: AppOptions, settings: MachineSettingsStore,
                         start: GameStart = GameStart.Play) {
        if (busy || prepared != null || document != null) return
        val app = context.applicationContext
        busy = true
        preparing = true
        error = null
        emulator.setPaused(true)
        scope.launch {
            val candidate = Emulator().apply { setPaused(true) }
            var startImmediately = false
            try {
                val next = withContext(dispatcher) {
                    // Reloading the same game from System & Boot must read its latest save.
                    // When switching games the previous session has already been written.
                    if (running?.id == instance.id) check(emulator.saveRam()) { SAVE_FAILED }
                    val repository = GameInstancesRepository(app)
                    val session = repository.lastSession(instance.id)
                    val attempt = start != GameStart.Boot && options.saveSession && session.present
                    // Choose the mode before attaching cheats or loading any state.
                    // A restored machine stays in Casual even if sign-in happens later.
                    check(candidate.loadRomFromFile(repository.romFile(instance.id).absolutePath,
                        options.emulationMode, settings.readBootRoms(options), options.builtInBoot, options.revisions,
                        restoring = attempt || start == GameStart.ChooseState)) { "Could not open this game. Check the ROM, battery save and boot settings." }
                    // Resume and library slot selection happen before adoption.
                    candidate.setKeepClockRunningOnLoad(options.keepClockRunningOnLoad)
                    // When loading a manual slot from the library, the native
                    // Undo load slot should capture the last playable frame,
                    // not a freshly booted machine. Only the candidate changes
                    // until the player confirms a slot.
                    val failure = if (attempt) {
                        try { session.resume(candidate); null }
                        catch (e: Exception) { e.message ?: "This session is unavailable." }
                    } else null
                    val directory = repository.stateDirectory(instance.id)
                    val slots = candidate.stateSlots(candidate.checkedState(directory, 0))
                    // An unreadable automatic session must not prevent the
                    // player from explicitly choosing a valid manual state.
                    PreparedLaunch(instance, options, candidate, directory, settings, slots,
                        attempt && failure == null, failure.takeIf { start == GameStart.Play })
                }
                prepared = next
                startImmediately = start != GameStart.ChooseState && next.resumeError == null
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) { error = e.message ?: "Cannot prepare game" }
            finally {
                if (prepared?.candidate !== candidate) candidate.close(save = false)
                busy = false
                preparing = false
            }
            if (startImmediately) finishLaunch(app, null)
        }
    }

    fun cancelLaunch() {
        if (busy) return
        prepared?.candidate?.close(save = false)
        prepared = null
        error = null
    }

    fun finishLaunch(context: Context, slot: Int?) {
        val next = prepared ?: return
        if (busy) return
        busy = true
        error = null
        val app = context.applicationContext
        scope.launch {
            var restored = false
            try {
                val currentRows = withContext(dispatcher) {
                    // Revalidate on load: a file may have disappeared or changed since listing.
                    val slots = if (slot != null) {
                        val reply = next.candidate.checkedState(next.root, 2, slot)
                        restored = true
                        next.candidate.stateSlots(reply)
                    } else next.rows
                    val repository = GameInstancesRepository(app)
                    val session = repository.lastSession(next.instance.id)
                    next.settings.commit()
                    if (slot != null || !next.resumed) session.retire()
                    emulator.adoptPrepared(next.candidate)
                    running = session
                    runCatching { repository.markPlayed(next.instance.id) }
                    slots
                }
                generation++
                instanceId = next.instance.id
                hardcore = emulator.hardcore()
                root = next.root
                // The app owns these files. Reuse the validated rows and previews until
                // an operation changes them, instead of blocking every trip to Pause.
                rows = currentRows
                message = ""
                prepared = null
                launched = LaunchedGame(next.instance, next.options)
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                error = e.message ?: "Cannot launch game"
                // A failed settings write can follow a successful state restore.
                // Do not offer that mutated machine as a fresh battery-only launch.
                if (restored || slot == null) {
                    next.candidate.close(save = false)
                    prepared = null
                }
            }
            finally { busy = false }
        }
    }

    fun consumeLaunch() { launched = null }
    fun clearMessage() { message = "" }

    /** Run on the emulation worker. No frame may separate the battery and
     * snapshot writes. Only a failed session write can be waived by the player. */
    internal fun checkpoint(id: String, saveSession: Boolean, close: Boolean = false): Boolean {
        val session = running?.takeIf { it.id == id } ?: return false
        check(emulator.saveRam()) { SAVE_FAILED }
        if (saveSession) {
            try { session.save(emulator) }
            catch (error: Exception) { throw SessionSaveFailure(error) }
        } else session.retire()
        if (close) {
            // A second battery flush could change the recorded RTC timestamp.
            emulator.close(save = false)
            running = null
        }
        return true
    }

    /** A native player may be loaded without a library entry. Reset it in
     * either case and retire only the session belonging to this machine. */
    internal fun reset() {
        running?.retire()
        emulator.reset()
    }

    internal fun returnedToLibrary() {
        generation++
        root = null
        rows = emptyList()
        confirmation = null
        launched = null
        message = ""
        instanceId = null
        hardcore = false
    }

    private companion object {
        const val SAVE_FAILED = "Could not write the in-game save. Check storage and try again. Your game is still open."
    }

    // Retire the automatic checkpoint before changing the active machine.
    // A failed load retains both the old session and its in-game save.
    private fun restore(action: () -> JSONObject) = running?.replacing(action) ?: action()

    fun refresh() = operate(0)

    fun request(operation: Int, slot: StateSlot, quick: Boolean = false) {
        if (busy || document != null || (hardcore && operation != 1)) return
        if (operation == 2 || slot.present) confirmation = StateConfirmation(operation, slot)
        else operate(operation, slot.id, quick)
    }

    fun operate(operation: Int, slot: Int = 11, quick: Boolean = false) {
        val directory = root ?: return
        if (busy || document != null || (hardcore && operation != 0 && operation != 1)) return
        busy = true
        confirmation = null
        scope.launch {
            try {
                rows = withContext(dispatcher) {
                    val reply = if (operation == 2) restore { emulator.checkedState(directory, operation, slot) }
                        else emulator.checkedState(directory, operation, slot)
                    emulator.stateSlots(reply)
                }
                message = when (operation) {
                    1 -> if (slot == 11) "Quick save complete." else "Saved to slot $slot."
                    2 -> "State restored. Undo load is available in Save states."
                    else -> ""
                }
                if (operation == 2) completedLoad++
                if (operation == 1 && quick) completedQuickSave++
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) { message = e.message ?: "State operation failed" }
            finally { busy = false }
        }
    }

    fun beginDocument(import: Boolean): Boolean {
        if (busy || document != null || instanceId == null || (import && hardcore)) return false
        document = StateDocument(instanceId!!, generation, import)
        return true
    }

    fun documentUnavailable(reason: String) {
        document = null
        message = reason
    }

    fun completeDocument(context: Context, uri: Uri?) {
        val ticket = document ?: return
        document = null
        if (ticket.import && hardcore) return
        if (uri == null) { message = if (ticket.import) "Import canceled." else "Export canceled."; return }
        if (ticket.instanceId != instanceId || ticket.generation != generation) {
            message = "The game changed. Open the document again for this game."; return
        }
        val directory = root ?: return
        val app = context.applicationContext
        busy = true
        scope.launch {
            try {
                rows = withContext(dispatcher) {
                    val temp = File.createTempFile("save-state-", ".vstate", app.cacheDir)
                    try {
                        val reply = if (ticket.import) {
                            app.openDocument(uri).use { input ->
                                temp.outputStream().use { output -> input.copyLimited(output, 16 * 1024 * 1024) }
                            }
                            restore { emulator.checkedState(directory, 3, path = temp) }
                        } else {
                            val result = emulator.checkedState(directory, 4, path = temp)
                            app.contentResolver.openOutputStream(uri, "wt")?.use { output -> temp.inputStream().use { it.copyTo(output) } }
                                ?: error("Cannot write state document")
                            result
                        }
                        emulator.stateSlots(reply)
                    } finally { temp.delete() }
                }
                message = if (ticket.import) "Imported state restored. Undo load is available in Save states." else "Current state exported."
                if (ticket.import) completedLoad++
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) { message = e.message ?: "Document operation failed" }
            finally { busy = false }
        }
    }

    fun close() { prepared?.candidate?.close(save = false); prepared = null }
}
