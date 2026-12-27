package com.example.vibeemua

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier

/** A file opened from Android can arrive during play. Never replace a
 * running session without a choice, or restart it for the same cartridge. */
@Composable
internal fun OpenRomDialog(library: LibraryModel, vm: EmulatorViewModel) {
    val request = library.incoming ?: return
    val inLibrary = vm.page == Destination.Library
    if (inLibrary && (!library.loaded || library.error != null)) return
    val dismiss = library::dismissRom
    if (library.busy) {
        if (!inLibrary) AlertDialog(onDismissRequest = {}, confirmButton = {},
            title = { Text("Opening game") }, text = { LinearProgressIndicator(Modifier.fillMaxWidth()) })
        return
    }
    when (request) {
        is ViewRom.Read -> LaunchedEffect(request) { library.readRom(request) }
        is ViewRom.Failure -> ErrorDialog("Unable to open game", request.message, dismiss)
        is ViewRom.Adding -> Unit
        is ViewRom.Choose -> {
            val current = vm.game
            val match = request.matches.singleOrNull()
            val warning = current?.let { "Switching games ends your session in ${it.nickname}. Save in the game first." }
            fun play(game: GameInstance) {
                if (request !== library.incoming) return
                dismiss()
                library.play = game
            }
            when {
                // Respect a manual pause and any unfinished edits to the current game.
                match != null && match.id == current?.id -> LaunchedEffect(request) { dismiss() }
                vm.link.status.active -> ErrorDialog("Link active",
                    "Disconnect the link before opening another game.", dismiss)
                request.matches.isEmpty() -> LibraryDialog(
                    LibraryRequest(LibraryAction.Add, name = request.name), dismiss, play = true, warning = warning,
                ) { name -> library.addAndPlay(request, name) }
                match == null -> AlertDialog(onDismissRequest = dismiss, title = { Text("Choose a playthrough") },
                    text = {
                        Column(Modifier.verticalScroll(rememberScrollState())) {
                            warning?.let { Text(it) }
                            for (game in request.matches) {
                                val detail = when {
                                    game.id == current?.id -> "Playing now"
                                    game.lastPlayedMillis == null -> "Added · ${playedAt(game.createdAtMillis)}"
                                    else -> "Last played · ${playedAt(game.lastPlayedMillis)}"
                                }
                                PlaythroughRow(game, library.repository, detail, { play(game) }, detailLines = 3)
                            }
                        }
                    },
                    confirmButton = { TextButton(dismiss) { Text("Cancel") } })
                inLibrary -> LaunchedEffect(request) { play(match) }
                else -> Prompt("Open ${match.nickname}?", warning ?: request.name, "Play", dismiss) { play(match) }
            }
        }
    }
}
