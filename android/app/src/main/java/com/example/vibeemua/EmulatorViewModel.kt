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
    Library, Play, Pause, States, Cheats, Screenshot, Prints, Achievements, Settings, About, Licenses, Notices,
}

internal data class CloseGame(val next: GameInstance?, val reason: String)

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
    internal val cheats = CheatSession(emuDispatcher, viewModelScope)
    private val settings = MachineSettingsStore(app.filesDir)
    private val prefs = OptionsRepository(app)
    internal var machine by mutableStateOf(readSettings())
        private set
    val options get() = machine.options
    internal var showRecovery by mutableStateOf(false)
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
    internal var closeGame by mutableStateOf<CloseGame?>(null)
    internal val statesAllowed get() = options.attachment == null && !link.status.active
    private val saveSession get() = options.saveSession && statesAllowed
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

    fun toggleSound() = changeOptions(options.copy(soundEnabled = !options.soundEnabled))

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
        emulator.fastForwardAudio = current.fastForwardAudio
        emulator.cgbColors = current.cgbColors
        if (!emulator.isReady()) return
        if (current.keepClockRunningOnLoad != previous?.keepClockRunningOnLoad)
            emulator.setKeepClockRunningOnLoad(current.keepClockRunningOnLoad)
        val paletteChanged = current.dmgPalette != previous?.dmgPalette
        val borderChanged = current.showSgbBorder != previous?.showSgbBorder
        if (paletteChanged) emulator.setDmgPalette(current.dmgPalette)
        if (borderChanged) emulator.setShowBorder(current.showSgbBorder)
        if (previous != null && (borderChanged || paletteChanged || current.cgbColors != previous.cgbColors)) {
            // Paused previews and the layout editor need the updated picture before the next frame.
            viewModelScope.launch(emuDispatcher) { display.refresh(emulator) }
        }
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

    internal fun open(instance: GameInstance, start: GameStart = GameStart.Play) {
        if (busy || states.busy) return
        when {
            machine.unreadable -> showRecovery = true
            game != null && game?.id != instance.id -> leave(instance)
            else -> states.prepare(app, instance, options, settings, start)
        }
    }

    fun started(next: LaunchedGame) {
        if (states.hardcore) cheats.close() else cheats.open(emulator.cheatPort())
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
        cheats.close()
        achievements.detach()
        link.forget()
        game = null
        boost = false
        appliedDevice = null
        page = Destination.Library
    }

    fun reset() = worker {
        withContext(emuDispatcher) { states.reset() }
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
        if (busy || states.preparing || states.prepared != null) return
        val capture = saveSession
        viewModelScope.launch {
            try {
                // Android may clear this ViewModel as soon as onPause returns.
                // Finish the queued checkpoint ahead of the native close.
                withContext(emuDispatcher + NonCancellable) {
                    if (states.checkpoint(id, capture) && preview) storePreview(id)
                }
            } catch (cancel: CancellationException) { throw cancel }
            catch (_: SessionSaveFailure) {
                // Retry before leaving. A periodic checkpoint must not interrupt play.
            } catch (e: Exception) {
                if (game?.id == id) error = e.message ?: "Could not save the game."
            }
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

    fun returnToLibrary() = leave(null)

    internal fun confirmClose(choice: CloseGame) {
        if (choice !== closeGame) return
        closeGame = null
        leave(choice.next, discard = true)
    }

    /** Use the same exit policy for the pause menu and Android's Open with.
     * A declined or failed write keeps the running machine available. */
    private fun leave(next: GameInstance?, discard: Boolean = false) {
        if (states.busy || busy || states.prepared != null || states.document != null) return
        val id = states.instanceId ?: return
        val capture = saveSession && !discard
        if (!capture && !discard) {
            closeGame = CloseGame(next, when {
                link.status.active -> "This will disconnect the link."
                !statesAllowed -> "Save states are unavailable with this accessory."
                else -> "Automatic session saving is off."
            })
            return
        }
        emulator.setPaused(true)
        worker {
            try {
                withContext(emuDispatcher) {
                    storePreview(id)
                    check(states.checkpoint(id, capture, close = next == null)) { "The game changed." }
                }
                if (next == null) states.returnedToLibrary()
                else states.prepare(app, next, options, settings)
            } catch (_: SessionSaveFailure) {
                closeGame = CloseGame(next, "Couldn’t save this session. Check free space and try again.")
            }
        }
    }

    override fun onCleared() {
        achievements.close()
        link.forget()
        states.close()
        emuDispatcher.executor.execute { emulator.close() }
        emuDispatcher.close()
    }
}

internal fun Emulator.snapshot(colors: CgbColors = cgbColors): Bitmap? {
    val pixels = IntArray(FrameSize.MAX_PIXELS)
    val size = copyFrame(pixels, colors) ?: return null
    return Bitmap.createBitmap(pixels, size.width, size.height, Bitmap.Config.ARGB_8888)
}
