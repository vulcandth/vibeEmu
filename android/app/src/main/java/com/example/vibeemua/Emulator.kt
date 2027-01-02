package com.example.vibeemua

import android.os.SystemClock

// IDs are persisted and passed to JNI; never renumber existing entries.
enum class EmulationMode(val nativeId: Int, val label: String) {
    Auto(0, "Game Boy or GBC (no SGB)"),
    ForceDmg(1, "Force DMG"),
    ForceCgb(2, "Force CGB"),
    ForceMgb(3, "Force MGB"),
    ForceSgb(4, "Force SGB"),
    ForceSgb2(5, "Force SGB2"),
    ForceAgb0(6, "Force AGB0"),
    ForceAgb(7, "Force AGB"),
    CgbSgb(8, "SGB + GBC"),
    CgbInitialBorder(9, "GBC + initial SGB border"),
    AutoPreferCgb(10, "Automatic, prefer GBC"),
    AutoPreferSgb(11, "Automatic, prefer SGB"),
}

/** Persisted indices match the desktop's revision selectors. Preserve the
 * Android player's historical DMG-C and CGB-E defaults for old save states. */
data class HardwareRevisions(val dmg: Int = DEFAULT_DMG, val cgb: Int = DEFAULT_CGB) {
    init {
        require(dmg in 0..DEFAULT_DMG && cgb in 0..DEFAULT_CGB) { "Unknown hardware revision" }
    }

    companion object {
        const val DEFAULT_DMG = 3
        const val DEFAULT_CGB = 5
        fun label(index: Int) = if (index == 0) "0" else ('A' + (index - 1)).toString()
    }
}

enum class BootRomMode(val nativeId: Int, val label: String, val color: Boolean = false) {
    Dmg(0, "DMG"), Cgb(1, "CGB", true), Mgb(2, "MGB"),
    Sgb(3, "SGB"), Sgb2(4, "SGB2"), Agb0(5, "AGB0", true), Agb(6, "AGB", true);

    val fileName: String get() = "bootrom_${name.lowercase()}.bin"
    val preferenceKey: String get() = "${name.lowercase()}_bootrom_enabled"
    fun acceptsSize(size: Int): Boolean = if (color) size == 0x800 || size == 0x900 else size == 0x100
}

data class FrameSize(val width: Int, val height: Int) {
    val aspect: Float get() = width.toFloat() / height
    companion object {
        const val MAX_PIXELS = 256 * 224
        internal val LCD = FrameSize(160, 144)
        internal val BORDERED = FrameSize(256, 224)
        fun fromPacked(value: Int): FrameSize? {
            return when (value) {
                (LCD.width shl 16) or LCD.height -> LCD
                (BORDERED.width shl 16) or BORDERED.height -> BORDERED
                else -> null
            }
        }
    }
}

class NativeBridge {
    companion object {
        init {
            System.loadLibrary("vibe_emu_android")
        }
    }

    external fun validateMobile(settings: String): String?
    external fun inspectCartridge(rom: String, save: String): String?
    external fun statePreview(handle: Long, slot: Int, buffer: IntArray): Boolean
    external fun stateOperation(handle: Long, root: String, operation: Int, slot: Int, path: String): String?
    external fun cheatOperation(handle: Long, request: String): String?

    external fun create(emulationMode: Int): Long
    external fun destroy(handle: Long)
    external fun discard(handle: Long)
    external fun loadRom(handle: Long, rom: ByteArray): Boolean
    external fun loadRomFile(handle: Long, path: String, restoring: Boolean): Boolean
    external fun hardcore(handle: Long): Boolean
    external fun runFrame(
        handle: Long, buffer: IntArray, speed: Int = 100,
        audio: Int = FastForwardAudio.KeepPitch.nativeId, colors: Int = CgbColors.Unfiltered.nativeId,
    ): Int
    /** False when the frame did not finish, including a pending link reply. */
    external fun advanceFrame(handle: Long, speed: Int = 100, audio: Int = FastForwardAudio.KeepPitch.nativeId): Boolean
    external fun copyFrame(handle: Long, buffer: IntArray, colors: Int = CgbColors.Unfiltered.nativeId): Int
    external fun hasRumble(handle: Long): Boolean
    external fun takeRumble(handle: Long): Int
    external fun usesTilt(handle: Long): Boolean
    external fun setTilt(handle: Long, x: Float, y: Float)
    external fun setInput(handle: Long, state: Int)
    external fun setPlayerInput(handle: Long, player: Int, state: Int)
    external fun setShowBorder(handle: Long, show: Boolean)
    external fun clockHz(handle: Long): Int
    external fun troubleshooting(handle: Long, version: String, api: Int): String?
    external fun sgbHost(handle: Long): Boolean
    external fun reset(handle: Long)
    external fun advanceCartridgeClock(handle: Long, elapsedMs: Long)
    external fun setKeepClockRunningOnLoad(handle: Long, enabled: Boolean)
    external fun drainAudio(handle: Long, buffer: ShortArray): Int
    external fun saveRam(handle: Long): Boolean

    external fun dmgPalette(choice: Int, light: Int, dark: Int): IntArray?
    external fun setDmgPalette(handle: Long, colors: IntArray): Boolean

    external fun setRevisions(handle: Long, dmg: Int, cgb: Int): Boolean
    external fun setBuiltInBoot(handle: Long, enabled: Boolean)
    external fun setBootRom(handle: Long, mode: Int, data: ByteArray): Boolean
    external fun clearBootRom(handle: Long, mode: Int)

    external fun startLink(handle: Long, listen: Boolean, host: String, port: Int, four: Boolean = false): Boolean
    external fun pollLink(handle: Long, paused: Boolean): LinkStatus?
    external fun disconnectLink(handle: Long)

    external fun mobilePhoneNumber(handle: Long): String?
    external fun enableMobileAdapter(handle: Long, configPath: String, settings: String): Boolean
    external fun signInAchievements(handle: Long, username: String, password: String): Boolean
    external fun resumeAchievements(handle: Long, token: ByteArray): Boolean
    external fun takeAchievementToken(handle: Long): ByteArray?
    external fun signOutAchievements(handle: Long)
    external fun idleAchievements(handle: Long)
    external fun achievements(handle: Long): String?
    external fun pollAchievementNotice(handle: Long): String?
    external fun achievementBadge(filename: String): IntArray?
    external fun enablePrinter(handle: Long, folder: String): Boolean
    external fun detachPeripheral(handle: Long)
    external fun pollPrinter(handle: Long): String?
    external fun printOperation(folder: String, operation: Int, id: Long): String?
    external fun printPng(folder: String, id: Long): ByteArray?
}

class Emulator(
    private val native: NativeBridge = NativeBridge(),
    private val elapsedRealtime: () -> Long = SystemClock::elapsedRealtime,
) {
    @Volatile var outputVolume: Int = 100
    @Volatile var monoOutput: Boolean = false
    @Volatile var cgbColors: CgbColors = CgbColors.Unfiltered
    @Volatile var speedPercent: Int = 100
    @Volatile var fastForwardAudio: FastForwardAudio = FastForwardAudio.KeepPitch
    // Native audio uses zero for unlimited speed and -1 for silent play.
    internal val audioSpeed: Int
        get() = playbackAudioSpeed(speedPercent, outputVolume, fastForwardAudio)
    @Volatile private var handle: Long = 0
    @Volatile private var romLoaded: Boolean = false
    @Volatile internal var tilt: CartridgeTilt? = null
        private set
    @Volatile var isSgbHost: Boolean = false
        private set
    @Volatile var frameDurationNs: Long = 70_224_000_000_000L / 4_194_304L
        private set

    private val nativeLock = Any()
    // A second write after a lifecycle checkpoint would update the host
    // timestamp inside an RTC save and invalidate the session we just wrote.
    // Only access this flag under nativeLock.
    private var batteryFlushed = false

    @Volatile
    private var paused: Boolean = false

    @Volatile private var foreground: Boolean = true

    // Pause and loss of focus can overlap. Account for their union once,
    // including deep sleep, without sampling the host clock during play.
    private var pausedAt: Long? = null

    private fun syncPausedClock() {
        if (!isReady()) return
        val now = elapsedRealtime()
        pausedAt?.let { start ->
            if (now > start) native.advanceCartridgeClock(handle, now - start)
        }
        pausedAt = if (isPaused()) now else null
    }

    fun stateOperation(root: String, operation: Int, slot: Int = 11, path: String = ""): String = synchronized(nativeLock) {
        check(isReady()) { "No game loaded" }
        // Include any time spent in the menu in the saved or undo clock.
        if (operation != 0) syncPausedClock()
        if (operation == 2 || operation == 3) batteryFlushed = false
        native.stateOperation(handle, root, operation, slot, path) ?: error("State operation failed")
    }

    /** Bind queued edits to this game even if another cartridge replaces it. */
    internal fun cheatPort(): CheatPort = synchronized(nativeLock) {
        // The native registry never reuses an ID, even after a close.
        val game = handle
        CheatPort { request ->
            synchronized(nativeLock) {
                check(game == handle && isReady()) { "The game changed. Reopen Cheats." }
                native.cheatOperation(game, request) ?: error("Could not access cheats.")
            }
        }
    }

    internal fun statePreview(slot: Int, buffer: IntArray): Boolean = synchronized(nativeLock) {
        isReady() && native.statePreview(handle, slot, buffer)
    }

    fun isReady(): Boolean = handle != 0L && romLoaded

    internal fun hardcore() = synchronized(nativeLock) { isReady() && native.hardcore(handle) }

    fun isPaused(): Boolean = paused || !foreground

    fun setForeground(foreground: Boolean) = synchronized(nativeLock) {
        val wasPaused = isPaused()
        this.foreground = foreground
        if (isPaused() != wasPaused) syncPausedClock()
    }

    fun setPaused(paused: Boolean) = synchronized(nativeLock) {
        val wasPaused = isPaused()
        this.paused = paused
        if (isPaused() != wasPaused) syncPausedClock()
    }

    fun loadRomFromFile(
        path: String,
        emulationMode: EmulationMode,
        bootRoms: Map<BootRomMode, ByteArray>,
        builtInBoot: Boolean = false,
        revisions: HardwareRevisions = HardwareRevisions(),
        restoring: Boolean = false,
        beforeSwap: () -> Unit = {},
    ): Boolean {
        synchronized(nativeLock) {
            // Flush before the candidate reads the same cartridge's battery save.
            if (!saveRam()) return false
            val candidate = native.create(emulationMode.nativeId)
            if (candidate == 0L) return false
            var installed = false
            try {
                if (!native.setRevisions(candidate, revisions.dmg, revisions.cgb)) return false
                native.setBuiltInBoot(candidate, builtInBoot)
                for ((mode, bytes) in bootRoms) {
                    if (!native.setBootRom(candidate, mode.nativeId, bytes)) return false
                }
                if (!native.loadRomFile(candidate, path, restoring)) return false
                val nextHost = native.sgbHost(candidate)
                val nextTilt = if (native.usesTilt(candidate)) CartridgeTilt() else null
                val nextDuration = 70_224_000_000_000L / native.clockHz(candidate)
                beforeSwap()
                if (handle != 0L) native.discard(handle)
                handle = candidate
                batteryFlushed = false
                installed = true
                romLoaded = true
                pausedAt = if (isPaused()) elapsedRealtime() else null
                isSgbHost = nextHost
                tilt = nextTilt
                frameDurationNs = nextDuration
                return true
            } finally {
                if (!installed) native.discard(candidate)
            }
        }
    }

    fun setDmgPalette(palette: DmgPalette) {
        val colors = palette.colors()
        synchronized(nativeLock) {
            if (handle != 0L) check(native.setDmgPalette(handle, colors))
        }
    }

    fun setBootRom(mode: BootRomMode, data: ByteArray) {
        synchronized(nativeLock) {
            if (handle != 0L) {
                native.setBootRom(handle, mode.nativeId, data)
            }
        }
    }

    fun clearBootRom(mode: BootRomMode) {
        synchronized(nativeLock) {
            if (handle != 0L) {
                native.clearBootRom(handle, mode.nativeId)
            }
        }
    }

    fun copyFrame(out: IntArray, colors: CgbColors = cgbColors): FrameSize? = synchronized(nativeLock) {
        if (isReady()) FrameSize.fromPacked(native.copyFrame(handle, out, colors.nativeId)) else null
    }

    internal fun hasRumble() = synchronized(nativeLock) { isReady() && native.hasRumble(handle) }

    internal fun takeRumble() = synchronized(nativeLock) {
        if (isReady()) native.takeRumble(handle) else 0
    }

    private fun sampleMotion() {
        tilt?.latest?.let { native.setTilt(handle, it.x, it.y) }
    }

    fun renderFrame(out: IntArray): FrameSize? {
        if (!isReady() || isPaused()) return null
        synchronized(nativeLock) {
            if (!isReady() || isPaused()) return null
            batteryFlushed = false
            sampleMotion()
            return FrameSize.fromPacked(native.runFrame(handle, out, audioSpeed, fastForwardAudio.nativeId, cgbColors.nativeId))
        }
    }

    /** Skip only the display copy while catching up or fast-forwarding. */
    internal fun advanceFrame(): Boolean = synchronized(nativeLock) {
        if (!isReady() || isPaused()) return false
        batteryFlushed = false
        sampleMotion()
        native.advanceFrame(handle, audioSpeed, fastForwardAudio.nativeId)
    }

    fun updateInput(state: Int, player: Int = 0) {
        if (!isReady()) return
        synchronized(nativeLock) {
            if (handle != 0L) {
                native.setPlayerInput(handle, player, state)
            }
        }
    }

    fun setKeepClockRunningOnLoad(enabled: Boolean) = synchronized(nativeLock) {
        if (isReady()) native.setKeepClockRunningOnLoad(handle, enabled)
    }

    fun setShowBorder(show: Boolean) {
        synchronized(nativeLock) {
            if (handle != 0L) native.setShowBorder(handle, show)
        }
    }

    fun reset() {
        if (!isReady()) return
        synchronized(nativeLock) {
            if (handle != 0L) {
                syncPausedClock()
                batteryFlushed = false
                native.reset(handle)
            }
        }
    }

    /** The previous machine was flushed before preparing the candidate.
     * Another write here could overwrite the selected save state's battery. */
    fun adoptPrepared(candidate: Emulator) = synchronized(nativeLock) {
        synchronized(candidate.nativeLock) {
            check(candidate.isReady()) { "Prepared game is no longer available" }
            candidate.syncPausedClock()
            if (handle != 0L) native.discard(handle)
            handle = candidate.handle
            pausedAt = if (isPaused()) elapsedRealtime() else null
            batteryFlushed = false
            romLoaded = true
            isSgbHost = candidate.isSgbHost
            tilt = candidate.tilt
            candidate.tilt = null
            frameDurationNs = candidate.frameDurationNs
            candidate.handle = 0
            candidate.romLoaded = false
            candidate.pausedAt = null
        }
    }

    fun close(save: Boolean = true) {
        synchronized(nativeLock) {
            if (handle != 0L) {
                if (save && !batteryFlushed) {
                    syncPausedClock()
                    native.destroy(handle)
                } else native.discard(handle)
                handle = 0
            }
            romLoaded = false
            pausedAt = null
            tilt = null
        }
    }

    fun drainAudio(buffer: ShortArray): Int {
        if (!isReady() || isPaused()) return 0
        synchronized(nativeLock) {
            if (!isReady() || isPaused()) return 0
            return native.drainAudio(handle, buffer)
        }
    }

    internal fun troubleshooting(): String? = synchronized(nativeLock) {
        native.troubleshooting(if (romLoaded) handle else 0L, BuildConfig.VERSION_NAME, android.os.Build.VERSION.SDK_INT)
    }

    fun saveRam(): Boolean = synchronized(nativeLock) {
        syncPausedClock()
        !isReady() || native.saveRam(handle).also { batteryFlushed = it }
    }

    /** Bind to the current native ID. A queued sign-in must never identify a
     * replacement cartridge, even if the same title was opened again. */
    internal fun achievementPort(): AchievementPort? = synchronized(nativeLock) {
        if (!isReady()) return null
        val game = handle
        object : AchievementPort {
            override fun signIn(user: String, password: String) = synchronized(nativeLock) {
                game == handle && native.signInAchievements(game, user, password)
            }

            override fun resume(token: ByteArray) = synchronized(nativeLock) {
                game == handle && native.resumeAchievements(game, token)
            }

            override fun takeToken() = synchronized(nativeLock) {
                if (game == handle) native.takeAchievementToken(game) else null
            }

            override fun signOut() = synchronized(nativeLock) {
                if (game == handle) native.signOutAchievements(game)
            }

            override fun idle() = synchronized(nativeLock) {
                if (game == handle) native.idleAchievements(game)
            }

            override fun progress() = synchronized(nativeLock) {
                if (game == handle) native.achievements(game) else null
            }

            override fun notice() = synchronized(nativeLock) {
                if (game == handle) native.pollAchievementNotice(game) else null
            }
        }
    }

    internal fun startLink(listen: Boolean, endpoint: LinkEndpoint, four: Boolean): Boolean = synchronized(nativeLock) {
        isReady() && native.startLink(handle, listen, endpoint.host, endpoint.port, four)
    }

    internal fun pollLink(paused: Boolean): LinkStatus = synchronized(nativeLock) {
        if (!isReady()) return LinkStatus()
        native.pollLink(handle, paused || !foreground) ?: run {
            native.disconnectLink(handle)
            LinkStatus(problem = "Lost contact with the link cable.")
        }
    }

    internal fun disconnectLink() = synchronized(nativeLock) {
        if (handle != 0L) native.disconnectLink(handle)
    }

    fun mobilePhoneNumber(): String = synchronized(nativeLock) {
        if (handle == 0L) "" else native.mobilePhoneNumber(handle).orEmpty()
    }

    internal fun attach(device: Attachment?, files: java.io.File): Boolean = synchronized(nativeLock) {
        if (!isReady()) return false
        native.detachPeripheral(handle)
        when (device) {
            null -> true
            Attachment.Printer -> native.enablePrinter(handle, printDirectory(files).absolutePath)
            is Attachment.Mobile -> native.enableMobileAdapter(handle,
                java.io.File(files, "mobile_adapter.cfg").absolutePath, device.settings.json())
        }
    }

    // Null means no event. A successful write has an empty error message.
    internal fun pollPrinter(): String? = synchronized(nativeLock) {
        if (isReady()) native.pollPrinter(handle) else null
    }
}
