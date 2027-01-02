package com.example.vibeemua

import android.content.Context
import android.content.ContextWrapper
import android.content.SharedPreferences
import androidx.compose.ui.geometry.Offset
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

    @Test fun muteAndFastForwardOptionsKeepExistingLayoutsAndVolume() = isolated { app, prefs ->
        val portrait = """{"schema":1,"screen":{"x":0.5,"y":0.3,"scale":60,"opacity":100},
            "a":{"x":0.9,"y":0.7,"scale":85,"opacity":90}}"""
        val landscape = """{"schema":1,"overlay":true,"screen":{"x":0.5,"y":0.5,"scale":70,"opacity":100}}"""
        prefs.edit(commit = true) {
            putString("touch_layout_portrait_v1", portrait)
            putString("touch_layout_landscape_v1", landscape)
            putBoolean("sound_enabled", false)
            putInt("volume", 54)
        }
        val repository = OptionsRepository(app)
        val before = repository.load()
        assertFalse(before.soundEnabled)
        assertEquals(FastForwardAudio.KeepPitch, before.fastForwardAudio)
        val original = requireNotNull(before.touch.customPortrait)
        assertTrue(Control.A in original.parts)
        assertFalse(Control.Mute in original.parts)
        val saved = prefs.all
        val unmuted = before.copy(soundEnabled = true)
        repository.save(unmuted, before)
        assertEquals(saved + ("sound_enabled" to true), prefs.all)
        val audio = before.copy(fastForwardAudio = FastForwardAudio.Mute)
        repository.save(audio, unmuted)
        assertEquals(saved + ("fast_forward_audio" to FastForwardAudio.Mute.name), prefs.all)
        assertEquals(portrait, prefs.getString("touch_layout_portrait_v1", null))
        val shortcut = ControlSpec(Offset(.25f, .8f), scale = 110f, opacity = 75)
        val layout = original.copy(parts = original.parts + (Control.Mute to shortcut))
        val placed = audio.copy(touch = audio.touch.copy(customPortrait = layout))
        repository.save(placed, audio)
        val after = OptionsRepository(app).load()
        assertEquals(placed, after)
        assertEquals(54, after.volume)
        assertEquals(FastForwardAudio.Mute, after.fastForwardAudio)
        assertFalse(after.soundEnabled)
        assertEquals(landscape, prefs.getString("touch_layout_landscape_v1", null))
    }

    @Test fun audioReadsTheOldMuteChoiceUntilThePlayerChangesIt() = isolated { app, prefs ->
        val repository = OptionsRepository(app)
        prefs.edit(commit = true) { putBoolean("mute_fast_forward", true) }
        val old = prefs.all
        val options = repository.load()
        assertEquals(FastForwardAudio.Mute, options.fastForwardAudio)
        assertEquals(old, prefs.all)

        var before = options
        for (mode in listOf(FastForwardAudio.KeepPitch, FastForwardAudio.SpeedUp, FastForwardAudio.Mute)) {
            val next = options.copy(fastForwardAudio = mode)
            repository.save(next, before)
            assertEquals(old + ("fast_forward_audio" to mode.name), prefs.all)
            assertEquals(next, OptionsRepository(app).load())
            before = next
        }
    }

    @Test fun cgbColorsKeepLegacyGridPaletteAndAudioChoices() = isolated { app, prefs ->
        val repository = OptionsRepository(app)
        prefs.edit(commit = true) {
            putString("display_filter", "Grid")
            putString("dmg_palette", "Custom")
            putString("dmg_custom_colors", "202020 404040 808080 FFFFFF")
            putBoolean("mute_fast_forward", true)
        }
        val saved = prefs.all
        var before = repository.load()
        assertEquals(CgbColors.Unfiltered, before.cgbColors)
        assertEquals(ScreenFilter.Grid, before.screenFilter)
        assertEquals(PaletteChoice.Custom, before.dmgPalette.choice)
        assertEquals(saved, prefs.all)
        for (colors in listOf(CgbColors.Lcd, CgbColors.DmgPalette, CgbColors.Unfiltered)) {
            val after = before.copy(cgbColors = colors)
            repository.save(after, before)
            assertEquals(saved + ("cgb_colors" to colors.name), prefs.all)
            assertEquals(after, OptionsRepository(app).load())
            before = after
        }
    }

    @Test fun clockChoiceDefaultsOnWithoutChangingPreviousSavesOrSettings() = isolated { app, prefs ->
        prefs.edit(commit = true) {
            putBoolean("built_in_boot", false)
            putBoolean("save_session", false)
            putString("unknown_setting", "keep")
        }
        val before = prefs.all
        val repository = OptionsRepository(app)
        val options = repository.load()
        assertTrue(options.keepClockRunningOnLoad)
        assertFalse(options.saveSession)
        assertEquals(before, prefs.all)
        val off = options.copy(keepClockRunningOnLoad = false)
        repository.save(off, options)
        assertEquals(before + ("keep_clock_running_on_load" to false), prefs.all)
        assertEquals(off, OptionsRepository(app).load())
        repository.save(options, off)
        assertEquals(options, OptionsRepository(app).load())
    }

    @Test fun slowDownKeepsThePreviousHalfSpeedAndOnlyWritesItsOwnSetting() = isolated { app, prefs ->
        prefs.edit(commit = true) {
            putBoolean("built_in_boot", true)
            putInt("speed_percent", 25)
            putInt("fast_forward", 800)
            putString("unknown_setting", "keep")
        }
        val before = prefs.all
        val repository = OptionsRepository(app)
        val old = repository.load()
        assertEquals(12, old.playbackSpeed(false, true))
        assertEquals(before, prefs.all)
        val custom = old.copy(slowDownPercent = 32)
        repository.save(custom, old)
        assertEquals(before + ("slow_down_percent" to 32), prefs.all)
        assertEquals(custom, OptionsRepository(app).load())
        for (invalid in listOf(-1, 0, 100, Int.MAX_VALUE)) {
            prefs.edit(commit = true) { putInt("slow_down_percent", invalid) }
            assertEquals(old, repository.load())
            assertEquals(invalid, prefs.getInt("slow_down_percent", -2))
        }
    }

    @Test fun integerScalingDefaultsOnAndPreservesAnExplicitChoice() = isolated { app, prefs ->
        val repository = OptionsRepository(app)
        assertTrue(AppOptions().integerScale)
        assertTrue(repository.load().integerScale)
        prefs.edit(commit = true) {
            putBoolean("integer_scale", false)
            putString("touch_layout_landscape_v1", """{"schema":2}""")
            putString("unknown_setting", "keep")
        }
        val before = prefs.all
        val off = OptionsRepository(app).load()
        assertFalse(off.integerScale)
        assertEquals(before, prefs.all)
        val on = off.copy(integerScale = true, touch = off.touch.copy(snap = true))
        repository.save(on, off)
        assertEquals(before + mapOf("integer_scale" to true, "touch_layout_snap" to true), prefs.all)
        assertEquals(on, OptionsRepository(app).load())
        repository.save(on.copy(integerScale = false), on)
        assertEquals(before + ("touch_layout_snap" to true), prefs.all)
        assertFalse(OptionsRepository(app).load().integerScale)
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

    @Test fun groupedPositionsKeepTheirSizeAndCenterWhenUnlinking() = isolated { app, prefs ->
        prefs.edit(commit = true) {
            putBoolean("built_in_boot", true)
            putFloat("touch_portrait_ab_x", .71f)
            putFloat("touch_portrait_ab_y", .42f)
            putInt("touch_portrait_ab_size", 88)
            putFloat("touch_landscape_ab_x", .85f)
            putFloat("touch_landscape_ab_y", .51f)
            putInt("touch_diagonal", 20)
            putString("unknown_key", "keep")
        }
        val old = prefs.all
        val repository = OptionsRepository(app)
        val loaded = repository.load()
        val group = TouchGroup.Actions
        val position = ButtonPosition(.71f, .42f, 88)
        assertEquals(position, loaded.touch.portrait[group])
        assertEquals(ButtonPosition(.85f, .51f, 100), loaded.touch.landscape[group])
        assertEquals(old, prefs.all)

        val split = mapOf(group to position.copy(pair = ActionPair.Default.copy(linked = false)))
        val unlinked = loaded.copy(touch = loaded.touch.copy(portrait = split))
        repository.save(unlinked, loaded)
        assertEquals(old + mapOf("touch_portrait_ab_dx" to .45f, "touch_portrait_ab_dy" to -.23f,
            "touch_portrait_ab_linked" to false), prefs.all)
        assertEquals(unlinked, OptionsRepository(app).load())
        val pair = ActionPair(-.4f, .48f, true)
        val linked = loaded.copy(touch = loaded.touch.copy(portrait = mapOf(group to position.copy(pair = pair))))
        repository.save(linked, unlinked)
        assertEquals(linked, OptionsRepository(app).load())
        repository.save(loaded, linked)
        assertEquals(old, prefs.all)
        repository.save(unlinked, loaded)
        repository.save(loaded.copy(touch = loaded.touch.copy(portrait = emptyMap())), unlinked)
        assertEquals(old.filterKeys { !it.startsWith("touch_portrait_ab_") }, prefs.all)
    }

    @Test fun invalidSpacingFallsBackToLinkedButtonsWithoutRewritingTheLayout() = isolated { app, prefs ->
        prefs.edit(commit = true) {
            putFloat("touch_portrait_ab_x", .72f)
            putFloat("touch_portrait_ab_y", .41f)
            putInt("touch_portrait_ab_size", 98)
            putFloat("touch_portrait_ab_dy", .1f)
            putBoolean("touch_portrait_ab_linked", false)
        }
        val repository = OptionsRepository(app)
        for (value in listOf(null, Float.NaN, Float.POSITIVE_INFINITY, .04f)) {
            if (value != null) prefs.edit(commit = true) { putFloat("touch_portrait_ab_dx", value) }
            val saved = prefs.all
            val loaded = repository.load()
            assertEquals(ButtonPosition(.72f, .41f, 98), loaded.touch.portrait[TouchGroup.Actions])
            repository.save(loaded.copy(touch = loaded.touch.copy(diagonal = 10)), loaded)
            assertEquals(saved + ("touch_diagonal" to 10), prefs.all)
        }
    }

    @Test fun applyingOneLayoutLeavesOlderKeysAndTheOtherOrientationAlone() = isolated { app, prefs ->
        prefs.edit(commit = true) {
            putBoolean("built_in_boot", true)
            putInt("volume", 67)
            putInt("touch_size", 103)
            putInt("touch_opacity", 71)
            putBoolean("touch_mirror", true)
            putInt("touch_diagonal", 19)
            putFloat("touch_portrait_ab_x", .72f)
            putFloat("touch_portrait_ab_y", .4f)
            putFloat("touch_portrait_ab_dx", -.19f)
            putFloat("touch_portrait_ab_dy", -.59f)
            putBoolean("touch_portrait_ab_linked", false)
            putFloat("touch_landscape_fast_forward_x", .18f)
            putFloat("touch_landscape_fast_forward_y", .81f)
            putInt("touch_landscape_fast_forward_size", 138)
            putString("unknown_key", "keep")
        }
        val before = prefs.all
        val repository = OptionsRepository(app)
        val options = repository.load()
        val canvas = LayoutCanvas(411f, 914f, 160f / 144f, options.touch)
        val previous = canvas.resolve(options.touch.customPortrait)
        assertEquals(previous.layout.members(Control.A), setOf(Control.A))
        assertEquals(71, previous.layout.parts.getValue(Control.B).opacity)
        assertEquals(before, prefs.all)
        val custom = canvas.add(previous, Control.TurboA)!!
            .grouped(setOf(Control.A, Control.B), true)
            .change(setOf(Control.TurboA)) { it.copy(rate = 13, toggle = true, opacity = 46) }
            .without(setOf(Control.Start)).copy(overlay = true)
        val changed = options.copy(touch = options.touch.copy(customPortrait = custom, snap = true))
        repository.save(changed, options)
        assertEquals(changed, OptionsRepository(app).load())
        assertEquals(before + mapOf("touch_layout_portrait_v1" to custom.encode(), "touch_layout_snap" to true), prefs.all)
        val reset = changed.copy(touch = changed.touch.copy(customPortrait = PadLayout.Automatic))
        repository.save(reset, changed)
        val reopened = OptionsRepository(app).load()
        assertEquals(reset, reopened)
        assertEquals(LayoutCanvas(411f, 914f, 160f / 144f, TouchStyle()).resolve(null).boxes,
            canvas.resolve(reopened.touch.customPortrait).boxes)
        assertEquals(options.touch.landscape, reopened.touch.landscape)
        assertEquals(before, prefs.all.filterKeys { !it.startsWith("touch_layout_") })
    }

    @Test fun previewFiveKeepsItsTurboGeometryAndDuplicateButtons() {
        val json = """{"schema":1,"screen":{"x":0.5,"y":0.3,"scale":60,"opacity":100},
            "turbo_a":{"x":0.2,"y":0.7,"scale":125,"opacity":76,"rate":9,"toggle":true},
            "b2":{"x":0.8,"y":0.7,"scale":80,"opacity":65}}"""
        val old = requireNotNull(PadLayout.decode(json))
        val canvas = LayoutCanvas(411f, 914f, 160f / 144f, TouchStyle())
        val shown = canvas.resolve(old)
        assertEquals(90f, shown.boxes.getValue(Control.TurboA).width, .01f)
        assertTrue(Control.ExtraB in shown.boxes && Control.Pause in shown.boxes)
        assertEquals(old, PadLayout.decode(old.encode()))
        val resized = canvas.resize(shown, setOf(Control.TurboA), Control.TurboA, 100)
        val after = requireNotNull(PadLayout.decode(resized.encode()))
        assertEquals(resized, after)
        assertFalse(after.parts.getValue(Control.TurboA).legacyTurbo)
        assertEquals(old.parts.getValue(Control.ExtraB), after.parts.getValue(Control.ExtraB))
    }

    @Test fun cartridgeRumbleIsSeparateFromExistingTouchPreferences() = isolated { app, prefs ->
        prefs.edit(commit = true) {
            putBoolean("built_in_boot", false)
            putBoolean("touch_haptics", false)
            putString("touch_layout_portrait_v1", PadLayout.Automatic.encode())
        }
        val before = prefs.all
        val repository = OptionsRepository(app)
        val previous = repository.load()
        assertFalse(previous.touch.haptics)
        assertTrue(previous.cartridgeRumble)
        val muted = previous.copy(cartridgeRumble = false)
        repository.save(muted, previous)
        assertEquals(before + ("cartridge_rumble" to false), prefs.all)
        assertEquals(muted, OptionsRepository(app).load())
    }

    @Test fun truncatedOrNewerLayoutsFallBackWithoutDestructiveRepair() = isolated { app, prefs ->
        val key = "touch_layout_landscape_v1"
        for (bad in listOf("{", """{"schema":2}""", """{"schema":1,"screen":{"x":0.2}}""",
                """{"schema":1,"a":{"x":0.4,"y":0.2,"scale":90,"opacity":80}}""")) {
            prefs.edit(commit = true) {
                putString(key, bad)
                putString("touch_layout_portrait_v1", PadLayout.Automatic.encode())
                putBoolean("built_in_boot", true)
                putFloat("touch_landscape_dpad_x", .18f)
                putFloat("touch_landscape_dpad_y", .51f)
            }
            val before = prefs.all
            val repository = OptionsRepository(app)
            val current = repository.load()
            assertNull(current.touch.customLandscape)
            assertEquals(PadLayout.Automatic, current.touch.customPortrait)
            assertTrue(TouchGroup.DPad in current.touch.landscape)
            val changed = current.copy(touch = current.touch.copy(haptics = !current.touch.haptics))
            repository.save(changed, current)
            assertEquals(before + ("touch_haptics" to changed.touch.haptics), prefs.all)
        }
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
