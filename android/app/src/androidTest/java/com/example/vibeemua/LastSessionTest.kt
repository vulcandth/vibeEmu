package com.example.vibeemua

import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.util.concurrent.Executors

/** Exercises real battery files and native states. No user's library, ROMs
 * or preferences are involved, including on a failed assertion. */
class LastSessionTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val first = ByteArray(32768) { 0x11 }
    private val patched = ByteArray(32768) { 0x55 }

    private fun withGame(
        kind: Int = 3,
        save: ByteArray = first,
        test: GameInstancesRepository.(String, File) -> Unit,
    ) {
        val root = File(context.cacheDir, "session-test-${System.nanoTime()}").apply { mkdirs() }
        val source = File(root, "test.gbc")
        val data = ByteArray(32768).apply {
            this[0x100] = 0x18
            this[0x101] = 0xfe.toByte()
            this[0x147] = kind.toByte()
            this[0x149] = 3
        }
        source.writeBytes(data)
        val repository = GameInstancesRepository(context, File(root, "library"))
        val game = repository.createFromRomUri(Uri.fromFile(source), source.name, "Test")
        repository.savFile(game.id).writeBytes(save)
        try {
            Executors.newSingleThreadExecutor { r -> Thread(null, r, "SessionTest", 16L * 1024 * 1024) }
                .asCoroutineDispatcher().use { worker ->
                    runBlocking(worker) { repository.test(game.id, root) }
                }
        } finally { root.deleteRecursively() }
    }

    private fun GameInstancesRepository.play(id: String, block: Emulator.() -> Unit) {
        val emulator = Emulator()
        try {
            assertTrue(emulator.loadRomFromFile(romFile(id).path, EmulationMode.ForceDmg, emptyMap()))
            emulator.block()
        } finally { emulator.close(save = false) }
    }

    private fun Emulator.cycles(root: File): Long {
        val snapshot = File(root, "inspect.vstate")
        checkedState(File(root, "inspect"), 4, path = snapshot)
        return JSONObject(snapshot.readBytes().decodeToString(44)).getJSONObject("metadata").getLong("cycles")
    }

    private fun File.manualSlots() = walkTopDown().filter { it.isFile }
        .associate { it.relativeTo(this).path to it.readBytes() }

    private fun File.assertUnchanged(original: Map<String, ByteArray>) {
        val now = manualSlots()
        assertEquals(original.keys, now.keys)
        for ((name, bytes) in original) assertArrayEquals(name, bytes, now[name])
    }

    @Test fun partialMbc6ImportKeepsFlashAfterAColdBoot() {
        val original = ByteArray(0x108101) { 0xff.toByte() }.apply {
            this[0x8000] = 0x34
            this[0x108000] = 0x56
            this[lastIndex] = 1
        }
        withGame(0x20, original) { id, root ->
            val source = File(root, "sram.sav").apply { writeBytes(patched) }
            assertTrue(importSavFromUri(id, Uri.fromFile(source)))
            val expected = original.clone().also { patched.copyInto(it) }
            play(id) {
                advanceFrame()
                assertTrue(saveRam())
            }
            assertArrayEquals(expected, savFile(id).readBytes())
            restoreBackup(id)
            assertArrayEquals(original, savFile(id).readBytes())
        }
    }

    @Test fun resumePreservesEveryOldSlotAndRestoresExactFrame() = withGame { id, root ->
        val states = stateDirectory(id)
        val session = lastSession(id)
        var expected = 0L
        play(id) {
            for (slot in 1..11) {
                advanceFrame()
                checkedState(states, 1, slot)
            }
            checkedState(states, 2, 1)
            repeat(24) { advanceFrame() }
            expected = cycles(root)
            assertTrue(saveRam())
        }
        val original = states.manualSlots()
        assertEquals(12, original.size)
        // An upgrade with manual states only must not select one automatically.
        assertFalse(session.present)
        play(id) {
            repeat(25) { advanceFrame() }
            assertEquals(expected, cycles(root))
            assertTrue(saveRam())
            session.save(this)
        }
        play(id) {
            assertNotEquals(expected, cycles(root))
            session.resume(this)
            assertEquals(expected, cycles(root))
            assertTrue(saveRam())
        }
        assertArrayEquals(first, savFile(id).readBytes())
        states.assertUnchanged(original)
    }

    @Test fun patchExchangeColdBootsAndOldStatesRemainUsableWithOriginalRom() = withGame { id, root ->
        val states = stateDirectory(id)
        val session = lastSession(id)
        val originalRom = romFile(id).readBytes()
        val save = File(root, "export.sav")
        val imported = File(root, "patched.sav").apply { writeBytes(patched) }
        play(id) {
            advanceFrame()
            checkedState(states, 1, 11)
            assertTrue(saveRam())
            session.save(this)
        }
        val original = states.manualSlots()
        exportSavToUri(id, Uri.fromFile(save))
        assertArrayEquals(first, save.readBytes())
        assertTrue(session.present)
        val rom = File(root, "new.gbc").apply { writeBytes(originalRom.clone().also { it[it.lastIndex]++ }) }
        replaceRomFromUri(id, Uri.fromFile(rom), rom.name)
        assertFalse(session.present)
        play(id) {
            val slots = checkedState(states, 0).getJSONArray("rows")
            assertFalse(slots.getJSONObject(10).getBoolean("present"))
            assertTrue(saveRam())
            session.save(this)
        }
        importSavFromUri(id, Uri.fromFile(imported))
        assertFalse(session.present)
        assertArrayEquals(first, backupFile(id).readBytes())
        play(id) {
            advanceFrame()
            assertTrue(saveRam())
            session.save(this)
        }
        exportSavToUri(id, Uri.fromFile(save))
        assertArrayEquals(patched, save.readBytes())
        restoreBackup(id)
        assertFalse(session.present)
        assertArrayEquals(first, savFile(id).readBytes())
        rom.writeBytes(originalRom)
        replaceRomFromUri(id, Uri.fromFile(rom), "original.gbc")
        states.assertUnchanged(original)
        play(id) { checkedState(states, 2, 11) }
    }

    @Test fun failedAndIdenticalReplacementsKeepTheRightSession() = withGame { id, root ->
        val session = lastSession(id)
        val bad = Uri.fromFile(File(root, "bad").apply { writeBytes(byteArrayOf(3)) })
        val same = Uri.fromFile(File(root, "same.sav").apply { writeBytes(first) })
        play(id) { session.save(this) }
        assertTrue(runCatching { importSavFromUri(id, bad) }.isFailure)
        assertTrue(runCatching { replaceRomFromUri(id, bad, "no.gb") }.isFailure)
        assertArrayEquals(first, savFile(id).readBytes())
        play(id) { session.resume(this) }
        importSavFromUri(id, same)
        assertFalse(session.present)
        play(id) { session.save(this) }
        replaceRomFromUri(id, Uri.fromFile(File(root, "test.gbc")), "same.gbc")
        assertFalse(session.present)
    }

    @Test fun interruptedWriteAndExternalChangesCannotRollBackTheSave() = withGame { id, root ->
        val session = lastSession(id)
        var expected = 0L
        play(id) {
            advanceFrame()
            expected = cycles(root)
            session.save(this)
            // Block the next write. The old checkpoint must still be resumable.
            assertTrue(File(instanceDir(id), "session/b.vstate").mkdir())
            advanceFrame()
            assertTrue(runCatching { session.save(this) }.isFailure)
        }
        play(id) {
            session.resume(this)
            assertEquals(expected, cycles(root))
        }
        val time = savFile(id).lastModified()
        savFile(id).writeBytes(patched)
        savFile(id).setLastModified(time)
        play(id) {
            assertTrue(runCatching { session.resume(this) }.isFailure)
            assertTrue(saveRam())
        }
        assertArrayEquals(patched, savFile(id).readBytes())
    }

    @Test fun backgroundAndPauseAdvanceTheClockOnceWithoutRunningTheGame() = withGame(0x10) { id, root ->
        var now = 5000L
        val emulator = Emulator(elapsedRealtime = { now })
        // The BGB footer stores each MBC3 register as a little-endian word.
        fun hours() = savFile(id).readBytes()[first.size + 8].toInt()
        try {
            with(emulator) {
                assertTrue(loadRomFromFile(romFile(id).path, EmulationMode.ForceDmg, emptyMap()))
                val initial = cycles(root)
                setForeground(false)
                now += 3_600_000
                setPaused(true)
                assertTrue(saveRam())
                assertEquals(1, hours())
                now += 7_200_000
                setForeground(true)
                now += 10_800_000
                setPaused(false)
                assertEquals(initial, cycles(root))
                assertTrue(saveRam())
                assertEquals(6, hours())
                reset()
                assertTrue(saveRam())
                assertEquals(6, hours())
            }
        } finally { emulator.close(save = false) }
    }

    @Test fun closingAFlushedClockCartridgeKeepsTheCheckpointAndLaterFramesStillSave() = withGame { id, _ ->
        val rom = romFile(id)
        rom.writeBytes(rom.readBytes().apply { this[0x147] = 0x10 }) // MBC3 with clock
        val session = lastSession(id)
        val battery = savFile(id)
        play(id) {
            advanceFrame()
            assertTrue(saveRam())
            session.save(this)
            assertEquals(first.size + 48L, battery.length())
            // A successful battery write replaces the file. Detect even a
            // same-second write without a sleep or a change to the host clock.
            val inode = android.system.Os.stat(battery.path).st_ino
            close()
            assertEquals(inode, android.system.Os.stat(battery.path).st_ino)
        }
        play(id) {
            session.resume(this)
            assertTrue(saveRam())
            val inode = android.system.Os.stat(battery.path).st_ino
            advanceFrame()
            close()
            assertNotEquals(inode, android.system.Os.stat(battery.path).st_ino)
        }
    }
}
