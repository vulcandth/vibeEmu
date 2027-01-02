package com.example.vibeemua

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit

data class MobileSettings(
    val device: String = "blue",
    val unmetered: Boolean = false,
    val dns1: String = "",
    val dns2: String = "",
    val relay: String = "",
    val port: Int = 1027,
) {
    fun json() = org.json.JSONObject()
        .put("mobile_device", device).put("mobile_unmetered", unmetered)
        .put("mobile_dns1", dns1).put("mobile_dns2", dns2)
        .put("mobile_relay", relay).put("mobile_p2p_port", port).toString()
}

enum class ThemeChoice(val label: String) { System("System"), Light("Light"), Dark("Dark") }
enum class FastForwardAudio(val label: String, val nativeId: Int) {
    KeepPitch("Keep pitch", 0), SpeedUp("Speed up audio", 1), Mute("Mute", 2),
}

enum class CgbColors(val label: String, val nativeId: Int) {
    Unfiltered("Unfiltered", 0), Lcd("Game Boy Color LCD", 1), DmgPalette("DMG palette", 2),
}

enum class ScreenFilter(val label: String) { Sharp("Sharp"), Smooth("Smooth"), Scanlines("Scanlines"), Grid("LCD grid") }

private const val DEFAULT_INTEGER_SCALE = true

private inline fun <reified E : Enum<E>> android.content.SharedPreferences.choice(key: String, fallback: E) =
    enumValues<E>().firstOrNull { it.name == getString(key, null) } ?: fallback

data class AppOptions(
    val soundEnabled: Boolean = true,
    val volume: Int = 100,
    val mono: Boolean = false,
    val fastForwardAudio: FastForwardAudio = FastForwardAudio.KeepPitch,
    val speedPercent: Int = 100,
    val hideTouchWithController: Boolean = true,
    val cartridgeRumble: Boolean = true,
    val emulationMode: EmulationMode = EmulationMode.Auto,
    val revisions: HardwareRevisions = HardwareRevisions(),
    val dmgPalette: DmgPalette = DmgPalette(),
    val link: LinkEndpoint = LinkEndpoint(),
    val room: LinkEndpoint = LinkEndpoint(port = 5001),
    val mobile: MobileSettings = MobileSettings(),
    val serialPeripheral: SerialPeripheral = SerialPeripheral.None,
    val builtInBoot: Boolean = true,
    val enabledBootRoms: Set<BootRomMode> = emptySet(),
    val showSgbBorder: Boolean = true,
    val theme: ThemeChoice = ThemeChoice.System,
    val integerScale: Boolean = DEFAULT_INTEGER_SCALE,
    val cgbColors: CgbColors = CgbColors.Unfiltered,
    val screenFilter: ScreenFilter = ScreenFilter.Sharp,
    val immersive: Boolean = true,
    val showSpeed: Boolean = false,
    val fastForward: Int = 400,
    val slowDownPercent: Int = 50,
    val touch: TouchStyle = TouchStyle(),
    val showTouch: Boolean = true,
    val saveSession: Boolean = true,
    val keepClockRunningOnLoad: Boolean = true,
)

class OptionsRepository(context: Context) {
    private val prefs = context.getSharedPreferences("vibeEmuA_options", Context.MODE_PRIVATE)

    init {
        // Decide once, before the first imported game creates a library.
        // Older save states depend on their original boot image or lack of one.
        if (!prefs.contains("built_in_boot")) {
            val fresh = prefs.all.isEmpty() && !java.io.File(context.filesDir, "instances/instances.json").exists()
            prefs.edit { putBoolean("built_in_boot", fresh) }
        }
    }

    private fun endpoint(key: String, defaultPort: Int) = LinkEndpoint(
        prefs.getString("${key}_host", "").orEmpty(),
        prefs.getInt("${key}_port", defaultPort).takeIf { it in 1..65535 } ?: defaultPort,
    )

    // New keys are optional. Ignore an incomplete or invalid entry without
    // discarding the other controls or changing anything on disk at startup.
    private fun buttons(values: Map<String, *>, orientation: String): ButtonLayout = buildMap {
        for (group in TouchGroup.entries) {
            val key = "touch_${orientation}_${group.storageKey}"
            val x = values["${key}_x"] as? Float ?: continue
            val y = values["${key}_y"] as? Float ?: continue
            if (x in 0f..1f && y in 0f..1f) {
                val percent = values["${key}_size"] as? Int ?: 100
                val pair = if (group == TouchGroup.Actions) ActionPair.restore(
                    values["${key}_dx"] as? Float,
                    values["${key}_dy"] as? Float,
                    values["${key}_linked"] as? Boolean,
                ) else ActionPair.Default
                put(group, ButtonPosition(x, y, percent.coerceIn(group.sizes), pair))
            }
        }
    }

    private fun SharedPreferences.Editor.buttons(orientation: String, layout: ButtonLayout, old: ButtonLayout?) {
        for (group in TouchGroup.entries) {
            val position = layout[group]
            if (old != null && position == old[group]) continue
            val key = "touch_${orientation}_${group.storageKey}"
            if (position == null) {
                remove("${key}_x")
                remove("${key}_y")
                remove("${key}_size")
            } else {
                putFloat("${key}_x", position.x)
                putFloat("${key}_y", position.y)
                putInt("${key}_size", position.percent)
            }
            if (group == TouchGroup.Actions) {
                val pair = position?.pair
                if (pair == null || pair == ActionPair.Default) {
                    remove("${key}_dx")
                    remove("${key}_dy")
                    remove("${key}_linked")
                } else {
                    putFloat("${key}_dx", pair.dx)
                    putFloat("${key}_dy", pair.dy)
                    putBoolean("${key}_linked", pair.linked)
                }
            }
        }
    }

    fun load(): AppOptions {
        val values = prefs.all
        val modeId = prefs.getInt("emulation_mode", EmulationMode.Auto.nativeId)
        val serialOrdinal = prefs.getInt("serial_peripheral", SerialPeripheral.None.ordinal)
        return AppOptions(
            soundEnabled = prefs.getBoolean("sound_enabled", true),
            volume = prefs.getInt("volume", 100).coerceIn(0, 100),
            mono = prefs.getBoolean("mono", false),
            fastForwardAudio = prefs.choice("fast_forward_audio",
                if (prefs.getBoolean("mute_fast_forward", false)) FastForwardAudio.Mute
                else FastForwardAudio.KeepPitch),
            speedPercent = prefs.getInt("speed_percent", 100).coerceIn(1, 400),
            hideTouchWithController = prefs.getBoolean("hide_touch_with_controller", true),
            cartridgeRumble = prefs.getBoolean("cartridge_rumble", true),
            emulationMode = EmulationMode.entries.firstOrNull { it.nativeId == modeId } ?: EmulationMode.Auto,
            revisions = HardwareRevisions(
                prefs.getInt("dmg_revision", HardwareRevisions.DEFAULT_DMG).coerceIn(0, HardwareRevisions.DEFAULT_DMG),
                prefs.getInt("cgb_revision", HardwareRevisions.DEFAULT_CGB).coerceIn(0, HardwareRevisions.DEFAULT_CGB),
            ),
            dmgPalette = DmgPalette.fromSettings(
                prefs.choice("dmg_palette", if (prefs.getBoolean("dmg_neutral_palette", false))
                    PaletteChoice.LcdGreen else PaletteChoice.Classic),
                prefs.getString("dmg_custom_colors", null),
            ),
            link = endpoint("link", 5000),
            room = endpoint("room", 5001),
            mobile = MobileSettings(
                device = prefs.getString("mobile_device", "blue") ?: "blue",
                unmetered = prefs.getBoolean("mobile_unmetered", false),
                dns1 = prefs.getString("mobile_dns1", "") ?: "",
                dns2 = prefs.getString("mobile_dns2", "") ?: "",
                relay = prefs.getString("mobile_relay", "") ?: "",
                port = prefs.getInt("mobile_p2p_port", 1027),
            ),
            serialPeripheral = SerialPeripheral.entries.getOrNull(serialOrdinal) ?: SerialPeripheral.None,
            builtInBoot = prefs.getBoolean("built_in_boot", true),
            // DMG/CGB keys and filenames remain compatible with existing installs.
            enabledBootRoms = BootRomMode.entries.filterTo(mutableSetOf()) {
                prefs.getBoolean(it.preferenceKey, false)
            },
            showSgbBorder = prefs.getBoolean("show_sgb_border", true),
            theme = prefs.choice("theme", ThemeChoice.System),
            integerScale = prefs.getBoolean("integer_scale", DEFAULT_INTEGER_SCALE),
            cgbColors = prefs.choice("cgb_colors", CgbColors.Unfiltered),
            screenFilter = prefs.choice("display_filter", ScreenFilter.Sharp),
            immersive = prefs.getBoolean("immersive", true),
            showSpeed = prefs.getBoolean("speed_readout", false),
            saveSession = prefs.getBoolean("save_session", true),
            keepClockRunningOnLoad = prefs.getBoolean("keep_clock_running_on_load", true),
            fastForward = prefs.getInt("fast_forward", 400).takeIf { it in listOf(0, 200, 300, 400, 800) } ?: 400,
            slowDownPercent = prefs.getInt("slow_down_percent", 50).takeIf { it in 1..99 } ?: 50,
            showTouch = prefs.getBoolean("touch_enabled", true),
            touch = TouchStyle(
                size = prefs.getInt("touch_size", 100).coerceIn(70, 120),
                opacity = prefs.getInt("touch_opacity", 100).coerceIn(30, 100),
                height = prefs.getInt("touch_height", 0).coerceIn(-100, 100),
                mirror = prefs.getBoolean("touch_mirror", false),
                haptics = prefs.getBoolean("touch_haptics", true),
                diagonal = (values["touch_diagonal"] as? Int ?: DEFAULT_DIAGONAL).coerceIn(diagonalWidths),
                portrait = buttons(values, "portrait"),
                landscape = buttons(values, "landscape"),
                customPortrait = PadLayout.decode(values["touch_layout_portrait_v1"] as? String),
                customLandscape = PadLayout.decode(values["touch_layout_landscape_v1"] as? String),
                snap = values["touch_layout_snap"] as? Boolean ?: false,
            ),
        )
    }

    fun save(options: AppOptions, previous: AppOptions? = null) {
        prefs.edit {
            // The in-game controls can change audio and layout settings.
            // Keep unrelated preferences, including older layouts, untouched.
            val touch = options.touch
            val old = previous?.touch
            if (touch != old) {
                if (touch.size != old?.size) putInt("touch_size", touch.size)
                if (touch.opacity != old?.opacity) putInt("touch_opacity", touch.opacity)
                if (touch.height != old?.height) putInt("touch_height", touch.height)
                if (touch.mirror != old?.mirror) putBoolean("touch_mirror", touch.mirror)
                if (touch.haptics != old?.haptics) putBoolean("touch_haptics", touch.haptics)
                if (touch.diagonal != old?.diagonal) putInt("touch_diagonal", touch.diagonal.coerceIn(diagonalWidths))
                if (touch.snap != (old?.snap ?: false)) putBoolean("touch_layout_snap", touch.snap)
                if (touch.customPortrait != old?.customPortrait)
                    putString("touch_layout_portrait_v1", touch.customPortrait?.encode())
                if (touch.customLandscape != old?.customLandscape)
                    putString("touch_layout_landscape_v1", touch.customLandscape?.encode())
                buttons("portrait", touch.portrait, old?.portrait)
                buttons("landscape", touch.landscape, old?.landscape)
            }
            if (options.showTouch != previous?.showTouch) putBoolean("touch_enabled", options.showTouch)
            if (options.cartridgeRumble != previous?.cartridgeRumble)
                putBoolean("cartridge_rumble", options.cartridgeRumble)
            if (options.hideTouchWithController != previous?.hideTouchWithController)
                putBoolean("hide_touch_with_controller", options.hideTouchWithController)
            if (options.integerScale != previous?.integerScale)
                putBoolean("integer_scale", options.integerScale)
            if (options.keepClockRunningOnLoad != previous?.keepClockRunningOnLoad)
                putBoolean("keep_clock_running_on_load", options.keepClockRunningOnLoad)
            if (options.slowDownPercent != previous?.slowDownPercent)
                putInt("slow_down_percent", options.slowDownPercent.coerceIn(1, 99))
            if (options.soundEnabled != previous?.soundEnabled) putBoolean("sound_enabled", options.soundEnabled)
            if (options.volume != previous?.volume) putInt("volume", options.volume.coerceIn(0, 100))
            if (options.mono != previous?.mono) putBoolean("mono", options.mono)
            if (options.fastForwardAudio != previous?.fastForwardAudio)
                putString("fast_forward_audio", options.fastForwardAudio.name)
            if (options.cgbColors != previous?.cgbColors)
                putString("cgb_colors", options.cgbColors.name)
            val handled = previous?.copy(
                cartridgeRumble = options.cartridgeRumble,
                cgbColors = options.cgbColors,
                soundEnabled = options.soundEnabled, volume = options.volume, mono = options.mono,
                fastForwardAudio = options.fastForwardAudio,
                touch = touch, showTouch = options.showTouch, hideTouchWithController = options.hideTouchWithController,
                integerScale = options.integerScale,
                keepClockRunningOnLoad = options.keepClockRunningOnLoad,
                slowDownPercent = options.slowDownPercent,
            )
            if (options == handled) return@edit
            putInt("speed_percent", options.speedPercent.coerceIn(1, 400))
            putInt("emulation_mode", options.emulationMode.nativeId)
            putInt("dmg_revision", options.revisions.dmg)
            putInt("cgb_revision", options.revisions.cgb)
            putString("dmg_palette", options.dmgPalette.choice.name)
            putString("dmg_custom_colors", options.dmgPalette.encoded())
            putBoolean("dmg_neutral_palette", options.dmgPalette.choice == PaletteChoice.LcdGreen)
            putString("mobile_device", options.mobile.device)
            putBoolean("mobile_unmetered", options.mobile.unmetered)
            putString("mobile_dns1", options.mobile.dns1)
            putString("mobile_dns2", options.mobile.dns2)
            putString("mobile_relay", options.mobile.relay)
            for ((key, value) in listOf("link" to options.link, "room" to options.room)) {
                putString("${key}_host", value.host)
                putInt("${key}_port", value.port)
            }
            putInt("mobile_p2p_port", options.mobile.port)
            putInt("serial_peripheral", options.serialPeripheral.ordinal)
            putBoolean("built_in_boot", options.builtInBoot)
            putBoolean("show_sgb_border", options.showSgbBorder)
            putString("theme", options.theme.name)
            putString("display_filter", options.screenFilter.name)
            putBoolean("immersive", options.immersive)
            putBoolean("speed_readout", options.showSpeed)
            putBoolean("save_session", options.saveSession)
            putInt("fast_forward", options.fastForward)
            BootRomMode.entries.forEach { putBoolean(it.preferenceKey, it in options.enabledBootRoms) }
        }
    }
}
