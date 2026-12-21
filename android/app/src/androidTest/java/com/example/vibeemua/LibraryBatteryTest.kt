package com.example.vibeemua

import android.net.Uri
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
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
                    fun leave() = compose.onNodeWithText("Return to instances").performScrollTo().performClick()
                    if (failFirst) {
                        // Only this test cartridge is affected. A directory in the way of
                        // the atomic rename simulates a write failure on the real device.
                        val before = File(dir, "held.sav")
                        check(sav.renameTo(before))
                        try {
                            check(sav.mkdir())
                            leave()
                            compose.waitUntil(20_000) { !vm.states.busy && vm.states.message.contains("storage") }
                            assertTrue(vm.emulator.isReady() && vm.emulator.isPaused())
                            compose.onNodeWithText(vm.states.message).assertExists()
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
                assertTrue(repository.importSavFromUri(game.id, Uri.fromFile(replacement)))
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
