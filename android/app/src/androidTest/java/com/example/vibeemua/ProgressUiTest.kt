package com.example.vibeemua

import android.content.ContextWrapper
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import com.example.vibeemua.ui.theme.VibeEmuATheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File

class ProgressUiTest {
    @get:Rule val ui = createComposeRule()

    private fun screen(content: @Composable () -> Unit) {
        ui.setContent { VibeEmuATheme { PlayerSurface { content() } } }
    }

    @Test fun menuKeepsBackupAndRestoreDistinct() {
        var chosen = ""
        screen {
            ProgressMenu(ProgressActions({ chosen = "save" }, { chosen = "open" }))
        }
        for ((item, expected) in listOf("Back up progress…" to "save", "Restore progress…" to "open")) {
            ui.onNodeWithContentDescription("Library backup").performClick()
            ui.onNodeWithText(item).performClick()
            ui.runOnIdle { assertEquals(expected, chosen) }
        }
    }

    private fun inLibrary(test: (ContextWrapper, GameInstancesRepository) -> Unit) {
        val app = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(app.cacheDir, "restore-screen-${System.nanoTime()}").apply { check(mkdir()) }
        val context = object : ContextWrapper(app) {
            override fun getFilesDir() = root
        }
        try {
            test(context, GameInstancesRepository(context))
        } finally { root.deleteRecursively() }
    }

    @Test fun changingBoxArtNeverInvokesRomOrSaveActionsAndRemovalCanBeCanceled() = inLibrary { context, library ->
        val rom = progressCartridge(context.filesDir)
        val game = library.createFromRomUri(Uri.fromFile(rom), "Airship.gb", "Night flight")
        val save = library.savFile(game.id)
        val previous = ByteArray(32768) { 19 }
        val current = ByteArray(32768) { 23 }
        val transfer = File(context.filesDir, "Night flight.sav")
        save.writeBytes(previous)
        transfer.writeBytes(current)
        library.importSavFromUri(game.id, Uri.fromFile(transfer))
        library.markPlayed(game.id)
        library.exportSavToUri(game.id, Uri.fromFile(transfer))
        fun entry() = library.libraryEntry(checkNotNull(library.get(game.id)))
        val row = mutableStateOf(entry())
        var picked = 0
        var removed = 0
        screen {
            GameDetails(row.value, library, saveSession = false,
                back = { fail() }, play = { fail() }, favorite = { fail() }, export = { fail() },
                chooseArt = { picked++ }, removeArt = { removed++ }, choose = { fail() })
        }
        fun tap(label: String) = ui.onNodeWithText(label).performScrollTo().performClick()
        ui.onNodeWithText("Remove box art").assertDoesNotExist()
        tap("Add box art…")
        val image = File(context.filesDir, "cover.png")
        context.resources.openRawResource(R.drawable.cloudrise).use { input ->
            image.outputStream().use { input.copyTo(it) }
        }
        library.setBoxArt(game.id, Uri.fromFile(image))
        val updated = entry()
        ui.runOnIdle {
            assertEquals(1, picked)
            row.value = updated
        }
        ui.onNodeWithText("Export in-game save (.sav)").assertIsEnabled()
        ui.onNodeWithText("Restore previous save").assertIsEnabled()
        ui.onNodeWithText(game.nickname).performScrollTo()
        ui.captureGallery("in-game-save")
        tap("Change box art…")
        tap("Remove box art")
        ui.onNodeWithText("Cancel").performClick()
        ui.runOnIdle { assertEquals(0, removed) }
        tap("Remove box art")
        ui.onNodeWithText("Remove").performClick()
        ui.runOnIdle {
            assertEquals(2, picked)
            assertEquals(1, removed)
        }
        library.setBoxArt(game.id, null)
        val cleared = entry()
        ui.runOnIdle { row.value = cleared }
        ui.onNodeWithText("Add box art…").assertExists()
        assertArrayEquals(previous, library.backupFile(game.id).readBytes())
        assertArrayEquals(current, save.readBytes())
        assertArrayEquals(current, transfer.readBytes())
        assertArrayEquals(rom.readBytes(), library.romFile(game.id).readBytes())
    }

    @Test fun matchingNamesIdentifyWhichPlaythroughNeedsEachRom() = inLibrary { context, library ->
        val root = context.filesDir
        val rom = progressCartridge(root)
        val first = rom.readBytes()
        val key = rom.romKey()
        for (name in listOf("Day", "Night")) library.createFromRomUri(Uri.fromFile(rom), rom.name, name)
        rom.writeBytes(first.clone().also { it[0x200] = 1 })
        library.createFromRomUri(Uri.fromFile(rom), rom.name, "Patched")
        val zip = ByteArrayOutputStream().apply { library.writeProgress(root, TouchStyle(), this) }
        val target = GameInstancesRepository(context, File(root, "fresh"))
        ProgressRestore.prepare(context, target, zip.toByteArray().inputStream()).use { preview ->
            val current = mutableStateOf(preview)
            var requested: String? = null
            screen {
                RestoreProgressDialog(current.value, TouchStyle(), false, { requested = it }, {}) { _, _, _ -> fail() }
            }
            val find = hasText("Locate ${rom.name}…")
            ui.onAllNodes(find).assertCountEquals(2)
            ui.onNodeWithText("Restore").assertIsNotEnabled()
            val names = hasText("Day", substring = true) and hasText("Night", substring = true)
            ui.onNode(find and hasAnySibling(names)).performClick()
            ui.runOnIdle { assertEquals(key, requested) }
            val attached = preview.attach(key, first.inputStream())
            ui.runOnIdle { current.value = attached }
            ui.onNodeWithText("Day").assertIsOn()
            ui.onNodeWithText("Night").assertIsOn()
            ui.onNodeWithText("Restore").assertIsEnabled()
            ui.onNode(find).performClick()
            ui.runOnIdle { assertEquals(rom.romKey(), requested) }
        }
    }

    @Test fun previewShowsBothCopiesAndProtectsExistingLayouts() = inLibrary { context, library ->
        val root = context.filesDir
        val rom = progressCartridge(root)
        val games = listOf("Morning flight", "Night flight").mapIndexed { i, name ->
            val game = library.createFromRomUri(Uri.fromFile(rom), rom.name, name)
            library.savFile(game.id).writeBytes(ByteArray(32768) { (i + 1).toByte() })
            game
        }
        val originals = library.list()
        val backup = ByteArrayOutputStream().apply { library.writeProgress(root, TouchStyle(), this) }
        ProgressRestore.prepare(context, library, backup.toByteArray().inputStream()).use { preview ->
            val game = games.first()
            val row = preview.available.single { it.game.nickname == "${game.nickname} (restored)" }
            val layout = TouchStyle().let { it.copy(haptics = !it.haptics) }
            var canceled = false
            var copied: Set<String>? = null
            screen {
                RestoreProgressDialog(preview, layout, false, { fail("Already located") }, { canceled = true }) {
                        selected, prints, controls ->
                    assertFalse(prints)
                    assertFalse(controls)
                    copied = selected
                }
            }
            val choice = ui.onNodeWithText("${game.nickname} (restored)")
            val other = ui.onNodeWithText("${games.last().nickname} (restored)")
            choice.assertIsOn()
            other.assertIsOn()
            ui.onAllNodesWithText("In-game save").assertCountEquals(2)
            ui.onNodeWithText("Replace button layouts and touch settings").assertIsOff()
            ui.captureGallery("restore-progress")
            choice.performScrollTo().performClick()
            ui.onNodeWithText("Restore").assertIsEnabled()
            other.performScrollTo().performClick()
            ui.onNodeWithText("Restore").assertIsNotEnabled()
            choice.performScrollTo().performClick()
            ui.onNodeWithText("Restore").performClick()
            ui.runOnIdle {
                assertEquals(setOf(row.game.id), copied)
                assertNotEquals(game.id, row.game.id)
                assertFalse(canceled)
            }
            assertEquals(originals, library.list())
        }
    }
}
