package com.example.vibeemua

import android.net.Uri
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import java.io.File

class SessionExitTest {
    @get:Rule val ui = createEmptyComposeRule()

    @Test fun failedOrDisabledSessionWritesNeedAnExplicitChoice() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val repo = GameInstancesRepository(context)
        val rom = File.createTempFile("exit-test", ".gb", context.cacheDir)
        rom.writeBytes(ByteArray(32768).apply {
            this[0x100] = 0x18
            this[0x101] = 0xfe.toByte()
            this[0x147] = 3
            this[0x149] = 3
        })
        val save = ByteArray(32768) { 7 }
        val game = repo.createFromRomUri(Uri.fromFile(rom), "exit.gb", "Exit test")
        val other = repo.createFromRomUri(Uri.fromFile(rom), "other.gb", "Other copy")
        val prefs = OptionsRepository(context)
        val previous = prefs.load()
        try {
            repo.savFile(game.id).writeBytes(save)
            prefs.save(previous.copy(saveSession = true, serialPeripheral = SerialPeripheral.None))
            ActivityScenario.launch(MainActivity::class.java).use { activity ->
                lateinit var vm: EmulatorViewModel
                activity.onActivity {
                    vm = ViewModelProvider(it)[EmulatorViewModel::class.java]
                    vm.open(game)
                }
                fun playing(id: String) = ui.waitUntil(30_000) {
                    vm.game?.id == id && vm.page == Destination.Play && !vm.emulator.isPaused()
                }
                fun leave() {
                    ui.onNodeWithContentDescription("Menu").performClick()
                    ui.onNodeWithText("Return to library").performScrollTo().performClick()
                    ui.waitUntil(20_000) { !vm.busy && vm.closeGame != null }
                }
                playing(game.id)
                val blocked = File(repo.instanceDir(game.id), "session")
                assertTrue(blocked.createNewFile())
                leave()
                assertTrue(vm.emulator.isReady() && vm.emulator.isPaused())
                ui.onNodeWithText("Couldn’t save this session", substring = true).assertExists()
                activity.recreate()
                ui.onNodeWithText("Cancel").performClick()
                assertTrue(vm.emulator.isReady() && vm.emulator.isPaused())
                assertTrue(blocked.delete())
                ui.onNodeWithText("Return to library").performScrollTo().performClick()
                ui.waitUntil(20_000) { vm.game == null && vm.states.instanceId == null }
                assertTrue(repo.lastSession(game.id).present)
                ui.waitUntil(20_000) { ui.onAllNodesWithText("Resume").fetchSemanticsNodes().isNotEmpty() }
                ui.onNodeWithText("Resume").performClick()
                playing(game.id)
                // Open with uses the same exit policy for both copies.
                activity.onActivity { vm.open(other) }
                playing(other.id)
                assertTrue(repo.lastSession(game.id).present)
                activity.onActivity { vm.open(game) }
                playing(game.id)
                assertTrue(repo.lastSession(other.id).present)
                assertTrue(repo.lastSession(game.id).present)
                activity.onActivity { vm.reset() }
                ui.waitUntil(20_000) { !vm.busy }
                playing(game.id)
                assertFalse(repo.lastSession(game.id).present)
                assertTrue(repo.lastSession(other.id).present)
                // Disabling future checkpoints must not resume the game
                // from the last checkpoint after confirming Close game.
                activity.onActivity { vm.flush(preview = false) }
                ui.waitUntil(20_000) { repo.lastSession(game.id).present }
                activity.onActivity { vm.changeOptions(vm.options.copy(saveSession = false)) }
                assertFalse(prefs.load().saveSession)
                leave()
                ui.onNodeWithText("Automatic session saving is off", substring = true).assertExists()
                ui.onNodeWithText("Close game").performClick()
                ui.waitUntil(20_000) { vm.game == null && vm.states.instanceId == null }
                assertFalse(repo.lastSession(game.id).present)
                assertTrue(repo.lastSession(other.id).present)
                assertArrayEquals(save, repo.savFile(game.id).readBytes())
            }
        } finally {
            prefs.save(previous)
            repo.deleteInstance(game.id)
            repo.deleteInstance(other.id)
            rom.delete()
        }
    }
}
