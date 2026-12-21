package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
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
    back: () -> Unit,
    play: () -> Unit,
    favorite: () -> Unit,
    export: () -> Unit,
    choose: (LibraryAction) -> Unit,
) {
    val game = entry.game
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
                GameArt(game, repository, Modifier.widthIn(max = 162.dp).fillMaxWidth(.32f))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(game.nickname, style = MaterialTheme.typography.headlineSmall)
                    Note(game.romDisplayName)
                    features?.let { info ->
                        val hardware = buildList {
                            add(if (info.color) "Game Boy Color" else "Game Boy")
                            if (info.superGameBoy) add("SGB")
                            if (info.clock) add("RTC")
                        }
                        Text(hardware.joinToString(" · "), color = MaterialTheme.colorScheme.primary,
                            style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
            Button(play, Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = itemShape) {
                Icon(Icons.Default.PlayArrow, null)
                Text("Play")
            }
            SectionTitle("Battery save")
            Panel {
                ItemRow("Last saved", detail = entry.lastWrite?.let(::playedAt) ?: "No save file yet")
                ItemRow("Export .sav", detail = "Last export · ${playedAt(game.lastSavExportMillis)}",
                    icon = Icons.Default.Share, enabled = entry.lastWrite != null, action = export)
                ItemRow("Import .sav", detail = "Check a file before replacing your battery save.",
                    icon = Icons.Default.Add, enabled = features?.battery != false, action = { choose(LibraryAction.Import) })
                if (entry.hasBackup) {
                    ItemRow("Restore previous save", detail = "Recover the battery file from before the last import.",
                        icon = Icons.Default.Refresh, action = { choose(LibraryAction.Restore) })
                }
            }
            if (features?.battery == false) Note("This cartridge has no battery. You can still use save states from the pause menu.")
            SectionTitle("Game file")
            Panel {
                ItemRow("Last played", detail = playedAt(game.lastPlayedMillis))
                ItemRow("Rename", icon = Icons.Default.Edit, action = { choose(LibraryAction.Rename) })
                ItemRow("Replace ROM", detail = "Keep your battery save when updating a game.",
                    icon = Icons.Default.Refresh, action = { choose(LibraryAction.Replace) })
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
internal fun LibraryDialog(request: LibraryRequest, dismiss: () -> Unit, confirm: (String) -> Unit) {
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
                        if (adding) Note(request.name)
                        OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("Name") })
                    }
                },
                confirmButton = {
                    TextButton({ confirm(name.trim()) }, enabled = name.isNotBlank()) {
                        Text(if (adding) "Add" else "Rename")
                    }
                },
                dismissButton = { TextButton(dismiss) { Text("Cancel") } })
        }
        LibraryAction.Replace -> Prompt("Replace $game?", "Use ${request.name} in this copy. Its battery save stays here. Save states made with the old ROM may no longer load.",
            "Replace ROM", dismiss, destructive = true) { confirm("") }
        LibraryAction.Delete -> Prompt("Remove $game?", "This deletes this copy, its battery save, backup and save states. Your original ROM and exported files stay where they are.",
            "Remove", dismiss, destructive = true) { confirm("") }
        LibraryAction.Import -> Prompt("Import battery save?", "Use ${request.name} for $game. Any current battery file becomes the previous save. Loading an older state can replace that progress.",
            "Import", dismiss) { confirm("") }
        LibraryAction.Restore -> Prompt("Restore previous save?", "This replaces the current battery save for $game with the backup made before the last import. Export the current file first if you need it.",
            "Restore", dismiss, destructive = true) { confirm("") }
    }
}
