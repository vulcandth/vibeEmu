package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*
import java.io.ByteArrayOutputStream
import java.io.File

@Composable
private fun RevisionChoice(family: String, current: Int, default: Int, change: (Int) -> Unit) {
    ChoiceRow("$family revision", current, (0..default).toList(), { index ->
        val name = "$family-${HardwareRevisions.label(index)}"
        if (index == default) "$name (default)" else name
    }, change)
}

@Composable
internal fun SystemSettings(
    options: AppOptions,
    update: (AppOptions) -> Unit,
    files: Map<BootRomMode, File>,
    importBoot: (BootRomMode, ByteArray?) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var target by rememberSaveable { mutableStateOf<BootRomMode?>(null) }
    var clear by rememberSaveable { mutableStateOf<BootRomMode?>(null) }
    var failure by rememberSaveable { mutableStateOf<String?>(null) }
    val picker = rememberOpenFile({ target = null; failure = it }) { uri ->
        val mode = target
        target = null
        if (uri != null && mode != null) {
            scope.launch {
                try {
                    val bytes = withContext(Dispatchers.IO) {
                        val output = ByteArrayOutputStream()
                        context.openDocument(uri).use { it.copyLimited(output, 2304) }
                        output.toByteArray()
                    }
                    require(mode.acceptsSize(bytes.size)) {
                        val sizes = if (mode.color) "2,048 or 2,304" else "256"
                        "A ${mode.label} boot ROM must be $sizes bytes."
                    }
                    importBoot(mode, bytes)
                } catch (cancel: CancellationException) { throw cancel }
                catch (e: Exception) { failure = e.message ?: "Could not import this boot ROM." }
            }
        }
    }

    Panel {
        ChoiceRow("Hardware mode", options.emulationMode, EmulationMode.entries, { it.label }) {
            update(options.copy(emulationMode = it))
        }
        val mode = options.emulationMode
        val automatic = mode == EmulationMode.Auto || mode == EmulationMode.AutoPreferCgb ||
            mode == EmulationMode.AutoPreferSgb
        val revisions = options.revisions
        if (automatic || mode == EmulationMode.ForceDmg) {
            RevisionChoice("DMG", revisions.dmg, HardwareRevisions.DEFAULT_DMG) {
                update(options.copy(revisions = revisions.copy(dmg = it)))
            }
        }
        if (automatic || mode == EmulationMode.ForceCgb || mode == EmulationMode.CgbSgb ||
            mode == EmulationMode.CgbInitialBorder) {
            RevisionChoice("CGB", revisions.cgb, HardwareRevisions.DEFAULT_CGB) {
                update(options.copy(revisions = revisions.copy(cgb = it)))
            }
        }
        ToggleRow("Built-in startup", options.builtInBoot, "Play the vibeEmu startup when no custom file is enabled.") {
            update(options.copy(builtInBoot = it))
        }
    }
    val description = when (options.emulationMode) {
        EmulationMode.Auto -> "Automatic uses Game Boy Color for color games and Game Boy for other games."
        EmulationMode.AutoPreferCgb -> "Choose color first, then Super Game Boy, then the original Game Boy."
        EmulationMode.AutoPreferSgb -> "Choose Super Game Boy first, then color, then the original Game Boy."
        EmulationMode.CgbSgb -> "Run color graphics and accept live Super Game Boy commands from the game."
        EmulationMode.CgbInitialBorder -> "Capture the initial Super Game Boy border, then start the game in color. This uses both SGB and CGB startup settings."
        EmulationMode.ForceSgb, EmulationMode.ForceSgb2 -> "Use the game’s Super Game Boy palettes, border and supported multiplayer commands."
        EmulationMode.ForceAgb0, EmulationMode.ForceAgb -> "Use the Game Boy compatibility mode of the Game Boy Advance. Choose a .gb or .gbc game."
        else -> "This hardware selection applies to all games the next time they open."
    }
    Note(description)
    SectionTitle("Custom boot ROMs")
    Note("An enabled file takes priority for its model. If you change the hardware or boot ROM, you may need the old settings to load earlier save states.")
    BootRomMode.entries.forEach { mode ->
        val file = files[mode]
        val enabled = mode in options.enabledBootRoms
        val source = when {
            file == null && enabled -> "Enabled file missing"
            file != null && enabled -> "Custom file · ${file.length()} bytes"
            options.builtInBoot -> "Built-in startup"
            else -> "Skip startup"
        }
        Panel {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("${mode.label} boot ROM", style = MaterialTheme.typography.titleMedium)
                    Note(source, danger = file == null && enabled)
                }
                TextButton(onClick = {
                    target = mode
                    picker()
                }) { Text(if (file == null) "Choose" else "Replace") }
            }
            if (file != null || enabled) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) {
                    ToggleRow("Use this file", enabled, enabled = file != null || enabled) { on ->
                        val next = if (on) options.enabledBootRoms + mode else options.enabledBootRoms - mode
                        update(options.copy(enabledBootRoms = next))
                    }
                }
                TextButton({ clear = mode }) { Text("Clear") }
            }
        }
    }
    clear?.let { mode ->
        Prompt("Clear ${mode.label} startup file?", "The original file on your device stays in place.", "Clear",
            { clear = null }, destructive = true) {
            clear = null
            try { importBoot(mode, null) } catch (e: Exception) { failure = e.message ?: "Could not clear this file." }
        }
    }
    failure?.let { ErrorDialog("Startup file", it) { failure = null } }
}
