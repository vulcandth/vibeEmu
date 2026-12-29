package com.example.vibeemua

import androidx.compose.ui.test.*
import androidx.compose.ui.unit.dp
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.example.vibeemua.ui.theme.VibeEmuATheme
import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import java.io.File
import java.util.concurrent.Executors

class CheatTest {
    @get:Rule val ui = createComposeRule()

    /** Use a disposable copy of the bundled demo. Exercise the whole path
     * through Compose, JNI, the actual cartridge and the persistent list. */
    @Test fun editCodesAndReopenGame() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val dir = kotlin.io.path.createTempDirectory(context.cacheDir.toPath(), "cheat-").toFile()
        val scope = MainScope()
        val emulator = Emulator()
        val executor = Executors.newSingleThreadExecutor { job -> Thread(null, job, "CheatTest", 16L * 1024 * 1024) }
        executor.asCoroutineDispatcher().use { worker ->
            val session = CheatSession(worker, scope)
            fun load() {
                runBlocking(worker) {
                    assertTrue(emulator.loadRomFromFile(dir.resolve("rom.gb").path, EmulationMode.ForceDmg, emptyMap()))
                }
                ui.runOnIdle { session.open(emulator.cheatPort()) }
                ui.waitUntil(10_000) { !session.busy }
                assertNull(session.problem)
            }
            fun submitValidDraft() {
                // Editing an existing entry also starts an asynchronous code
                // check. Wait for the same enabled button the player sees.
                ui.waitUntil(10_000) { session.check.summary.isNotEmpty() || session.check.error != null }
                assertNull(session.check.error)
                ui.onNodeWithText("Save").assertIsEnabled().performClick()
            }
            fun saved() {
                ui.waitUntil(10_000) { !session.busy }
                assertNull(session.problem)
                assertNull("A successful save must leave the editor", session.draft)
                ui.onNodeWithText("Enable cheats").assertExists()
            }
            try {
                val bytes = context.openDemo().use { it.readBytes() }
                val file = File(dir, "rom.gb").apply { writeBytes(bytes) }
                load()
                val restoration = StateRestorationTester(ui)
                restoration.setContent {
                    VibeEmuATheme { PlayerSurface { CheatScreen(session, "Cloudrise") {} } }
                }
                ui.onNodeWithText("Add cheat").performClick()
                val codes = ui.onNodeWithTag("cheat-codes")
                val nameField = ui.onNodeWithTag("cheat-name")
                val gap = nameField.getUnclippedBoundsInRoot().top - codes.getUnclippedBoundsInRoot().bottom
                assertEquals(12f, gap.value, 1f)
                ui.captureGallery("cheat-new")
                codes.performTextReplacement("99E-3BE-2AA + bogus")
                ui.waitUntil(10_000) { session.check.error != null }
                ui.onNodeWithText("Save").assertIsNotEnabled()
                codes.performTextReplacement("99E-3BE-2AA")
                ui.waitUntil(10_000) { session.check.summary.isNotEmpty() }
                assertNull(session.check.warning)
                val name = "99 seconds per route"
                ui.onNodeWithTag("cheat-name").performTextReplacement(name)
                restoration.emulateSavedInstanceStateRestore()
                ui.onNodeWithTag("cheat-name").assertTextContains(name)
                ui.onNodeWithText("Game Genie ·", substring = true).assertExists()
                ui.captureGallery("cheat-editor")
                submitValidDraft()
                saved()
                val header = ui.onNodeWithText("Cloudrise").getUnclippedBoundsInRoot()
                val master = ui.onNodeWithText("Enable cheats").getUnclippedBoundsInRoot()
                val first = ui.onNodeWithText(name).getUnclippedBoundsInRoot()
                assertTrue(master.top - header.bottom >= 11.dp)
                assertEquals(12f, (first.top - master.bottom).value, 1f)
                val listFile = dir.resolve("cheats").listFiles()!!.single { it.extension == "json" }
                assertTrue(listFile.readText().contains("99E-3BE-2AA"))
                ui.onNodeWithText(name).assertIsOn().performClick()
                saved()
                ui.onNodeWithText(name).assertIsOff()
                ui.onNodeWithContentDescription("Add cheat").performClick()
                codes.performTextReplacement("010072d8 + 01596DD8")
                ui.onNodeWithTag("cheat-name").performTextReplacement("Calm wind and freeze the clock")
                ui.waitUntil(10_000) { session.check.summary == "2 GameShark codes" }
                submitValidDraft()
                saved()
                ui.onNodeWithText("Enable cheats").performClick()
                saved()
                val old = emulator.cheatPort()
                load()
                assertEquals(0, session.activeCount)
                assertTrue(runCatching { old.request("""{"op":"master","enabled":true}""") }
                    .exceptionOrNull() is IllegalStateException)
                assertEquals(2, session.entries.size)
                assertEquals("010072D8\n01596DD8", session.entries.last().codes)
                ui.onNodeWithText("Enable cheats").assertIsOff().performClick()
                saved()
                assertEquals(1, session.activeCount)
                ui.onNodeWithText(name).assertIsOff()
                // The demo turns the LCD off to upload tiles during startup.
                // Count real VBlanks after the title screen is running.
                runBlocking(worker) { repeat(45) { assertTrue(emulator.advanceFrame()) } }
                ui.onNodeWithContentDescription("Edit $name").performClick()
                ui.onNodeWithText("Duration").performScrollTo().performClick()
                ui.onNodeWithText("Set frame count").performClick()
                val frames = ui.onNodeWithTag("cheat-frames")
                frames.performScrollTo().performTextClearance()
                ui.onNodeWithText("Save").assertIsNotEnabled()
                frames.performTextReplacement("1000000")
                ui.onNodeWithText("Save").assertIsNotEnabled()
                frames.performTextReplacement("1")
                frames.performTextReplacement("12")
                restoration.emulateSavedInstanceStateRestore()
                frames.assertTextContains("12")
                submitValidDraft()
                saved()
                assertEquals(12, session.entries.first().frames)
                ui.onNodeWithText(name).performClick()
                saved()
                assertEquals(2, session.activeCount)
                fun advance(n: Int) {
                    runBlocking(worker) { repeat(n) { assertTrue(emulator.advanceFrame()) } }
                    ui.runOnIdle { session.refreshTimers() }
                    saved()
                }
                advance(11)
                assertEquals(2, session.activeCount)
                advance(1)
                assertEquals(1, session.activeCount)
                ui.onNodeWithText(name).assertIsOff()
                ui.captureGallery("cheats")
                ui.onNodeWithContentDescription("Edit $name").performClick()
                ui.onNodeWithText("Duration").performScrollTo().performClick()
                ui.onNodeWithText("Once (1 frame)").performClick()
                ui.onNodeWithText("Enabled").performScrollTo().performClick()
                submitValidDraft()
                saved()
                assertEquals(1, session.entries.first().frames)
                advance(1)
                ui.onNodeWithText(name).assertIsOff().performClick()
                saved()
                assertEquals(2, session.activeCount)
                load()
                assertEquals(1, session.activeCount)
                ui.onNodeWithText(name).assertIsOff()
                ui.onNodeWithContentDescription("Edit $name").performClick()
                ui.onNodeWithText("Delete cheat").performScrollTo().performClick()
                ui.onNodeWithText("Cancel").performClick()
                ui.onNodeWithText("Delete cheat").performScrollTo().performClick()
                ui.onNodeWithText("Delete").performClick()
                saved()
                load()
                assertEquals("010072D8\n01596DD8", session.entries.single().codes)
                assertTrue(session.enabled)
                val remaining = session.entries.single().name
                val savedList = listFile.readBytes()
                ui.onNodeWithContentDescription("Edit $remaining").performClick()
                listFile.writeText("""{"version":1,"enabled":true,"entries":[]}""")
                submitValidDraft()
                ui.waitUntil(10_000) { !session.busy && session.problem != null }
                ui.onNodeWithTag("cheat-name").performTextReplacement("Discard me")
                ui.onNodeWithContentDescription("Back").performClick()
                ui.waitUntil(10_000) { !session.busy }
                ui.onNodeWithText("Reload").performClick()
                ui.waitUntil(10_000) { !session.busy }
                assertNull(session.problem)
                assertTrue(session.entries.isEmpty())
                ui.onNodeWithText("Add cheat").assertExists()
                listFile.writeBytes(savedList)
                load()
                assertEquals(remaining, session.entries.single().name)
                assertArrayEquals(bytes, file.readBytes())
            } finally {
                scope.cancel()
                runBlocking(worker) { emulator.close(save = false) }
                dir.deleteRecursively()
            }
        }
    }
}
