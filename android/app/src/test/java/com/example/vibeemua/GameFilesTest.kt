package com.example.vibeemua

import java.io.File
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Test

class GameFilesTest {
    @Test fun mbc6ImportsKeepOnlyTheFlashThatTheNewSaveOmits() {
        val dir = Files.createTempDirectory("vibeemu-import").toFile()
        try {
            val old = File(dir, "old.sav")
            val staged = File(dir, "import.part")
            val original = ByteArray(0x108101) { it.toByte() }
            old.writeBytes(original)
            for (length in listOf(0x8000, 0x108000, original.size)) {
                val incoming = ByteArray(length) { 7 }
                staged.writeBytes(incoming)
                var validated = false
                staged.completePartialSave(old, original.size) {
                    assertEquals(old, it)
                    validated = true
                }
                assertEquals(length < original.size, validated)
                assertArrayEquals(incoming + original.copyOfRange(length, original.size), staged.readBytes())
                assertArrayEquals(original, old.readBytes())
            }

            staged.writeBytes(ByteArray(0x8000))
            assertTrue(runCatching {
                staged.completePartialSave(old, original.size) { error("Invalid current save") }
            }.isFailure)
            assertEquals(0x8000L, staged.length())
            assertArrayEquals(original, old.readBytes())
        } finally {
            dir.deleteRecursively()
        }
    }
}
