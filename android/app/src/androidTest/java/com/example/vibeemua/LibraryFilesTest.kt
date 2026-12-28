package com.example.vibeemua

import android.graphics.Bitmap
import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File

class LibraryFilesTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private fun isolated(test: GameInstancesRepository.(File) -> Unit) {
        val dir = File(context.cacheDir, "library-storage-${System.nanoTime()}").apply { mkdirs() }
        try { GameInstancesRepository(context, File(dir, "library")).test(dir) }
        finally { dir.deleteRecursively() }
    }

    @Test fun interruptedLegacyIndexAndCorruptionAreHandledWithoutOverwriting() = isolated { dir ->
        ensureRoot()
        val legacy = File(dir, "library/instances.json.tmp")
        legacy.writeText("""[{"id":"test-1","nickname":"Previous game","romDisplayName":"a.gb","createdAtMillis":20}]""")
        assertEquals("Previous game", list().single().nickname)
        toggleFavorite("test-1")
        assertTrue(list().single().favorite)
        assertFalse(legacy.exists())
        val index = File(dir, "library/instances.json")
        for (bad in listOf("[!", """[{"id":"..","nickname":"x","romDisplayName":"y"}]""")) {
            index.writeText(bad)
            assertTrue(runCatching { demo() }.isFailure)
            assertEquals(bad, index.readText())
        }
        assertTrue(runCatching { instanceDir("../test") }.isFailure)
    }

    @Test fun revisedDemoKeepsThePreviousFlightAndItsStates() = isolated {
        val prior = demo()
        val old = romFile(prior.id).readBytes().apply { this[lastIndex] = (last() + 1).toByte() }
        romFile(prior.id).writeBytes(old)
        val state = File(stateDirectory(prior.id), "old.vstate")
        check(state.parentFile!!.mkdirs())
        state.writeBytes(byteArrayOf(9, 8, 7))
        assertFalse(isCurrentDemo(prior))
        val next = demo()
        assertNotEquals(prior.id, next.id)
        assertTrue(isCurrentDemo(next))
        assertEquals(next, demo())
        assertEquals(2, list().size)
        assertArrayEquals(old, romFile(prior.id).readBytes())
        assertArrayEquals(byteArrayOf(9, 8, 7), state.readBytes())
    }

    @Test fun validateBeforeReplacingAndRestoreBatteryBackups() = isolated { dir ->
        val rom = File(dir, "source.gb")
        val cart = ByteArray(32768).apply { this[0x147] = 3; this[0x149] = 2 }
        rom.writeBytes(cart)
        val game = createFromRomUri(Uri.fromFile(rom), "A.gb", "Adventure")
        val id = game.id
        val save = File(dir, "input.sav")
        val original = ByteArray(8192) { 18 }
        val replacement = ByteArray(8192) { 54 }
        savFile(id).writeBytes(original)
        save.writeBytes(replacement)
        assertTrue(importSavFromUri(id, Uri.fromFile(save)))
        assertArrayEquals(original, backupFile(id).readBytes())
        assertArrayEquals(replacement, savFile(id).readBytes())
        save.writeBytes(byteArrayOf(4))
        assertTrue(runCatching { importSavFromUri(id, Uri.fromFile(save)) }.isFailure)
        assertArrayEquals(original, backupFile(id).readBytes())
        assertArrayEquals(replacement, savFile(id).readBytes())
        restoreBackup(id)
        assertArrayEquals(original, savFile(id).readBytes())
        for (bad in listOf(byteArrayOf(3), ByteArray(32768), cart.clone().apply { this[0x147] = 0x42 })) {
            rom.writeBytes(bad)
            assertTrue(runCatching { replaceRomFromUri(id, Uri.fromFile(rom), "B.gb") }.isFailure)
            assertArrayEquals(cart, romFile(id).readBytes())
            assertEquals(game, get(id))
        }
        cart[0x134] = 65
        rom.writeBytes(cart)
        replaceRomFromUri(id, Uri.fromFile(rom), "B.gb")
        assertArrayEquals(cart, romFile(id).readBytes())
        assertArrayEquals(original, savFile(id).readBytes())
        assertEquals("B.gb", get(id)?.romDisplayName)
        assertTrue(instanceDir(id).listFiles().orEmpty().none { it.name.endsWith(".part") })
    }

    @Test fun streamLimitsApplyEvenAtBlockBoundary() {
        val output = ByteArrayOutputStream()
        ByteArrayInputStream(ByteArray(8192)).copyLimited(output, 8192)
        assertEquals(8192, output.size())
        assertTrue(runCatching { ByteArrayInputStream(ByteArray(8193)).copyLimited(output, 8192) }.isFailure)
    }

    @Test fun offlineDemoOpensOnceAndRendersItsOwnCover() = isolated {
        val demo = demo()
        assertEquals(demo, this.demo())
        assertTrue(demo.features?.let { it.color && it.superGameBoy && !it.battery } == true)
        val emulator = Emulator()
        try {
            assertTrue(emulator.loadRomFromFile(romFile(demo.id).absolutePath, EmulationMode.ForceCgb, emptyMap()))
            val pixels = IntArray(FrameSize.MAX_PIXELS)
            repeat(150) { emulator.renderFrame(pixels) }
            assertEquals(FrameSize(160, 144), emulator.copyFrame(pixels))
            assertTrue(pixels.take(160 * 144).distinct().size >= 8)
            if (InstrumentationRegistry.getArguments().getString("gallery") == "true") {
                val png = File(context.getExternalFilesDir(null), "cloudrise.png")
                png.outputStream().use {
                    Bitmap.createBitmap(pixels, 160, 144, Bitmap.Config.ARGB_8888)
                        .compress(Bitmap.CompressFormat.PNG, 100, it)
                }
            }
        } finally { emulator.close(save = false) }
    }
}
