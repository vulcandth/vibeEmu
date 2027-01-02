package com.example.vibeemua

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.withContext

private val EmulatorViewModel.quickSlot get() = states.rows.firstOrNull { it.id == 11 }
internal val EmulatorViewModel.canQuickSave get() = statesAllowed && !busy && !states.busy &&
    states.confirmation == null && states.document == null && quickSlot != null
internal val EmulatorViewModel.canQuickLoad get() = !states.hardcore && canQuickSave && quickSlot?.available == true

/** In-game shortcuts use the pause menu's overwrite and restore confirmation. */
internal fun EmulatorViewModel.requestQuick(key: Control) {
    val slot = quickSlot ?: return
    if (!key.quick || !canQuickSave || key == Control.QuickLoad && !canQuickLoad) return
    if (page != Destination.Play && page != Destination.Pause) return
    page = Destination.Pause
    if (key == Control.QuickSave) states.request(1, slot, quick = true) else states.request(2, slot)
}

@Composable
internal fun PauseScreen(vm: EmulatorViewModel, game: GameInstance, resume: () -> Unit, restart: () -> Unit) {
    if (LocalPageActive.current) LaunchedEffect(game.id) { vm.cheats.refreshTimers() }
    val states = vm.states
    val cable = vm.link.status
    val linked = !vm.statesAllowed
    val preview by produceState<ImageBitmap?>(null, game.id, vm.options.showSgbBorder, vm.options.cgbColors, vm.options.dmgPalette) {
        value = withContext(vm.emuDispatcher) { vm.emulator.snapshot()?.asImageBitmap() }
    }
    GameplayMenu(
        game.nickname, resume, vm::showSettings, restart,
        vm::returnToLibrary, { vm.page = Destination.About },
        onStates = { vm.page = Destination.States },
        onCheats = if (states.hardcore) null else ({ vm.page = Destination.Cheats }),
        activeCheats = vm.cheats.activeCount,
        onQuickSave = { vm.requestQuick(Control.QuickSave) },
        onQuickLoad = { vm.requestQuick(Control.QuickLoad) },
        quickAvailable = vm.canQuickLoad,
        enabled = !vm.busy && !states.busy,
        stateMessage = when {
            cable.active -> vm.options.serialPeripheral.label + " · " + cable.label
            linked -> "${vm.options.serialPeripheral.label} · Save states unavailable"
            else -> states.message
        },
        cable = cable,
        disconnect = vm::disconnectLink,
        preview = preview,
        statesEnabled = !linked,
        canSave = vm.canQuickSave,
        screenshot = { vm.page = Destination.Screenshot },
        prints = { vm.page = Destination.Prints },
        achievements = { vm.page = Destination.Achievements },
        mute = vm::toggleSound,
        sound = vm.options.soundEnabled,
    )
    StateConfirmationDialog(states, quick = true)
}

@Composable
internal fun GameplayMenu(
    gameName: String,
    onResume: () -> Unit,
    onSettings: () -> Unit,
    onReset: () -> Unit,
    onInstances: () -> Unit,
    onAbout: () -> Unit,
    onStates: () -> Unit = {},
    onCheats: (() -> Unit)? = {},
    activeCheats: Int = 0,
    onQuickSave: () -> Unit = {},
    onQuickLoad: () -> Unit = {},
    quickAvailable: Boolean = false,
    enabled: Boolean = true,
    stateMessage: String = "",
    preview: ImageBitmap? = null,
    statesEnabled: Boolean = true,
    canSave: Boolean = true,
    screenshot: () -> Unit = {},
    prints: () -> Unit = {},
    achievements: () -> Unit = {},
    mute: () -> Unit = {},
    sound: Boolean = true,
    cable: LinkStatus = LinkStatus(),
    disconnect: () -> Unit = {},
) {
    BoxWithConstraints(Modifier.widthIn(max = 900.dp).fillMaxSize()) {
        val height = maxHeight
        val wide = maxWidth >= 630.dp && maxWidth > height
        @Composable fun header() {
            val thumbnail = preview?.takeUnless { wide }
            GameHeading(if (thumbnail != null) 88.dp else 0.dp, image = {
                if (thumbnail != null) {
                    Image(thumbnail, null, Modifier.width(88.dp).aspectRatio(thumbnail.width.toFloat() / thumbnail.height)
                        .clip(itemShape), filterQuality = FilterQuality.None)
                }
            }, action = {
                TextButton(mute, enabled = enabled) { Text(if (sound) "Mute" else "Unmute") }
            }) {
                Column {
                    Text("PAUSED", color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelSmall)
                    Text(gameName, style = MaterialTheme.typography.headlineSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
            Button(onResume, Modifier.heightIn(min = 50.dp).fillMaxWidth(), enabled = enabled, shape = itemShape) {
                Icon(Icons.Default.PlayArrow, null)
                Spacer(Modifier.width(6.dp))
                Text("Resume")
            }
        }
        @Composable fun commands() {
            if (stateMessage.isNotEmpty()) Note(stateMessage, Modifier.padding(horizontal = 4.dp))
            if (!enabled) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (statesEnabled) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    FilledTonalButton(onQuickSave, Modifier.weight(1f).heightIn(min = 48.dp), shape = itemShape,
                        contentPadding = PaddingValues(8.dp), enabled = enabled && canSave) { Text("Quick save") }
                    FilledTonalButton(onQuickLoad, Modifier.weight(1f).heightIn(min = 48.dp), shape = itemShape,
                        contentPadding = PaddingValues(8.dp), enabled = enabled && quickAvailable) { Text("Quick load") }
                }
            }
            Panel {
                if (cable.active) ItemRow(cable.stopLabel, icon = PlayerIcons.Cable,
                    enabled = enabled, action = disconnect)
                if (statesEnabled) ItemRow("Save states", icon = Icons.AutoMirrored.Filled.List, enabled = enabled, action = onStates)
                if (onCheats != null) ItemRow("Cheats", icon = PlayerIcons.Cheats, enabled = enabled, action = onCheats) {
                    if (activeCheats > 0) Text("$activeCheats active", color = MaterialTheme.colorScheme.primary)
                }
                ItemRow("Achievements", icon = PlayerIcons.Trophy, enabled = enabled, action = achievements)
                ItemRow("Screenshot", icon = PlayerIcons.Screenshot, enabled = enabled, action = screenshot)
                ItemRow("Print gallery", icon = PlayerIcons.Printer, enabled = enabled, action = prints)
                ItemRow("Settings", icon = Icons.Default.Settings, enabled = enabled, action = onSettings)
                HorizontalDivider(Modifier.padding(horizontal = 16.dp), color = MaterialTheme.colorScheme.outlineVariant)
                ItemRow("Restart game", icon = Icons.Default.Refresh, enabled = enabled, action = onReset)
                ItemRow("Return to library", icon = Icons.Default.Home, enabled = enabled, action = onInstances)
            }
            TextButton(onAbout, Modifier.fillMaxWidth(), enabled = enabled) { Text("Help and about") }
        }
        if (wide) {
            Row(Modifier.fillMaxSize().padding(horizontal = 24.dp),
                horizontalArrangement = Arrangement.spacedBy(24.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(vertical = 12.dp),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (preview != null && height >= 280.dp) Image(preview, null,
                        Modifier.heightIn(max = height * .45f).aspectRatio(preview.width.toFloat() / preview.height)
                            .clip(itemShape), filterQuality = FilterQuality.None)
                    header()
                }
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) { commands() }
            }
        } else {
            Column(Modifier.align(Alignment.Center).widthIn(max = 490.dp).fillMaxWidth()
                .verticalScroll(rememberScrollState()).padding(18.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                header()
                commands()
            }
        }
    }
}
