package com.example.vibeemua

import android.graphics.Bitmap
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException

private fun opaque(rgb: Int) = Color(rgb or 0xff000000.toInt())

@Composable
internal fun PaletteSettings(palette: DmgPalette, change: (DmgPalette) -> Unit) {
    var editing by rememberSaveable { mutableStateOf(false) }
    val colors = remember(palette) { palette.colors() }
    SectionTitle("Monochrome")
    Panel {
        ChoiceRow("Palette", palette.choice, PaletteChoice.entries, { it.label }) { choice ->
            if (choice == PaletteChoice.Custom && palette.custom == null) editing = true
            else change(palette.copy(choice = choice))
        }
        ItemRow("Edit colors", action = { editing = true }) {
            Row(Modifier.clip(itemShape)) {
                colors.forEach { Box(Modifier.size(23.dp, 32.dp).background(opaque(it))) }
            }
        }
    }
    Note("Games with Game Boy Color or Super Game Boy palettes keep their own colors.")
    if (editing) PaletteEditor(colors, { editing = false }) {
        change(DmgPalette(PaletteChoice.Custom, it.toList()))
        editing = false
    }
}

@Composable
private fun PaletteEditor(initial: IntArray, cancel: () -> Unit, apply: (IntArray) -> Unit) {
    var draft by rememberSaveable { mutableStateOf(initial) }
    var selected by rememberSaveable { mutableIntStateOf(0) }
    // A keyboard can finish an edit after focus has moved to another
    // swatch. Keep the input session and its text local to one shade.
    val shade = selected
    var hex by rememberSaveable(shade) { mutableStateOf(DmgPalette.hex(draft[shade])) }
    val valid = DmgPalette.parse(hex) != null
    fun setColor(rgb: Int) {
        if (shade == selected) {
            draft = draft.copyOf().also { it[shade] = rgb }
            hex = DmgPalette.hex(rgb)
        }
    }

    @Composable fun preview(height: Dp) {
        val focus = LocalFocusManager.current
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            CloudrisePreview(draft, height)
            Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                draft.forEachIndexed { index, value ->
                    val active = selected == index
                    val color = opaque(value)
                    val edge = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
                    Box(Modifier.weight(1f).heightIn(min = 56.dp).clip(itemShape)
                        .testTag("shade-$index")
                        .selectable(active, role = Role.RadioButton) {
                            focus.clearFocus()
                            selected = index
                        }
                        .semantics { contentDescription = "Shade ${index + 1}, #${DmgPalette.hex(value)}" }
                        .border(if (active) 3.dp else 1.dp, edge, itemShape)
                        .padding(if (active) 5.dp else 1.dp).background(color, itemShape),
                        contentAlignment = Alignment.Center) {
                        if (active) Icon(Icons.Default.Check, null,
                            tint = if (color.luminance() > .18f) Color.Black else Color.White)
                    }
                }
            }
            OutlinedButton(onClick = {
                focus.clearFocus()
                draft = DmgPalette.interpolate(draft)
                hex = DmgPalette.hex(draft[selected])
            }, enabled = valid) { Text("Blend middle shades") }
        }
    }

    @Composable fun channels() = key(shade) {
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedTextField(hex, { input ->
                if (shade == selected) {
                    hex = input.trim().removePrefix("#")
                    DmgPalette.parse(hex)?.let { rgb -> draft = draft.copyOf().also { it[shade] = rgb } }
                }
            }, label = { Text("Shade ${shade + 1} · Hex color") },
                prefix = { Text("#") }, singleLine = true, isError = !valid,
                supportingText = if (valid) null else ({ Text("Enter six digits from 0–9 and A–F.") }),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters,
                    keyboardType = KeyboardType.Ascii, autoCorrectEnabled = false),
                modifier = Modifier.fillMaxWidth().testTag("shade-hex"))
            Panel {
                listOf("Red" to 16, "Green" to 8, "Blue" to 0).forEach { (name, shift) ->
                    val component = (draft[shade] ushr shift) and 255
                    fun set(value: Int) = setColor((draft[shade] and (255 shl shift).inv()) or (value shl shift))
                    RangeRow(name, component, 0..255, { it.toString() }, ::set, ::set)
                }
            }
        }
    }

    EditorWindow(cancel) {
        Column(Modifier.widthIn(max = 960.dp).fillMaxSize()) {
            AppBar("Edit palette", cancel) {
                TextButton(onClick = { apply(draft) }, enabled = valid) { Text("Apply") }
            }
            BoxWithConstraints(Modifier.fillMaxWidth().weight(1f)) {
                val sideBySide = maxWidth >= 600.dp
                val space = if (sideBySide) (maxHeight * .62f).coerceIn(108.dp, 400.dp)
                    else (maxHeight * .34f).coerceIn(108.dp, 288.dp)
                if (sideBySide) {
                    Row(Modifier.fillMaxSize()) {
                        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp)) { preview(space) }
                        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp)) { channels() }
                    }
                } else {
                    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(16.dp)) {
                        preview(space)
                        channels()
                    }
                }
            }
        }
    }
}

@Composable
private fun CloudrisePreview(colors: IntArray, height: Dp) {
    val context = LocalContext.current.applicationContext
    val sample by produceState<ByteArray?>(null, context) {
        value = try { paletteSample(context) }
        catch (cancel: CancellationException) { throw cancel }
        catch (_: Exception) { ByteArray(0) }
    }
    BoxWithConstraints(Modifier.heightIn(max = height).fillMaxWidth(), contentAlignment = Alignment.Center) {
        val size = FrameSize(160, 144).fit(constraints.maxWidth, constraints.maxHeight, integer = true)
        val bounds = with(LocalDensity.current) { Modifier.size(size.width.toDp(), size.height.toDp()) }
        val shades = sample
        when {
            shades == null -> Box(bounds, contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            shades.isEmpty() -> Note("Preview unavailable")
            else -> {
                val image = remember(shades, colors) {
                    val pixels = IntArray(shades.size) { colors[shades[it].toInt()] or 0xff000000.toInt() }
                    Bitmap.createBitmap(pixels, 160, 144, Bitmap.Config.ARGB_8888).asImageBitmap()
                }
                Image(image, "Cloudrise preview", bounds, filterQuality = FilterQuality.None)
            }
        }
    }
}
