package com.example.vibeemua

import android.system.Os
import java.io.File
import java.security.MessageDigest

/** A playthrough has one resumable session. The library never scans the
 * player's manual slots to decide what to resume. Only the emulation worker
 * writes checkpoints and only the closed library may replace a ROM or save. */
internal class LastSession(val id: String, private val directory: File, private val battery: File) {
    private val current = File(directory, "current")
    private val inactive = File(directory, "inactive")
    val present get() = current.isFile

    // A battery write may complete just before the process dies. Refuse to
    // roll that write back by resuming a checkpoint from a different save.
    private fun batteryKey(): String {
        if (!battery.exists()) return "none"
        check(battery.isFile && battery.length() <= SAVE_LIMIT) { "Cannot read the in-game save." }
        val digest = MessageDigest.getInstance("SHA-256")
        battery.inputStream().buffered().use { input ->
            val block = ByteArray(DEFAULT_BUFFER_SIZE)
            while (true) {
                val count = input.read(block)
                if (count < 0) break
                digest.update(block, 0, count)
            }
        }
        return android.util.Base64.encodeToString(digest.digest(), android.util.Base64.NO_WRAP)
    }

    // Export into the other file before publishing its name. Interrupted
    // writes leave the last complete session intact. The separate state root
    // also keeps the native importer's recovery slot out of the user's slots.
    fun save(emulator: Emulator) {
        check(directory.isDirectory || directory.mkdirs()) { "Cannot create session storage." }
        val name = if (present && current.length() <= 128 && current.readText().startsWith("a:")) "b" else "a"
        val key = batteryKey()
        emulator.checkedState(directory, 4, path = File(directory, "$name.vstate"))
        current.replaceContents { it.write("$name:$key".toByteArray()) }
    }

    /** Native import verifies the ROM, hardware and complete snapshot before
     * changing the candidate. Never combine its WRAM with a different SRAM. */
    fun resume(candidate: Emulator) {
        val point = checkpoint()
        check(point.matchesBattery) { "The in-game save has changed." }
        candidate.checkedState(directory, 3, path = point.state)
    }

    internal class Checkpoint(val record: File, val state: File, val matchesBattery: Boolean)

    /** Keep the older point exportable even if a newer .sav reached disk
     * just before an interrupted checkpoint. Only a matching pair may resume. */
    internal fun checkpoint(): Checkpoint {
        check(current.length() in 1..128) { "Unreadable session." }
        val record = current.readText()
        val name = record.substringBefore(':')
        check(name == "a" || name == "b") { "Unreadable session." }
        return Checkpoint(current, File(directory, "$name.vstate"), record.substringAfter(':') == batteryKey())
    }

    /** Retire *before* the replacement becomes visible, including identical
     * imports. A rejected import restores the previous resume choice. */
    fun <T> replacing(block: () -> T): T {
        if (!present) return block()
        Os.rename(current.path, inactive.path)
        return try {
            block()
        } catch (error: Exception) {
            Os.rename(inactive.path, current.path)
            throw error
        }
    }

    fun retire() = replacing { }
}
