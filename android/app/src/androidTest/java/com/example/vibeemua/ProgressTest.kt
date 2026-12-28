package com.example.vibeemua

import android.content.ContextWrapper
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import android.util.Base64
import androidx.compose.ui.geometry.Offset
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

internal fun progressCartridge(root: File) = File(root, "same-name.gb").apply {
    writeBytes(ByteArray(32768).apply {
        this[0x100] = 0x18
        this[0x101] = 0xfe.toByte()
        this[0x147] = 3
        this[0x149] = 3
    })
}

class ProgressTest {
    private val apk = InstrumentationRegistry.getInstrumentation().targetContext
    private val controls = TouchStyle(
        diagonal = 17, snap = true,
        portrait = mapOf(TouchGroup.Actions to ButtonPosition(.8f, .69f, 109, ActionPair(-.4f, .48f, false))),
        customLandscape = PadLayout(mapOf(
            Control.Screen to ControlSpec(Offset(.48f, .5f)),
            Control.TurboA to ControlSpec(Offset(.91f, .65f), 102f, 63, rate = 11, toggle = true),
        )),
    )

    private fun isolated(test: (ContextWrapper, GameInstancesRepository) -> Unit) {
        val root = File(apk.cacheDir, "progress-test-${System.nanoTime()}").apply { check(mkdir()) }
        val context = object : ContextWrapper(apk) {
            override fun getFilesDir() = root
        }
        try {
            Executors.newSingleThreadExecutor { block -> Thread(null, block, "ProgressTest", 16L * 1024 * 1024) }
                .asCoroutineDispatcher().use { worker ->
                    runBlocking(worker) { test(context, GameInstancesRepository(context)) }
                }
        } finally { root.deleteRecursively() }
    }

    private fun GameInstancesRepository.play(id: String, block: Emulator.() -> Unit) {
        val emu = Emulator()
        try {
            assertTrue(emu.loadRomFromFile(romFile(id).path, EmulationMode.ForceDmg, emptyMap()))
            emu.block()
        } finally { emu.close(save = false) }
    }

    private fun GameInstancesRepository.pack(files: File) = ByteArrayOutputStream().apply {
        writeProgress(files, controls, this)
    }.toByteArray()

    private fun entries(bytes: ByteArray): Map<String, ByteArray> = buildMap {
        ZipInputStream(bytes.inputStream()).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                put(entry.name, zip.readBytes())
            }
        }
    }

    private fun encode(files: Map<String, ByteArray>): ByteArray {
        val data = ByteArrayOutputStream()
        ZipOutputStream(data).use { zip ->
            for ((path, content) in files) {
                zip.putNextEntry(ZipEntry(path))
                zip.write(content)
                zip.closeEntry()
            }
        }
        return data.toByteArray()
    }

    @Test fun roundTripKeepsBothPlaythroughsManualSlotsAndActiveCheckpointsSeparate() = isolated { context, library ->
        val files = context.filesDir
        val rom = progressCartridge(files)
        val originals = listOf("Day", "Night").mapIndexed { i, name ->
            val game = library.createFromRomUri(Uri.fromFile(rom), rom.name, name)
            val id = game.id
            library.savFile(id).writeBytes(ByteArray(32768) { (i + 1).toByte() })
            library.backupFile(id).writeBytes(ByteArray(32768) { (i + 33).toByte() })
            File(library.instanceDir(id), "unexpected.token").writeText("excluded")
            library.play(id) {
                repeat(i + 3) { advanceFrame() }
                checkedState(library.stateDirectory(id), 1, 1)
                advanceFrame()
                checkedState(library.stateDirectory(id), 1, 11)
                checkedState(library.stateDirectory(id), 2, 1)
                library.lastSession(id).save(this)
                advanceFrame()
                library.lastSession(id).save(this)
            }
            game
        }
        library.toggleFavorite(originals.first().id)
        val bytes = library.pack(files)
        val archive = entries(bytes)
        assertFalse(archive.keys.any { it.endsWith(".gb") || it.contains("token") })
        assertEquals(2, archive.keys.count { it.endsWith("/session/b.vstate") })
        assertEquals(0, archive.keys.count { it.endsWith("/session/a.vstate") })
        ProgressRestore.prepare(context, library, bytes.inputStream()).use { preview ->
            assertEquals(controls, preview.progress.touch)
            assertEquals(2, preview.available.size)
            assertTrue(preview.available.all { it.slots == 3 && it.hasSession && it.hasBattery })
            library.restore(preview, preview.available.map { it.game.id }.toSet(), false)
        }
        assertEquals(4, library.list().size)
        for ((i, original) in originals.withIndex()) {
            val copy = library.list().single { it.nickname == original.nickname + " (restored)" }
            assertNotEquals(original.id, copy.id)
            assertEquals(i == 0, copy.favorite)
            assertArrayEquals(ByteArray(32768) { (i + 1).toByte() }, library.savFile(original.id).readBytes())
            assertArrayEquals(library.savFile(original.id).readBytes(), library.savFile(copy.id).readBytes())
            assertArrayEquals(library.backupFile(original.id).readBytes(), library.backupFile(copy.id).readBytes())
            library.play(copy.id) {
                library.lastSession(copy.id).resume(this)
                for (slot in listOf(12, 11, 1)) checkedState(library.stateDirectory(copy.id), 2, slot)
            }
        }
    }

    @Test fun boxArtKeepsOriginalProportionsAfterSubsampling() = isolated { context, _ ->
        val file = File(context.filesDir, "cover.png")
        fun checkSize(w: Int, h: Int, expectedWidth: Int, expectedHeight: Int) {
            val source = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.BLUE) }
            file.outputStream().use { assertTrue(source.compress(Bitmap.CompressFormat.PNG, 100, it)) }
            // Exercise the pre-Android 9 decoder even on a current device.
            for (cover in listOf(file.sampleBoxArt(), context.readBoxArt(Uri.fromFile(file)))) {
                assertEquals("$w × $h", expectedWidth, cover.width)
                assertEquals("$w × $h", expectedHeight, cover.height)
            }
        }
        checkSize(1025, 520, 512, 260)
        checkSize(519, 1025, 259, 512)
        checkSize(37, 53, 37, 53)
        checkSize(1, 2048, 1, 512)
    }

    @Test fun boxArtIsOptionalPerCopyAndSurvivesRestoreWithoutReplacingTheLastFrame() = isolated { context, library ->
        val files = context.filesDir
        val rom = progressCartridge(files)
        val first = library.createFromRomUri(Uri.fromFile(rom), rom.name, "Day")
        val second = library.createFromRomUri(Uri.fromFile(rom), rom.name, "Night")
        val screenshot = library.previewFile(first.id).apply { writeText("original preview") }
        val save = library.savFile(first.id).apply { writeBytes(ByteArray(32768) { 17 }) }
        val picture = File(files, "art.png")
        val source = Bitmap.createBitmap(768, 1024, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.BLUE) }
        picture.outputStream().use { assertTrue(source.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        val original = picture.readBytes()
        library.setBoxArt(first.id, Uri.fromFile(picture))
        val art = library.boxArt(first.id)
        val small = BitmapFactory.decodeFile(art.path)
        assertEquals(384, small.width)
        assertEquals(512, small.height)
        assertEquals(Color.BLUE, small.getPixel(192, 256))
        assertFalse(library.boxArt(second.id).exists())
        val before = art.readBytes()
        assertTrue(runCatching { library.setBoxArt(first.id, Uri.fromFile(rom)) }.isFailure)
        assertArrayEquals(before, art.readBytes())

        val backup = library.pack(files)
        assertEquals(1, entries(backup).keys.count { it.endsWith(ART_NAME) })
        ProgressRestore.prepare(context, library, backup.inputStream()).use { preview ->
            library.restore(preview, preview.available.mapTo(mutableSetOf()) { it.game.id }, false)
        }
        val copy = library.list().single { it.nickname == "Day (restored)" }
        val other = library.list().single { it.nickname == "Night (restored)" }
        assertFalse(library.boxArt(other.id).exists())
        assertArrayEquals(before, library.boxArt(copy.id).readBytes())
        library.setBoxArt(first.id, null)
        assertFalse(art.exists())
        assertArrayEquals(original, picture.readBytes())
        assertEquals("original preview", screenshot.readText())
        assertArrayEquals(ByteArray(32768) { 17 }, save.readBytes())
        assertArrayEquals(before, library.boxArt(copy.id).readBytes())
        assertTrue(runCatching { picture.checkBoxArt() }.isFailure)
        assertTrue(runCatching { rom.checkBoxArt() }.isFailure)
    }

    @Test fun restoredNamesStayUniqueAndFitTheNextBackup() = isolated { context, library ->
        val file = progressCartridge(context.filesDir)
        // The first restored suffix would split a surrogate pair.
        val name = "A".repeat(PROGRESS_NAME_LIMIT - " (restored)".length - 1) + "🎈" + "B".repeat(10)
        assertEquals(PROGRESS_NAME_LIMIT, name.length)
        repeat(2) { library.createFromRomUri(Uri.fromFile(file), file.name, name) }
        ProgressRestore.prepare(context, library, library.pack(context.filesDir).inputStream()).use { preview ->
            val names = preview.available.map { it.game.nickname }
            assertTrue(names[0].endsWith(" (restored)"))
            assertTrue(names[1].endsWith(" (restored 2)"))
            assertTrue(names.all { it.length <= PROGRESS_NAME_LIMIT && it == it.toByteArray().decodeToString() })
            library.restore(preview, preview.available.mapTo(mutableSetOf()) { it.game.id }, false)
        }
        ProgressRestore.prepare(context, library, library.pack(context.filesDir).inputStream()).use { preview ->
            assertEquals(4, preview.available.map { it.game.nickname }.distinct().size)
        }
    }

    @Test fun newBatteryWithAnOlderCheckpointBacksUpButCannotResumeOverTheNewSave() = isolated { context, library ->
        val file = progressCartridge(context.filesDir)
        val game = library.createFromRomUri(Uri.fromFile(file), file.name, "Newer save")
        library.savFile(game.id).writeBytes(ByteArray(32768) { 1 })
        library.play(game.id) { library.lastSession(game.id).save(this) }
        val latest = ByteArray(32768) { 2 }
        library.savFile(game.id).writeBytes(latest)
        val backup = library.pack(context.filesDir)
        assertTrue(entries(backup).containsKey("games/0/session/a.vstate"))
        ProgressRestore.prepare(context, library, backup.inputStream()).use { preview ->
            val copy = preview.available.single()
            assertTrue(copy.staleSession)
            assertFalse(copy.hasSession)
            library.restore(preview, setOf(copy.game.id), false)
            assertFalse(library.lastSession(copy.game.id).present)
            assertArrayEquals(latest, library.savFile(copy.game.id).readBytes())
        }
        assertTrue(library.lastSession(game.id).present)
        assertArrayEquals(latest, library.savFile(game.id).readBytes())
    }

    @Test fun identicalFilenameNeedsMatchingContentAndAnInterruptedRestoreLeavesTheIndexUntouched() =
        isolated { context, library ->
            val file = progressCartridge(context.filesDir)
            val game = library.createFromRomUri(Uri.fromFile(file), file.name, "Before")
            val bytes = library.pack(context.filesDir)
            val changed = file.readBytes().apply { this[0x200] = 1 }
            library.romFile(game.id).writeBytes(changed)
            val previous = library.list()
            ProgressRestore.prepare(context, library, bytes.inputStream()).use { preview ->
                assertTrue(preview.available.isEmpty())
                val archived = preview.progress.games.single()
                assertTrue(runCatching { preview.attach(archived.digest, changed.inputStream()) }.isFailure)
                val attached = file.inputStream().use { preview.attach(archived.digest, it) }
                assertEquals(1, attached.available.size)
                val selected = setOf(archived.game.id)
                assertTrue(runCatching { library.restore(preview, selected, false) }.isFailure)
                attached.close()
                assertTrue(runCatching { library.restore(attached, selected, false) }.isFailure)
                assertEquals(previous, library.list())
                assertFalse(library.instanceDir(archived.game.id).exists())
                assertArrayEquals(changed, library.romFile(game.id).readBytes())
            }
        }

    @Test fun aNewLibraryCanLocateOneRevisionForSeveralPlaythroughsAndReuseTheBundledGame() =
        isolated { context, library ->
            val rom = progressCartridge(context.filesDir)
            for (name in listOf("A", "B")) library.createFromRomUri(Uri.fromFile(rom), rom.name, name)
            library.demo()
            val bytes = library.pack(context.filesDir)
            val target = GameInstancesRepository(context, File(context.filesDir, "new"))
            ProgressRestore.prepare(context, target, bytes.inputStream()).use { preview ->
                assertTrue(preview.available.single().game.demo)
                val attached = rom.inputStream().use { preview.attach(rom.romKey(), it) }
                assertEquals(3, attached.available.size)
                target.restore(attached, attached.available.map { it.game.id }.toSet(), false)
                assertEquals(3, target.list().size)
                assertTrue(target.isCurrentDemo(target.list().single { it.demo }))
            }
        }

    @Test fun duplicatePrintAndFavoriteAreKeptOnceAndUnknownFilesStayPrivate() = isolated { context, library ->
        val gallery = printDirectory(context.filesDir).apply { mkdirs() }
        val file = File(gallery, "print-00001710000000000000.png")
        val favorite = File(gallery, "${file.nameWithoutExtension}.favorite")
        // Original 160 × 8 grayscale test strip.
        val strip = Base64.decode("iVBORw0KGgoAAAANSUhEUgAAAKAAAAAICAAAAABb66tyAAAAHElEQVR4nGMIpTJYRWXAMOrAUQeOOnDUgbR1IADjBn2fs14E2gAAAABJRU5ErkJggg==", Base64.DEFAULT)
        file.writeBytes(strip)
        favorite.createNewFile()
        File(gallery, "private.txt").writeText("excluded")
        val bytes = library.pack(context.filesDir)
        assertEquals(setOf("progress.json", "prints/${file.name}"), entries(bytes).keys)
        file.delete()
        favorite.delete()
        repeat(2) {
            ProgressRestore.prepare(context, library, bytes.inputStream()).use { plan ->
                library.restore(plan, emptySet(), true)
            }
        }
        assertEquals(3, gallery.list()!!.size)
        assertArrayEquals(strip, file.readBytes())
        assertTrue(favorite.exists())
    }

    @Test fun rejectTruncatedMissingCorruptAndUnexpectedEntriesBeforeAnyRestore() = isolated { context, library ->
        val file = progressCartridge(context.filesDir)
        val game = library.createFromRomUri(Uri.fromFile(file), file.name, "Original")
        val save = ByteArray(32768) { 7 }
        library.savFile(game.id).writeBytes(save)
        val bytes = library.pack(context.filesDir)
        val map = entries(bytes)
        val payload = "games/0/rom.sav"
        for (bad in listOf(
            bytes.copyOf(bytes.size - 20), encode(map - payload),
            encode(map + (payload to ByteArray(32768))),
            encode(map + ("games/0/../../outside" to save)),
            encode(map + ("games/0/rom.gb" to file.readBytes())),
            encode(map + (payload to ByteArray(SAVE_LIMIT + 1))),
        )) {
            assertTrue(runCatching { ProgressRestore.prepare(context, library, bad.inputStream()).close() }.isFailure)
            assertEquals(listOf(game), library.list())
            assertArrayEquals(save, library.savFile(game.id).readBytes())
        }
    }
}
