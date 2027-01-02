package com.example.vibeemua

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.unit.dp
import java.io.File

private enum class OptionsPage(
    val title: String,
    val summary: String,
    val icon: ImageVector,
    val keywords: String,
) {
    General("General", "Appearance, speed and fast-forward", Icons.Default.Settings,
        "theme system dark light game pause background battery save boost resume session automatically autosave " +
            "gameplay speed slow down slowdown keep clock running on load rtc real time"),
    Controls("Controls", "Touch input, keyboard and gamepads", PlayerIcons.Controller,
        "haptic vibration touch feedback cartridge rumble player controller keys buttons remap " +
            "show hide d-pad dpad diagonals zones four-way"),
    Layout("Layout", "Move and resize the screen and buttons", PlayerIcons.Layout,
        "edit arrange touch size opacity height player fast-forward fast forward boost d-pad dpad " +
            "pause menu mute sound turbo slow screenshot restart quick load save snap grid integer scale"),
    Video("Video & Colors", "Screen size, filters and palettes", PlayerIcons.Screen,
        "display color cgb border sgb pixel full screen immersive gray grayscale grey greyscale " +
            "classic green sunset custom palette shades hex rgb dmg integer scale scaling " +
            ScreenFilter.entries.joinToString(" ") { it.label } + " " +
            CgbColors.entries.joinToString(" ") { it.label }),
    Audio("Audio", "Volume and stereo output", PlayerIcons.Sound,
        "sound mono fast-forward " + FastForwardAudio.entries.joinToString(" ") { it.label }),
    System("System & Boot", "Hardware model and startup ROMs", PlayerIcons.Hardware,
        "dmg mgb agb cgb gbc sgb bios boot revision hybrid reload"),
    Serial("Peripherals", "Printer, link cable and Mobile Adapter GB", PlayerIcons.Cable, "serial print gallery phone relay dns network host port bgb listen connect unmetered"),
}

@Composable
internal fun OptionsScreen(
    options: AppOptions,
    onOptionsChange: (AppOptions) -> Unit,
    onBack: () -> Unit,
    controllerNames: List<String>,
    canReload: Boolean,
    onReload: () -> Unit,
    modifier: Modifier = Modifier,
    mobilePhoneNumber: () -> String = { "" },
    link: LinkControls = LinkControls(),
    pendingMachineChanges: Boolean = false,
    onDiscardMachineChanges: () -> Unit = {},
    bootRomFiles: Map<BootRomMode, File> = emptyMap(),
    onImportBootRom: (BootRomMode, ByteArray?) -> Unit = { _, _ -> },
    playerFrame: FrameSize? = null,
    hardcore: Boolean = false,
) {
    var selected by rememberSaveable { mutableStateOf<OptionsPage?>(null) }
    var editingLayout by rememberSaveable { mutableStateOf(false) }
    var search by rememberSaveable { mutableStateOf("") }
    var reload by rememberSaveable { mutableStateOf(false) }
    val keyboard = LocalSoftwareKeyboardController.current
    fun back() {
        when {
            selected != null -> selected = null
            search.isNotEmpty() -> search = ""
            else -> onBack()
        }
    }
    // Launch the full-screen editor on a tap, never just because a search
    // result becomes the first item in a tablet's two-column view.
    if (editingLayout) LayoutEditor(options, playerFrame ?: options.sampleFrame(), onOptionsChange) {
        editingLayout = false
    }
    if (reload) Prompt("Reload this game?", "Apply the pending hardware and startup settings. Save in the game first to keep your progress." +
        if (link.status.active) " Reloading disconnects the cable." else "",
        "Reload", { reload = false }) { reload = false; onReload() }

    BoxWithConstraints(modifier.widthIn(max = 1060.dp).fillMaxSize()) {
        val wide = maxWidth >= 760.dp && maxHeight >= 440.dp
        val matches = remember(search) {
            val terms = search.trim().split(Regex("\\s+"))
            OptionsPage.entries.filter { page ->
                terms.all { term -> "${page.title} ${page.summary} ${page.keywords}".contains(term, ignoreCase = true) }
            }
        }
        val current = selected ?: if (wide) matches.firstOrNull() else null
        @Composable fun categories(list: Modifier) {
            Column(list.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = panelSpacing) {
                SearchField("Search settings", search, { search = it; selected = null })
                if (matches.isEmpty()) Note("No settings match your search.")
                else Panel {
                    matches.forEach { page ->
                        val color = if (page == current) MaterialTheme.colorScheme.primaryContainer
                            else androidx.compose.ui.graphics.Color.Transparent
                        ItemRow(page.title, Modifier.background(color), page.summary, page.icon, action = {
                            keyboard?.hide()
                            if (page == OptionsPage.Layout) editingLayout = true else selected = page
                        })
                    }
                }
            }
        }

        @Composable fun contents(page: OptionsPage) {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = panelSpacing) {
                if (wide) Text(page.title, style = MaterialTheme.typography.titleLarge)
                when (page) {
                    OptionsPage.General -> GeneralSettings(options, onOptionsChange, hardcore)
                    OptionsPage.Controls -> ControlSettings(options, onOptionsChange, controllerNames)
                    OptionsPage.Layout -> Panel { PageLink("Edit layout") { editingLayout = true } }
                    OptionsPage.Video -> VideoSettings(options, onOptionsChange)
                    OptionsPage.Audio -> AudioSettings(options, onOptionsChange)
                    OptionsPage.System -> SystemSettings(options, onOptionsChange, bootRomFiles, onImportBootRom)
                    OptionsPage.Serial -> PeripheralSettings(options, onOptionsChange, mobilePhoneNumber, link)
                }
                Spacer(Modifier.height(10.dp))
            }
        }

        Column(Modifier.fillMaxSize()) {
            if (wide) {
                PageBackHandler(::back)
                BackHandler(LocalPageActive.current && (selected != null || search.isNotEmpty())) { back() }
                AppBar("Settings", ::back)
                Row(Modifier.weight(1f)) {
                    categories(Modifier.fillMaxWidth(.38f))
                    if (current != null) key(current) { contents(current) }
                    else Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
                        TextButton({ search = "" }) { Text("Show all settings") }
                    }
                }
            } else DetailTransition(current, Modifier.weight(1f), list = {
                PageBackHandler(::back)
                BackHandler(LocalPageActive.current && search.isNotEmpty()) { back() }
                Column {
                    AppBar("Settings", ::back)
                    categories(Modifier.fillMaxWidth())
                }
            }) { page ->
                PageBackHandler(::back)
                Column {
                    AppBar(page.title, ::back)
                    contents(page)
                }
            }
            if (pendingMachineChanges) {
                PendingHardware(canReload, { reload = true }, onDiscardMachineChanges)
            }
        }
    }
}

@Composable
private fun PendingHardware(canReload: Boolean, reload: () -> Unit, discard: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.primaryContainer, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
            Text(if (canReload) "Pending hardware changes" else "Hardware changes apply when you next open a game.",
                style = MaterialTheme.typography.labelLarge)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically) {
                if (canReload) Button(reload, Modifier.weight(1f), shape = itemShape, contentPadding = PaddingValues(6.dp)) {
                    Text("Apply and reload")
                }
                TextButton(discard, Modifier.weight(1f)) { Text("Discard pending changes") }
            }
        }
    }
}
