package com.example.vibeemua

import android.content.ContentValues
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import java.io.File

class ViewRomTest {
    @get:Rule val ui = createEmptyComposeRule()
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val binary = "application/octet-stream"

    @Suppress("DEPRECATION")
    private fun matches(path: String, type: String? = binary): Boolean {
        val intent = Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(path), type)
            .setPackage(context.packageName)
        return context.packageManager.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY)
            .any { it.activityInfo.name == MainActivity::class.java.name }
    }

    @Test fun androidMatchesRomNamesAndTypesWithoutClaimingEveryFile() {
        val provider = "content://org.example.files/Download/"
        for (name in listOf("game.gb", "game.gbc", "GAME.GB", "GAME.GBC", "Game.v2.gb")) {
            assertTrue(name, matches(provider + name))
            assertTrue(name, matches(provider + name, null))
        }
        if (Build.VERSION.SDK_INT >= 31) assertTrue(matches(provider + "test.v2.1.Game.GbC"))
        for (type in listOf("application/x-gameboy-rom", "application/x-gameboy-color-rom",
            "application/x-gb-rom", "application/x-gbc-rom")) assertTrue(matches(provider + "15", type))
        assertTrue(matches("content://com.android.providers.downloads.documents/document/msf%3A15"))
        assertTrue(matches("content://media/external/file/15"))
        for (name in listOf("game.gba", "game.gbc.zip", "game.sav", "gameXgb", "arbitrary.bin", "unrelated")) {
            assertFalse(name, matches(provider + name))
            assertFalse(name, matches(provider + name, null))
        }
        assertFalse(matches("content://media/external/images/15", "image/png"))
        assertFalse(matches("https://example.org/game.gb"))
        assertFalse(matches("file:///data/local/tmp/game.gb"))
    }

    @Test fun explicitIntentsCannotReadPrivatePathsOrUnsharedDocuments() {
        for (path in listOf("file:///data/local/tmp/game.gb", "https://example.org/demo.gbc",
            "android.resource://${context.packageName}/demo", "content://${context.packageName}.screenshots/images/game.gb",
            "content://org.example.files/without-permission.gb")) {
            assertTrue(path, runCatching { context.grantedRom(Uri.parse(path)) }.isFailure)
        }
    }

    @Test fun fileComparisonIncludesEveryByteEvenWithAPartialBlock() {
        val left = File.createTempFile("original", ".gb", context.cacheDir)
        val right = File.createTempFile("renamed", ".gbc", context.cacheDir)
        try {
            val cart = ByteArray(DEFAULT_BUFFER_SIZE * 2 + 9) { it.toByte() }
            assertFalse(sameContents(left, right))
            left.writeBytes(cart)
            right.writeBytes(cart)
            assertTrue(sameContents(left, right))
            cart[cart.lastIndex]++
            right.writeBytes(cart)
            assertFalse(sameContents(left, right))
            right.writeBytes(cart.copyOf(cart.size - 1))
            assertFalse(sameContents(left, right))
        } finally {
            left.delete()
            right.delete()
        }
    }

    // Own the fixtures we create. Never require storage permissions or modify
    // existing Downloads, even if this runs on an emulator with other files.
    @androidx.annotation.RequiresApi(29)
    private fun <T> download(name: String, bytes: ByteArray, block: (Uri) -> T): T {
        val resolver = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, binary)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val uri = checkNotNull(resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values))
        try {
            checkNotNull(resolver.openOutputStream(uri)).use { it.write(bytes) }
            values.clear()
            values.put(MediaStore.MediaColumns.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            context.grantUriPermission(context.packageName, uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            return block(uri)
        } finally {
            context.revokeUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            resolver.delete(uri, null, null)
        }
    }

    private fun view(uri: Uri) = Intent(context, MainActivity::class.java)
        .setAction(Intent.ACTION_VIEW).setDataAndType(uri, binary)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)

    @Test @SdkSuppress(minSdkVersion = 29)
    fun providerNamesAndExactCopiesProtectPatchedGamesAndSeparateSaves() {
        val dir = File(context.cacheDir, "view-rom-${System.nanoTime()}").apply { mkdirs() }
        val repo = GameInstancesRepository(context, File(dir, "library"))
        val original = context.openDemo().use { it.readBytes() }
        try {
            download("Control-${dir.name}.bin", original) { uri ->
                assertTrue(runCatching { repo.prepareOpen(ViewRom.Read(uri, binary)) }.isFailure)
            }
            download("Control-${dir.name}.gb", ByteArray(20)) { uri ->
                assertTrue(runCatching { repo.prepareOpen(ViewRom.Read(uri, binary)) }.isFailure)
            }
            assertTrue(repo.list().isEmpty())
            download("Game.v1.${dir.name}.GBC", original) { uri ->
                val first = repo.prepareOpen(ViewRom.Read(uri, binary))
                val added = first.source.use { repo.addPrepared(first, "First") }
                val second = repo.createFromRomUri(uri, "Another name.gb", "Second")
                repo.rename(added.id, "Renamed")
                repo.toggleFavorite(added.id)
                repo.markPlayed(second.id)
                val before = repo.list()
                val matches = repo.prepareOpen(ViewRom.Read(uri, binary))
                assertNull(matches.source)
                assertEquals(listOf("Second", "Renamed"), matches.matches.map { it.nickname })
                assertEquals(before, repo.list())
                val changed = original.copyOf().also { it[it.lastIndex]++ }
                checkNotNull(context.contentResolver.openOutputStream(uri, "wt")).use { it.write(changed) }
                val patch = repo.prepareOpen(ViewRom.Read(uri, binary))
                patch.source.use { assertTrue(patch.matches.isEmpty()) }
                assertArrayEquals(original, repo.romFile(added.id).readBytes())
                assertEquals(before, repo.list())
            }
        } finally { dir.deleteRecursively() }
    }

    @Test @SdkSuppress(minSdkVersion = 29)
    fun libraryMatchesKeepTheirOwnSaveAndOfferEachPlaythrough() {
        val repo = GameInstancesRepository(context)
        val stamp = System.nanoTime().toString()
        val bytes = ByteArray(32768).apply {
            // A stationary MBC1 game with battery RAM. No writes between load and flush.
            this[0x100] = 0x18
            this[0x101] = 0xfe.toByte()
            this[0x147] = 3
            this[0x149] = 3
            stamp.encodeToByteArray().copyInto(this, size - stamp.length)
        }
        val save = ByteArray(32768) { 0x27 }
        val otherSave = ByteArray(32768) { 0x45 }
        val added = mutableListOf<GameInstance>()
        val before = repo.list()
        val external = "Renamed-$stamp.GBC"
        try {
            download(external, bytes) { uri ->
                val first = repo.createFromRomUri(uri, "Original.gb", "First run").also { added.add(it) }
                repo.toggleFavorite(first.id)
                repo.savFile(first.id).writeBytes(save)
                lateinit var second: GameInstance
                ActivityScenario.launch<MainActivity>(view(uri)).use { activity ->
                    lateinit var vm: EmulatorViewModel
                    activity.onActivity { vm = ViewModelProvider(it)[EmulatorViewModel::class.java] }
                    ui.waitUntil(30_000) { vm.game?.id == first.id && !vm.emulator.isPaused() }
                    assertTrue(repo.get(first.id)!!.favorite)
                    assertEquals(before.size + 1, repo.list().size)
                    second = repo.createFromRomUri(uri, "Second.gb", "Second run").also { added.add(it) }
                    repo.savFile(second.id).writeBytes(otherSave)
                    activity.onActivity { it.startActivity(view(uri)) }
                    ui.waitUntil(30_000) { ui.onAllNodesWithText("Choose a playthrough").fetchSemanticsNodes().isNotEmpty() }
                    ui.onNodeWithText("Playing now").assertExists()
                    ui.onNodeWithText("Second run").performScrollTo().performClick()
                    ui.waitUntil(30_000) { vm.game?.id == second.id && !vm.emulator.isPaused() }
                    assertArrayEquals(save, repo.savFile(first.id).readBytes())
                    assertArrayEquals(otherSave, repo.savFile(second.id).readBytes())
                    assertEquals(before.size + 2, repo.list().size)
                }
                assertArrayEquals(save, repo.savFile(first.id).readBytes())
                assertArrayEquals(otherSave, repo.savFile(second.id).readBytes())
            }
        } finally {
            repo.list().filter { game ->
                added.any { it.id == game.id } || game.romDisplayName == external && before.none { it.id == game.id }
            }.forEach { repo.deleteInstance(it.id) }
        }
    }

    @Test @SdkSuppress(minSdkVersion = 29)
    fun openFromFilesSurvivesRotationAndDoesNotRestartTheActiveGame() {
        val repo = GameInstancesRepository(context)
        val name = "Test-View-${System.nanoTime()}"
        val before = repo.list()
        val bytes = context.openDemo().use { it.readBytes() }
        name.encodeToByteArray().copyInto(bytes, bytes.size - name.length)
        fun waitForText(value: String) = ui.waitUntil(30_000) {
            ui.onAllNodesWithText(value).fetchSemanticsNodes().isNotEmpty()
        }
        try {
            download("$name.gb", bytes) { uri ->
                ActivityScenario.launch<MainActivity>(view(uri)).use { activity ->
                    lateinit var vm: EmulatorViewModel
                    lateinit var library: LibraryModel
                    activity.onActivity {
                        vm = ViewModelProvider(it)[EmulatorViewModel::class.java]
                        library = ViewModelProvider(it)[LibraryModel::class.java]
                    }
                    waitForText("Add and play")
                    ui.onNode(hasSetTextAction()).performTextReplacement("My test game")
                    activity.recreate()
                    waitForText("Add and play")
                    ui.onNodeWithText("My test game").assertExists()
                    ui.onNodeWithText("Add and play").performClick()
                    ui.waitUntil(30_000) { vm.game != null && !vm.emulator.isPaused() }
                    val current = checkNotNull(vm.game)
                    assertEquals("My test game", current.nickname)
                    assertEquals(before.size + 1, repo.list().size)
                    // Verify that a repeat launch targets this same Activity.
                    val delivered = java.util.concurrent.atomic.AtomicBoolean()
                    activity.onActivity {
                        it.addOnNewIntentListener { delivered.set(true) }
                        it.startActivity(view(uri))
                    }
                    ui.waitUntil(30_000) { delivered.get() && !vm.emulator.isPaused() && library.incoming == null }
                    activity.onActivity { assertSame(vm, ViewModelProvider(it)[EmulatorViewModel::class.java]) }
                    assertSame(current, vm.game)
                    assertEquals(before.size + 1, repo.list().size)
                    download("$name-other.gbc", bytes.copyOf().also { it[it.lastIndex]++ }) { other ->
                        activity.onActivity { it.startActivity(view(other)) }
                        waitForText("Add and play")
                        assertTrue(vm.emulator.isPaused())
                        ui.onNodeWithText("Cancel").performClick()
                        ui.waitUntil(30_000) { !vm.emulator.isPaused() }
                        assertSame(current, vm.game)
                        assertEquals(before.size + 1, repo.list().size)
                    }
                }
            }
        } finally {
            repo.list().filter { game -> game.romDisplayName == "$name.gb" && before.none { it.id == game.id } }
                .forEach { repo.deleteInstance(it.id) }
        }
    }
}
