package com.example.vibeemua

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.UUID
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class MachineSettingsTest {
    private fun inDirectory(test: (File) -> Unit) {
        val directory = File(InstrumentationRegistry.getInstrumentation().targetContext.cacheDir, "machine-test-${UUID.randomUUID()}")
        check(directory.mkdirs())
        try { test(directory) } finally { directory.deleteRecursively() }
    }

    @Test fun discardRecoversReplacedBootAndModelWhileKeepingImmediateSettings() = inDirectory { directory ->
        val original = ByteArray(256) { 1 }
        File(directory, BootRomMode.Dmg.fileName).writeBytes(original)
        val initial = AppOptions(enabledBootRoms = setOf(BootRomMode.Dmg))
        var store = MachineSettingsStore(directory)
        var pending = store.stageBoot(initial, BootRomMode.Dmg, ByteArray(256) { 2 })
        val next = pending.copy(emulationMode = EmulationMode.ForceSgb, volume = 42)
        store.stage(pending, next)
        // Recreate the store as after process death: both choices and imported bytes survive.
        store = MachineSettingsStore(directory)
        pending = store.load(next)
        assertEquals(EmulationMode.ForceSgb, pending.emulationMode)
        assertArrayEquals(ByteArray(256) { 2 }, store.readBootRoms(pending)[BootRomMode.Dmg])
        assertArrayEquals(original, File(directory, BootRomMode.Dmg.fileName).readBytes())
        val restored = store.discard(pending)
        assertEquals(initial.emulationMode, restored.emulationMode)
        assertEquals(42, restored.volume)
        assertArrayEquals(original, store.readBootRoms(restored)[BootRomMode.Dmg])
        assertFalse(store.hasPendingChanges())
    }

    @Test fun oldMachineProfilesKeepTheirStartupAndNewChoicesSurviveRecreation() = inDirectory { directory ->
        File(directory, "machine-settings.properties").writeText("version=1\nmodel=0\nenabled=\n")
        val store = MachineSettingsStore(directory)
        val original = store.load(AppOptions())
        assertFalse(original.builtInBoot)
        val changed = original.copy(builtInBoot = true)
        store.stage(original, changed)
        assertTrue(MachineSettingsStore(directory).load(original).builtInBoot)
        assertFalse(store.discard(changed).builtInBoot)
        store.stage(original, changed)
        store.commit()
        assertTrue(MachineSettingsStore(directory).load(original).builtInBoot)
    }

    @Test fun oldProfilesGainRevisionDefaultsWithoutAFalseReloadPrompt() = inDirectory { directory ->
        File(directory, "machine-settings.properties").writeText("version=1\nmodel=0\nenabled=\n")
        val store = MachineSettingsStore(directory)
        val initial = store.load(AppOptions(revisions = HardwareRevisions(0, 0)))
        assertEquals(HardwareRevisions(3, 5), initial.revisions)
        val changed = initial.copy(revisions = HardwareRevisions(2, 4))
        assertTrue(store.stage(initial, changed))
        assertTrue(store.hasPendingChanges())
        assertEquals(changed, MachineSettingsStore(directory).load(initial))
        assertTrue(store.stage(changed, initial))
        assertFalse(store.hasPendingChanges())
        store.stage(initial, changed)
        assertEquals(initial.revisions, store.discard(changed).revisions)
        store.stage(initial, changed)
        store.commit()
        assertEquals(changed, MachineSettingsStore(directory).load(initial))
    }

    @Test fun supportPreviewReportsTheSelectedHardwareWithoutCartridgeDetails() = inDirectory { directory ->
        val emulator = Emulator()
        try {
            assertTrue(checkNotNull(emulator.troubleshooting()).endsWith("No game loaded"))
            val game = File(directory, "secret-name.gbc")
            game.writeBytes(ByteArray(32768).apply {
                this[0x100] = 0x18
                this[0x101] = 0xfe.toByte()
                this[0x143] = 0x80.toByte()
            })
            assertTrue(emulator.loadRomFromFile(game.path, EmulationMode.Auto, emptyMap()))
            val lines = checkNotNull(emulator.troubleshooting()).lines()
            assertEquals(5, lines.size)
            assertEquals("vibeEmu ${BuildConfig.VERSION_NAME}", lines[0])
            assertTrue(lines[1].startsWith("vibe-emu-core "))
            assertTrue(lines[2].startsWith("Android ("))
            assertEquals("Renderer: Canvas (API ${android.os.Build.VERSION.SDK_INT})", lines[3])
            assertEquals("Model: CGB-E", lines[4])
            assertFalse(lines.any { "secret" in it || directory.path in it })
        } finally { emulator.close() }
    }

    @Test fun saveSlotsRequireTheOriginalRevisionAndReturnWhenItIsRestored() = inDirectory { directory ->
        val emulator = Emulator()
        try {
            for (color in listOf(false, true)) {
                val game = File(directory, if (color) "color.gbc" else "mono.gb")
                val bytes = ByteArray(32768)
                bytes[0x100] = 0x18
                bytes[0x101] = 0xfe.toByte()
                if (color) bytes[0x143] = 0x80.toByte()
                game.writeBytes(bytes)
                val root = File(directory, game.nameWithoutExtension).path
                fun open(revisions: HardwareRevisions) {
                    assertTrue(emulator.loadRomFromFile(game.path, EmulationMode.Auto, emptyMap(), revisions = revisions))
                }
                fun state(operation: Int): JSONObject {
                    val result = JSONObject(emulator.stateOperation(root, operation, 1))
                    assertTrue(result.toString(), result.getBoolean("ok"))
                    return result.getJSONArray("rows").getJSONObject(0)
                }
                open(HardwareRevisions())
                assertTrue(state(1).getBoolean("available"))
                open(if (color) HardwareRevisions(cgb = 4) else HardwareRevisions(dmg = 2))
                val incompatible = state(0)
                assertTrue(incompatible.getBoolean("present"))
                assertFalse(incompatible.getBoolean("available"))
                val required = if (color) "CGB-E" else "DMG-C"
                assertTrue(incompatible.getString("description").contains(required))
                assertFalse(JSONObject(emulator.stateOperation(root, 2, 1)).getBoolean("ok"))
                open(HardwareRevisions())
                assertTrue(state(2).getBoolean("available"))
            }
        } finally { emulator.close() }
    }

    @Test fun committedImportsAndClearsSurviveRestartAndDiscard() = inDirectory { directory ->
        var store = MachineSettingsStore(directory)
        val imported = store.stageBoot(AppOptions(), BootRomMode.Cgb, ByteArray(2048) { 3 })
        store.commit()
        store = MachineSettingsStore(directory)
        val committed = store.load(AppOptions())
        assertEquals(imported, committed)
        val cleared = store.stageBoot(committed, BootRomMode.Cgb, null)
        assertNull(store.bootFile(cleared, BootRomMode.Cgb))
        val restored = store.discard(cleared)
        assertArrayEquals(ByteArray(2048) { 3 }, store.readBootRoms(restored)[BootRomMode.Cgb])
        store.stageBoot(restored, BootRomMode.Cgb, null)
        store.commit()
        assertTrue(store.load(AppOptions()).enabledBootRoms.isEmpty())
        assertNull(store.bootFile(store.load(AppOptions()), BootRomMode.Cgb))
    }

    @Test fun damagedProfileIsPreservedUntilExplicitRecovery() = inDirectory { directory ->
        val store = MachineSettingsStore(directory)
        val initial = AppOptions(emulationMode = EmulationMode.ForceCgb, volume = 42)
        val bytes = ByteArray(256) { 3 }
        val committed = store.stageBoot(initial, BootRomMode.Dmg, bytes)
        store.commit()
        val draft = File(directory, "machine-settings-pending.properties")
        val laterVersion = "version=99\nmodel=0\n"
        draft.writeText(laterVersion)
        assertTrue(runCatching { store.profile(initial) }.isFailure)
        assertEquals(laterVersion, draft.readText())
        val restored = store.recover(initial)
        assertFalse(restored.pending)
        assertEquals(committed, restored.options)
        assertArrayEquals(bytes, restored.files.getValue(BootRomMode.Dmg).readBytes())
        assertTrue(directory.listFiles()!!.any { it.name.startsWith("unreadable-") && it.readText() == laterVersion })

        val invalid = "version=1\nmodel=0\nboot.0=../outside.bin\n"
        File(directory, "machine-settings.properties").writeText(invalid)
        assertTrue(runCatching { store.profile(committed) }.isFailure)
        val reset = store.recover(committed)
        assertEquals(EmulationMode.Auto, reset.options.emulationMode)
        assertTrue(reset.options.enabledBootRoms.isEmpty())
        assertEquals(42, reset.options.volume)
        assertTrue(directory.listFiles()!!.any { it.name.startsWith("unreadable-") && it.readText() == invalid })
        assertArrayEquals(bytes, restored.files.getValue(BootRomMode.Dmg).readBytes())
    }

    @Test fun rumbleReachesAndroidAcrossSkippedFramesAndCartridgeChanges() = inDirectory { directory ->
        val bytes = ByteArray(32768)
        bytes[0x147] = 0x1c
        // LD A,8 / LD [$4000],A / JR -2
        byteArrayOf(0x3e, 8, 0xea.toByte(), 0, 0x40, 0x18, 0xfe.toByte()).copyInto(bytes, 0x100)
        val file = File(directory, "rumble.gb").apply { writeBytes(bytes) }
        val emulator = Emulator()
        val pixels = IntArray(FrameSize.MAX_PIXELS)
        try {
            assertTrue(emulator.loadRomFromFile(file.path, EmulationMode.ForceDmg, emptyMap()))
            assertTrue(emulator.hasRumble())
            assertNotNull(emulator.renderFrame(pixels))
            assertTrue(emulator.takeRumble() in 1..65534)
            assertTrue(emulator.advanceFrame())
            assertNotNull(emulator.renderFrame(pixels))
            assertEquals(65535, emulator.takeRumble())
            assertEquals(0, emulator.takeRumble())
            bytes[0x147] = 0x19
            val plain = File(directory, "plain.gb").apply { writeBytes(bytes) }
            assertTrue(emulator.loadRomFromFile(plain.path, EmulationMode.ForceDmg, emptyMap()))
            assertFalse(emulator.hasRumble())
            assertNotNull(emulator.renderFrame(pixels))
            assertEquals(0, emulator.takeRumble())
        } finally { emulator.close() }
        assertFalse(emulator.hasRumble())
        assertEquals(0, emulator.takeRumble())
    }

    @Test fun rejectedReloadKeepsRunningMachineAndPendingConfiguration() = inDirectory { directory ->
        val rom = ByteArray(32768)
        rom[0x100] = 0x18; rom[0x101] = 0xfe.toByte() // JR -2, no copyrighted ROM required.
        val romFile = File(directory, "test.gb").apply { writeBytes(rom) }
        val emulator = Emulator()
        try {
            assertTrue(emulator.loadRomFromFile(romFile.path, EmulationMode.ForceDmg, emptyMap()))
            assertFalse(emulator.loadRomFromFile(File(directory, "missing.gb").path, EmulationMode.ForceSgb, emptyMap()))
            assertTrue(emulator.isReady())
            assertFalse(emulator.isSgbHost)
            assertNotNull(emulator.renderFrame(IntArray(FrameSize.MAX_PIXELS)))
            assertFalse(emulator.loadRomFromFile(romFile.path, EmulationMode.ForceSgb, mapOf(BootRomMode.Sgb to ByteArray(3))))
            assertTrue(emulator.isReady())
            val store = MachineSettingsStore(directory)
            store.stage(AppOptions(), AppOptions(emulationMode = EmulationMode.ForceCgb))
            try {
                emulator.loadRomFromFile(romFile.path, EmulationMode.ForceCgb, emptyMap()) { error("Simulated settings write failure") }
                fail("Expected failed commit")
            } catch (_: IllegalStateException) { }
            assertTrue(store.hasPendingChanges())
            assertTrue(emulator.isReady())
            assertNotNull(emulator.renderFrame(IntArray(FrameSize.MAX_PIXELS)))
            emulator.setPaused(true)
            assertTrue(emulator.loadRomFromFile(romFile.path, EmulationMode.ForceCgb, emptyMap(), beforeSwap = store::commit))
            assertTrue(emulator.isPaused())
            assertFalse(store.hasPendingChanges())
        } finally { emulator.close() }
    }
}
