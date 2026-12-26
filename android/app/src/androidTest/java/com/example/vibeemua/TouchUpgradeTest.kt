package com.example.vibeemua

import android.content.Context
import android.content.ContextWrapper
import android.content.SharedPreferences
import androidx.core.content.edit
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import java.io.File

/** Read the old on-disk keys directly. Using today's writer to create the
 * fixture would let an accidental rename pass both halves of the test. */
class TouchUpgradeTest {
    private fun isolated(test: (Context, SharedPreferences) -> Unit) {
        val app = InstrumentationRegistry.getInstrumentation().targetContext
        val name = "touch-upgrade-${System.nanoTime()}"
        val files = File(app.cacheDir, name).apply { check(mkdir()) }
        val settings = app.getSharedPreferences(name, Context.MODE_PRIVATE)
        val context = object : ContextWrapper(app) {
            override fun getFilesDir() = files
            override fun getSharedPreferences(name: String, mode: Int): SharedPreferences {
                assertEquals("vibeEmuA_options", name)
                return settings
            }
        }
        try {
            test(context, settings)
        } finally {
            app.deleteSharedPreferences(name)
            files.deleteRecursively()
        }
    }

    @Test fun existingLibraryAndControlsSurviveEditingAndResettingLayouts() = isolated { app, prefs ->
        val directory = File(app.filesDir, "instances")
        val game = File(directory, "test-1").apply { check(mkdirs()) }
        val index = File(directory, "instances.json")
        index.writeText("""[{"id":"test-1","nickname":"My game","romDisplayName":"a.gb","favorite":true}]""")
        val files = listOf("rom.sav", "previous.sav", "rom.rtc", "states/quick.vstate").mapIndexed { i, path ->
            File(game, path).apply { parentFile!!.mkdirs(); writeBytes(ByteArray(32) { (i + it).toByte() }) }
        } + index
        val before = files.associateWith { it.readBytes() }
        prefs.edit(commit = true) {
            putBoolean("built_in_boot", false)
            putInt("volume", 57)
            putInt("fast_forward", 800)
            putInt("touch_size", 93)
            putInt("touch_opacity", 72)
            putInt("touch_height", -23)
            putBoolean("touch_mirror", true)
            putBoolean("touch_haptics", false)
            putString("unknown_setting", "keep")
        }
        val old = prefs.all
        val repository = OptionsRepository(app)
        val original = repository.load()
        assertEquals(old, prefs.all)
        assertEquals(TouchStyle(93, 72, -23, mirror = true, haptics = false, diagonal = 45), original.touch)
        assertFalse(original.builtInBoot)
        assertEquals(800, original.fastForward)
        val changed = original.copy(touch = original.touch.copy(
            portrait = mapOf(TouchGroup.DPad to ButtonPosition(.31f, .49f, 96)),
            landscape = mapOf(TouchGroup.FastForward to ButtonPosition(.91f, .6f, 120)),
            diagonal = 18,
        ))
        repository.save(changed, original)
        assertEquals(changed, OptionsRepository(app).load())
        assertEquals(.31f, prefs.getFloat("touch_portrait_dpad_x", -1f), 0f)
        assertEquals(120, prefs.getInt("touch_landscape_fast_forward_size", -1))
        repository.save(original, changed)
        assertEquals(original, OptionsRepository(app).load())
        assertEquals(old + ("touch_diagonal" to 45), prefs.all)
        val hidden = original.copy(showTouch = false, hideTouchWithController = false)
        repository.save(hidden, original)
        assertEquals(hidden, OptionsRepository(app).load())
        assertEquals(old + mapOf("touch_diagonal" to 45, "touch_enabled" to false,
            "hide_touch_with_controller" to false), prefs.all)
        val library = GameInstancesRepository(app)
        val entry = library.list().single()
        assertTrue(entry.favorite)
        assertEquals("My game", entry.nickname)
        assertEquals(files.first(), library.savFile(entry.id))
        before.forEach { (file, bytes) -> assertArrayEquals(file.name, bytes, file.readBytes()) }
    }

    @Test fun partialLayoutDoesNotResetOtherButtonsOrChangeAnOlderBootChoice() = isolated { app, prefs ->
        File(app.filesDir, "instances").apply { mkdirs(); resolve("instances.json").writeText("[]") }
        val repository = OptionsRepository(app)
        assertFalse(repository.load().builtInBoot)
        prefs.edit(commit = true) {
            putString("touch_diagonal", "invalid")
            putFloat("touch_portrait_dpad_x", .1f) // no y
            putFloat("touch_portrait_ab_x", Float.NaN)
            putFloat("touch_portrait_ab_y", .4f)
            putFloat("touch_landscape_select_start_x", .75f)
            putFloat("touch_landscape_select_start_y", .91f)
            putInt("touch_landscape_select_start_size", 500)
        }
        val saved = prefs.all.filterKeys { it.startsWith("touch_") }
        val original = repository.load()
        assertEquals(45, original.touch.diagonal)
        assertTrue(original.touch.portrait.isEmpty())
        assertEquals(mapOf(TouchGroup.StartSelect to ButtonPosition(.75f, .91f, 140)), original.touch.landscape)
        repository.save(original.copy(volume = 32), original)
        assertEquals(saved, prefs.all.filterKeys { it.startsWith("touch_") })
        val current = repository.load()
        repository.save(current.copy(touch = current.touch.copy(size = 96)), current)
        assertEquals(saved + ("touch_size" to 96), prefs.all.filterKeys { it.startsWith("touch_") })
        assertFalse(OptionsRepository(app).load().builtInBoot)
    }
}
