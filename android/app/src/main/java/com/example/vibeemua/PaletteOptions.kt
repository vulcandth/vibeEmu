package com.example.vibeemua

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

enum class PaletteChoice(val label: String, internal val preset: Int? = null) {
    Classic("Classic", 0), LcdGreen("LCD green", 1),
    // OptionsRepository stores the enum name in existing installations.
    Greyscale("Grayscale", 2),
    Sunset("Sunset", 3), Custom("Custom")
}

/** Keep the last custom colors when switching back and forth between presets. */
data class DmgPalette(
    val choice: PaletteChoice = PaletteChoice.Classic,
    val custom: List<Int>? = null,
) {
    init {
        require(custom != null || choice != PaletteChoice.Custom)
        require(custom == null || custom.size == 4 && custom.all { it in 0..0xffffff })
    }

    internal fun colors(): IntArray = choice.preset?.let { checkNotNull(bridge.dmgPalette(it, 0, 0)) }
        ?: checkNotNull(custom).toIntArray()

    internal fun encoded() = custom?.joinToString(" ") { hex(it) }

    companion object {
        private val bridge by lazy { NativeBridge() }

        internal fun hex(value: Int) = value.toString(16).uppercase().padStart(6, '0')

        internal fun parse(input: String): Int? = input.trim().removePrefix("#")
            .takeIf { it.length == 6 && it.all { c -> c in "0123456789abcdefABCDEF" } }?.toIntOrNull(16)

        internal fun fromSettings(choice: PaletteChoice, text: String?): DmgPalette {
            val shades = text?.split(' ')?.takeIf { it.size == 4 }?.mapNotNull(::parse)?.takeIf { it.size == 4 }
            return if (choice == PaletteChoice.Custom && shades == null) DmgPalette() else DmgPalette(choice, shades)
        }

        internal fun interpolate(colors: IntArray): IntArray =
            checkNotNull(bridge.dmgPalette(-1, colors.first(), colors.last()))
    }
}

/** Render one DMG sample outside the active game. The temporary machine has
 * no save path, library entry or connection to the player's input and audio. */
internal suspend fun paletteSample(context: Context): ByteArray = withContext(Dispatchers.Default) {
    val bytes = context.openDemo().use { it.readBytes() }
    val native = NativeBridge()
    val sample = native.create(EmulationMode.ForceDmg.nativeId)
    check(sample != 0L)
    try {
        check(native.loadRom(sample, bytes))
        check(native.setDmgPalette(sample, DmgPalette(PaletteChoice.Greyscale).colors()))
        repeat(12) { native.advanceFrame(sample) }
        val pixels = IntArray(FrameSize.MAX_PIXELS)
        val size = FrameSize.fromPacked(native.copyFrame(sample, pixels))
        check(size == FrameSize(160, 144))
        ByteArray(160 * 144) { (3 - (pixels[it] and 255) / 85).toByte() }
    } finally {
        native.discard(sample)
    }
}
