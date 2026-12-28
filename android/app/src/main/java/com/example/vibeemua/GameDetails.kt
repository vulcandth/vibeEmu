package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun GameDetails(
    entry: LibraryGame,
    repository: GameInstancesRepository,
    saveSession: Boolean,
    back: () -> Unit,
    play: (GameStart) -> Unit,
    favorite: () -> Unit,
    export: () -> Unit,
    chooseArt: () -> Unit,
    removeArt: () -> Unit,
    choose: (LibraryAction) -> Unit,
) {
    val game = entry.game
    val resume = saveSession && entry.hasSession
    var boot by rememberSaveable(game.id) { mutableStateOf(false) }
    var remove by rememberSaveable(game.id) { mutableStateOf(false) }
    if (remove) Prompt("Remove box art?", "The original image stays on your device.", "Remove",
        { remove = false }, destructive = true) { remove = false; removeArt() }
    if (boot) Prompt("Start from the title screen?", "This ends your last session. Your in-game save and manual states stay available.",
        "Start game", { boot = false }) { boot = false; play(GameStart.Boot) }
    val features by produceState(game.features, game) {
        if (value == null) value = withContext(Dispatchers.IO) {
            runCatching { repository.features(game) }.getOrNull()
        }
    }
    Page("Game details", back, actions = { FavoriteButton(game, favorite) }) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                key(entry.hasSession, entry.hasBackup, entry.artRevision) {
                    GameArt(game, repository, Modifier.widthIn(max = 162.dp).fillMaxWidth(.32f))
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(game.nickname, style = MaterialTheme.typography.headlineSmall)
                    Note(game.romDisplayName)
                    features?.let { info ->
                        val hardware = buildList {
                            add(if (info.color) "Game Boy Color" else "Game Boy")
                            if (info.superGameBoy) add("SGB")
                            if (info.clock) add("RTC")
                            if (!info.battery) add("No battery")
                        }
                        Text(hardware.joinToString(" · "), color = MaterialTheme.colorScheme.primary,
                            style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
            Button({ play(GameStart.Play) }, Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = itemShape) {
                Icon(Icons.Default.PlayArrow, null)
                Spacer(Modifier.width(6.dp))
                Text(if (resume) "Resume" else "Play")
            }
            if (resume || entry.hasStates) Panel {
                if (resume) ItemRow("Start from title screen", icon = Icons.Default.Refresh, action = { boot = true })
                if (entry.hasStates) ItemRow("Load save state…", icon = Icons.AutoMirrored.Filled.List, action = { play(GameStart.ChooseState) })
            }
            if (features?.battery != false || entry.hasSave || entry.hasBackup) {
                SectionTitle("Save files")
                Panel {
                    ItemRow("Export in-game save (.sav)",
                        detail = when {
                            !entry.hasSave -> "Save in the game first."
                            game.lastSavExportMillis != null -> "Last export · ${playedAt(game.lastSavExportMillis)}"
                            else -> "To include recent progress, save in the game first."
                        },
                        icon = Icons.Default.Share, enabled = entry.hasSave, action = export)
                    ItemRow("Import in-game save (.sav)", icon = Icons.Default.Add, enabled = features?.battery != false, action = { choose(LibraryAction.Import) })
                    if (entry.hasBackup) {
                        ItemRow("Restore previous save", icon = Icons.Default.Refresh, action = { choose(LibraryAction.Restore) })
                    }
                }
            }
            SectionTitle("Game file")
            Panel {
                ItemRow("Last played", detail = playedAt(game.lastPlayedMillis))
                ItemRow("Rename", icon = Icons.Default.Edit, action = { choose(LibraryAction.Rename) })
                ItemRow(if (entry.artRevision == null) "Add box art…" else "Change box art…",
                    icon = PlayerIcons.Screenshot, action = chooseArt)
                if (entry.artRevision != null) {
                    ItemRow("Remove box art", icon = Icons.Default.Delete, action = { remove = true })
                }
                ItemRow("Replace ROM", icon = Icons.Default.Refresh, action = { choose(LibraryAction.Replace) })
                ItemRow("Remove game", icon = Icons.Default.Delete, destructive = true,
                    action = { choose(LibraryAction.Delete) })
            }
        }
    }
}

@Composable
internal fun ErrorDialog(title: String, message: String, dismiss: () -> Unit) {
    AlertDialog(onDismissRequest = dismiss, title = { Text(title) },
        text = { Text(message, Modifier.verticalScroll(rememberScrollState())) },
        confirmButton = { TextButton(dismiss) { Text("OK") } })
}

@Composable
internal fun LibraryDialog(
    request: LibraryRequest, dismiss: () -> Unit, play: Boolean = false,
    warning: String? = null, confirm: (String) -> Unit,
) {
    val game = request.game?.nickname.orEmpty()
    when (request.action) {
        LibraryAction.Add, LibraryAction.Rename -> {
            val adding = request.action == LibraryAction.Add
            var name by rememberSaveable(request) { mutableStateOf(
                if (adding) request.name.substringBeforeLast('.').ifBlank { request.name } else game
            ) }
            AlertDialog(onDismissRequest = dismiss,
                title = { Text(if (adding) "Add game" else "Rename game") },
                text = {
                    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        warning?.let { Text(it) }
                        if (adding) Note(request.name)
                        OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("Name") })
                    }
                },
                confirmButton = {
                    TextButton({ confirm(name.trim()) }, enabled = name.isNotBlank()) {
                        Text(if (play) "Add and play" else if (adding) "Add" else "Rename")
                    }
                },
                dismissButton = { TextButton(dismiss) { Text("Cancel") } })
        }
        LibraryAction.Replace -> Prompt("Replace $game?", "Use ${request.name} with the current in-game save. The game will start from the title screen. Manual states stay with the old ROM.",
            "Replace ROM", dismiss, destructive = true) { confirm("") }
        LibraryAction.Delete -> Prompt("Remove $game?", "This deletes this copy, its in-game save, backup, session and save states. Your original ROM and exported files stay where they are.",
            "Remove", dismiss, destructive = true) { confirm("") }
        LibraryAction.Import -> Prompt("Import in-game save?", "Use ${request.name} for $game. The game will start from the title screen. Any existing save will be backed up.",
            "Import", dismiss) { confirm("") }
        LibraryAction.Restore -> Prompt("Restore previous save?", "Replace the in-game save for $game with the copy from before the last import. The game will start from the title screen.",
            "Restore", dismiss, destructive = true) { confirm("") }
    }
}
