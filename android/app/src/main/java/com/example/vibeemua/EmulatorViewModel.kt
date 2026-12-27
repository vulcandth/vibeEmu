package com.example.vibeemua

import android.app.Application
import android.graphics.Bitmap
import androidx.compose.runtime.*
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.*
import java.io.File
import java.util.concurrent.Executors

internal enum class Destination {
    Library, Play, Pause, States, Screenshot, Prints, Achievements, Settings, About, Licenses, Notices,
}

/** One loaded game per Activity task. The emulator, file jobs and navigation
 * survive configuration changes. A cold start always returns to the library. */
class EmulatorViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application
    val emulator = Emulator()
    val emuDispatcher: ExecutorCoroutineDispatcher = Executors
        .newSingleThreadExecutor { r -> Thread(null, r, "EmuThread", 8L * 1024 * 1024).apply { isDaemon = true } }
        .asCoroutineDispatcher()

    internal val updates = AndroidUpdates(application.getSharedPreferences("vibeEmuA_updates", Application.MODE_PRIVATE))
    internal val achievements = AchievementSession(emulator::achievementPort, emuDispatcher, viewModelScope,
        DeviceAchievementStore(app.noBackupFilesDir))
    internal val link = LinkSession(emulator, emuDispatcher, viewModelScope)
    val states = SaveStateSession(emulator, emuDispatcher, viewModelScope)
    private val settings = MachineSettingsStore(app.filesDir)
    private val prefs = OptionsRepository(app)
    internal var machine by mutableStateOf(readSettings())
        private set
    val options get() = machine.options
    internal var showRecovery by mutableStateOf(false)
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
    var game by mutableStateOf<GameInstance?>(null)
        private set
    internal var page by mutableStateOf(Destination.Library)
    internal var boost by mutableStateOf(false)
    internal val display = PlayerDisplay()
    // Null represents a detached port. Editing endpoints while detached
    // should never launch a native operation.
    private var appliedDevice: Attachment? = null

    private fun readSettings(): MachineProfile {
        val defaults = prefs.load()
        return try { settings.profile(defaults) }
        catch (_: Exception) { MachineProfile(defaults, unreadable = true) }
    }

    internal fun showSettings() {
        if (machine.unreadable) showRecovery = true else page = Destination.Settings
    }

    internal fun recoverSettings() {
        showRecovery = false
        try {
            machine = settings.recover(options)
            prefs.save(options)
            page = Destination.Settings
        } catch (e: Exception) { error = e.message ?: "Could not recover startup settings." }
    }

    fun changeOptions(next: AppOptions) {
        try {
            val changed = settings.stage(options, next)
            store(next, changed)
        } catch (e: Exception) { error = e.message ?: "Could not save settings." }
    }

    private fun store(next: AppOptions, refresh: Boolean = false) {
        val previous = options
        machine = if (refresh) settings.profile(next) else machine.copy(options = next)
        prefs.save(options, previous)
        applyRuntimeOptions(previous)
    }

    fun importBoot(mode: BootRomMode, data: ByteArray?) {
        store(settings.stageBoot(options, mode, data), refresh = true)
    }

    fun discardSettings() {
        try { store(settings.discard(options), refresh = true) }
        catch (e: Exception) { error = e.message ?: "Could not discard changes." }
    }

    private fun applyRuntimeOptions(previous: AppOptions? = null) {
        val current = options
        emulator.outputVolume = if (current.soundEnabled) current.volume else 0
        emulator.monoOutput = current.mono
        if (!emulator.isReady()) return
        if (current.dmgPalette != previous?.dmgPalette) emulator.setDmgPalette(current.dmgPalette)
        if (current.showSgbBorder != previous?.showSgbBorder) emulator.setShowBorder(current.showSgbBorder)
        if (options.attachment != appliedDevice) worker()
    }

    /** Keep the worker busy until the native port matches the latest choice.
     * Re-read the request on the main thread after every suspension. */
    private suspend fun syncPeripheral() {
        while (emulator.isReady()) {
            val target = options.attachment
            if (appliedDevice == target) return
            if (target != null && link.status.active) link.disconnect()
            val connected = withContext(emuDispatcher) { emulator.attach(target, app.filesDir) }
            appliedDevice = if (connected) target else null
            if (target != null && !connected && target == options.attachment) {
                // A superseded failure must not erase a newer selection.
                val previous = options
                machine = machine.copy(options = options.copy(serialPeripheral = SerialPeripheral.None))
                prefs.save(options, previous)
                error = when (target) {
                    Attachment.Printer -> "Could not open the print folder. Check available storage."
                    is Attachment.Mobile -> "Could not connect the Mobile Adapter. Check the IP addresses and ports."
                }
            }
        }
    }

    private fun worker(action: suspend () -> Unit = {}) {
        if (busy) return
        busy = true
        viewModelScope.launch {
            try {
                action()
                syncPeripheral()
            }
            catch (cancel: CancellationException) { throw cancel }
            catch (e: Exception) { error = e.message ?: "Could not complete this action." }
            finally { busy = false }
        }
    }

    internal fun startLink(listen: Boolean, endpoint: LinkEndpoint) {
        if (!emulator.isReady() || states.busy || states.prepared != null || states.document != null ||
            options.attachment != null || link.status.active) return
        worker {
            val four = options.serialPeripheral == SerialPeripheral.FourPlayer
            store(if (four) options.copy(room = endpoint) else
                options.copy(link = endpoint, serialPeripheral = SerialPeripheral.LinkCable))
            link.start(listen, endpoint, four)
        }
    }

    internal fun disconnectLink() = worker { link.disconnect() }

    fun open(instance: GameInstance) {
        if (machine.unreadable) showRecovery = true
        else if (!busy) states.prepare(app, instance, options, settings)
    }

    fun started(next: LaunchedGame) {
        achievements.opened()
        link.forget()
        game = next.instance
        boost = false
        machine = machine.copy(pending = false)
        appliedDevice = null
        applyRuntimeOptions()
        page = Destination.Play
        states.consumeLaunch()
    }

    fun closed() {
        achievements.detach()
        link.forget()
        game = null
        boost = false
        appliedDevice = null
        page = Destination.Library
    }

    fun reset() = worker {
        withContext(emuDispatcher) { emulator.reset() }
        if (appliedDevice == Attachment.Printer) appliedDevice = null
        link.forget()
        boost = false
        page = Destination.Play
    }

    fun releaseButtons() {
        viewModelScope.launch(emuDispatcher) {
            for (player in 0..3) emulator.updateInput(0xff, player)
        }
    }

    /** Flush on the same serial worker as loads and file operations. */
    fun flush(preview: Boolean = true) {
        val id = states.instanceId ?: return
        viewModelScope.launch {
            val success = withContext(emuDispatcher) {
                if (states.instanceId != id || !emulator.isReady()) return@withContext true
                val saved = emulator.saveRam()
                if (preview) storePreview(id)
                saved
            }
            if (!success) error = "Could not write the battery save. Check available storage and try again."
        }
    }

    private fun storePreview(id: String) {
        // Thumbnails are optional. An unwritable image must never block a battery save.
        try {
            val image = emulator.snapshot() ?: return
            GameInstancesRepository(app).previewFile(id).replaceContents { output ->
                check(image.compress(Bitmap.CompressFormat.PNG, 100, output))
            }
        } catch (_: Exception) { /* Fall back to the cartridge label. */ }
    }

    fun returnToLibrary() {
        if (states.busy || busy) return
        val id = states.instanceId ?: return
        worker {
            withContext(emuDispatcher) { storePreview(id) }
            states.returnToLibrary()
        }
    }

    override fun onCleared() {
        achievements.close()
        link.forget()
        states.close()
        emulator.close()
        emuDispatcher.close()
    }
}

internal fun Emulator.snapshot(): Bitmap? {
    val pixels = IntArray(FrameSize.MAX_PIXELS)
    val size = copyFrame(pixels) ?: return null
    return Bitmap.createBitmap(pixels, size.width, size.height, Bitmap.Config.ARGB_8888)
}
