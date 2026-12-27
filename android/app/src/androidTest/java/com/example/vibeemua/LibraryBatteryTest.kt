package com.example.vibeemua

import android.net.Uri
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import java.io.File

/** Use a disposable MBC1 cartridge that never writes RAM. The last save
 * imported from the library must survive the next launch and shutdown. */
class LibraryBatteryTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test fun importedSaveStartsNormallyEvenWhenTheOldRomAndSlotsStillMatch() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val repo = GameInstancesRepository(context)
        val dir = File(context.cacheDir, "patch-test-${System.nanoTime()}").apply { mkdirs() }
        val rom = File(dir, "game.gb").apply {
            writeBytes(ByteArray(32768).apply {
                this[0x100] = 0x18; this[0x101] = 0xfe.toByte()
                this[0x147] = 3; this[0x149] = 3
            })
        }
        val game = repo.createFromRomUri(Uri.fromFile(rom), rom.name, "Patch test")
        val old = ByteArray(32768) { 11 }
        val patched = ByteArray(32768) { 55 }
        val save = repo.savFile(game.id)
        val session = repo.lastSession(game.id)
        val external = File(dir, "transfer.sav")
        val destination = Uri.fromFile(external)
        val states = repo.stateDirectory(game.id)
        try {
            save.writeBytes(old)
            // A real legacy Quick slot, no automatic session on the first run.
            val before = Emulator()
            try {
                val hardware = MachineSettingsStore(context.filesDir)
                val options = hardware.load(OptionsRepository(context).load())
                assertTrue(before.loadRomFromFile(repo.romFile(game.id).path, options.emulationMode,
                    hardware.readBootRoms(options), options.builtInBoot, options.revisions))
                before.checkedState(states, 1)
            } finally { before.close(save = false) }
            val quick = states.walkTopDown().single { it.name == "quick.vstate" }
            val original = quick.readBytes()
            fun launch(block: (ActivityScenario<MainActivity>, EmulatorViewModel) -> Unit) {
                ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                    lateinit var vm: EmulatorViewModel
                    scenario.onActivity { vm = ViewModelProvider(it)[EmulatorViewModel::class.java] }
                    compose.waitUntil(20_000) { compose.onAllNodesWithText(game.nickname).fetchSemanticsNodes().isNotEmpty() }
                    compose.onNodeWithText(game.nickname).performClick()
                    compose.waitUntil(20_000) { vm.game?.id == game.id && !vm.emulator.isPaused() }
                    val slot = vm.states.rows.single { it.id == 11 }
                    assertTrue(slot.description, slot.available)
                    block(scenario, vm)
                }
            }
            launch { scenario, _ ->
                scenario.moveToState(Lifecycle.State.CREATED)
                compose.waitUntil(20_000) { session.present }
            }
            assertArrayEquals(original, quick.readBytes())
            repo.exportSavToUri(game.id, destination)
            assertArrayEquals(old, external.readBytes())
            external.writeBytes(patched)
            repo.importSavFromUri(game.id, destination)
            assertTrue(!session.present)
            launch { _, vm ->
                compose.onNodeWithContentDescription("Menu").performClick()
                compose.onNodeWithText("Return to library").performScrollTo().performClick()
                compose.waitUntil(20_000) { vm.game == null && !vm.emulator.isReady() }
            }
            assertArrayEquals(original, quick.readBytes())
            repo.exportSavToUri(game.id, destination)
            assertArrayEquals(patched, external.readBytes())
            assertArrayEquals(old, repo.backupFile(game.id).readBytes())
        } finally {
            repo.deleteInstance(game.id)
            dir.deleteRecursively()
        }
    }

    @Test fun returningToLibraryDoesNotOverwriteAReplacementSave() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val repository = GameInstancesRepository(context)
        val dir = File(context.cacheDir, "library-battery-${System.nanoTime()}").apply { mkdirs() }
        val testRom = File(dir, "battery.gb")
        testRom.writeBytes(ByteArray(32768).apply {
            this[0x100] = 0x18
            this[0x101] = 0xfe.toByte()
            this[0x147] = 3
            this[0x149] = 3
        })
        val game = checkNotNull(repository.createFromRomUri(Uri.fromFile(testRom), testRom.name, "Battery test"))
        val original = ByteArray(32768) { 0x11 }
        val imported = ByteArray(32768) { 0x55 }
        val sav = repository.savFile(game.id)
        val replacement = File(dir, "new.sav").apply { writeBytes(imported) }
        try {
            sav.writeBytes(original)
            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                lateinit var vm: EmulatorViewModel
                scenario.onActivity { vm = ViewModelProvider(it)[EmulatorViewModel::class.java] }
                fun playAndReturn(failFirst: Boolean = false) {
                    compose.waitUntil(20_000) { compose.onAllNodesWithText(game.nickname).fetchSemanticsNodes().isNotEmpty() }
                    compose.onNodeWithText(game.nickname).performClick()
                    compose.waitUntil(20_000) { vm.emulator.isReady() && !vm.emulator.isPaused() }
                    compose.onNodeWithContentDescription("Menu").performClick()
                    compose.waitUntil(20_000) { !vm.states.busy && vm.states.rows.isNotEmpty() }
                    fun leave() = compose.onNodeWithText("Return to library").performScrollTo().performClick()
                    if (failFirst) {
                        // Only this test cartridge is affected. A directory in the way of
                        // the atomic rename simulates a write failure on the real device.
                        val before = File(dir, "held.sav")
                        check(sav.renameTo(before))
                        try {
                            check(sav.mkdir())
                            leave()
                            compose.waitUntil(20_000) { !vm.busy && vm.error?.contains("storage") == true }
                            assertTrue(vm.emulator.isReady() && vm.emulator.isPaused())
                            compose.onNodeWithText(checkNotNull(vm.error)).assertExists()
                            compose.onNodeWithText("OK").performClick()
                        } finally {
                            sav.delete()
                            check(before.renameTo(sav))
                        }
                    }
                    leave()
                    compose.waitUntil(20_000) { !vm.emulator.isReady() && vm.states.instanceId == null }
                    compose.onNodeWithText(game.nickname).assertIsDisplayed()
                }
                playAndReturn(failFirst = true)
                assertArrayEquals(original, sav.readBytes())
                assertTrue(repository.lastSession(game.id).present)
                assertTrue(repository.importSavFromUri(game.id, Uri.fromFile(replacement)))
                assertTrue(!repository.lastSession(game.id).present)
                assertArrayEquals(imported, sav.readBytes())
                playAndReturn()
            }
            assertArrayEquals("The old machine wrote over the imported battery", imported, sav.readBytes())
        } finally {
            repository.deleteInstance(game.id)
            dir.deleteRecursively()
        }
    }
}
