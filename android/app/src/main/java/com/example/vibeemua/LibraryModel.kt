package com.example.vibeemua

import android.app.Application
import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.*
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal data class LibraryGame(
    val game: GameInstance,
    val hasSave: Boolean,
    val hasBackup: Boolean,
    val hasSession: Boolean = false,
    val hasStates: Boolean = false,
    val currentDemo: Boolean = false,
)

internal enum class LibraryOrder(val title: String) {
    Played("Recently played"), Name("Name"), Added("Recently added"),
}

internal fun List<LibraryGame>.filtered(query: String, stars: Boolean, order: LibraryOrder) =
    filter { (game) ->
        (!stars || game.favorite) && (game.nickname.contains(query.trim(), true) ||
            game.romDisplayName.contains(query.trim(), true))
    }.sortedWith(when (order) {
        LibraryOrder.Played -> compareByDescending<LibraryGame> { it.game.lastPlayedMillis }
            .thenByDescending { it.game.createdAtMillis }
        LibraryOrder.Name -> compareBy(String.CASE_INSENSITIVE_ORDER) { it.game.nickname }
        LibraryOrder.Added -> compareByDescending { it.game.createdAtMillis }
    })

internal enum class LibraryAction {
    Add, Rename, Delete, Replace, Import, Restore,
}

internal data class LibraryRequest(
    val action: LibraryAction,
    val game: GameInstance? = null,
    val uri: Uri? = null,
    val name: String = "",
)

/** Keep document confirmations and I/O alive across rotation. No operation
 * keeps an Activity or a callback to a previous composition. */
internal class LibraryModel(application: Application) : AndroidViewModel(application) {
    private val context = application
    val repository = GameInstancesRepository(context)
    var loaded by mutableStateOf(false)
        private set
    var games by mutableStateOf<List<LibraryGame>?>(null)
        private set
    var busy by mutableStateOf(false)
        private set
    var pending by mutableStateOf<LibraryRequest?>(null)
    var play by mutableStateOf<GameInstance?>(null)
    var error by mutableStateOf<String?>(null)
    var message by mutableStateOf<String?>(null)

    var incoming by mutableStateOf<ViewRom?>(null)
        private set

    private fun work(
        failed: (Exception) -> Unit = { error = it.message ?: "The file operation failed. Please try again." },
        block: suspend () -> Unit,
    ) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try { block() }
            catch (cancel: CancellationException) { throw cancel }
            catch (exception: Exception) { failed(exception) }
            finally { busy = false; loaded = true }
        }
    }

    fun receive(intent: Intent) {
        // Reopening a task from Recents must not import the original file again.
        if (intent.action != Intent.ACTION_VIEW || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        dismissRom()
        incoming = ViewRom.Read(intent.data, intent.type)
    }

    fun dismissRom() {
        (incoming as? ViewRom.Choose)?.source?.close()
        incoming = null
    }

    override fun onCleared() {
        dismissRom()
        super.onCleared()
    }

    fun readRom(request: ViewRom.Read) {
        if (request !== incoming) return
        work(failed = {
            if (incoming === request) incoming = ViewRom.Failure(when (it) {
                is IllegalArgumentException, is IllegalStateException -> it.message ?: "Invalid game file."
                else -> "Couldn’t read this file. Try Add game in the library."
            })
        }) {
            var staged: ViewRom.Choose? = null
            try {
                withContext(Dispatchers.IO) { staged = repository.prepareOpen(request) }
                // A second file may arrive before a slow provider finishes.
                if (incoming === request) {
                    incoming = staged
                    staged = null
                }
            } finally { staged?.source?.close() }
        }
    }

    fun addAndPlay(choice: ViewRom.Choose, nickname: String) {
        if (busy || choice !== incoming) return
        val adding = ViewRom.Adding()
        incoming = adding
        work(failed = {
            if (incoming === adding) incoming = ViewRom.Failure(it.message ?: "Couldn’t add this game.")
            else error = it.message ?: "Couldn’t add this game."
        }) {
            try {
                val game = withContext(Dispatchers.IO) { repository.addPrepared(choice, nickname) }
                games = withContext(Dispatchers.IO) { entries() }
                if (incoming === adding) {
                    incoming = null
                    play = game
                }
            } finally { choice.source?.close() }
        }
    }

    fun refresh() = update()

    private fun entries() = repository.list().map { game ->
        LibraryGame(game, repository.savFile(game.id).isFile, repository.backupFile(game.id).isFile,
            repository.lastSession(game.id).present, repository.stateDirectory(game.id).isDirectory,
            currentDemo = repository.isCurrentDemo(game))
    }

    private fun update(notice: String? = null, change: GameInstancesRepository.() -> Unit = {}) = work {
        games = withContext(Dispatchers.IO) {
            repository.change()
            entries()
        }
        if (notice != null) message = notice
    }

    fun runDemo() = work { play = withContext(Dispatchers.IO) { repository.demo() } }
    fun favorite(game: GameInstance) = update { toggleFavorite(game.id) }
    fun export(id: String, uri: Uri) = update("In-game save exported.") { exportSavToUri(id, uri) }

    fun picked(action: LibraryAction, gameId: String?, uri: Uri) = work {
        pending = withContext(Dispatchers.IO) {
            val game = gameId?.let { checkNotNull(repository.get(it)) { "This game is no longer available." } }
            val name = context.documentName(uri, if (action == LibraryAction.Import) "game.sav" else "game.gb")
            LibraryRequest(action, game, uri, name)
        }
    }

    fun confirm(request: LibraryRequest, name: String = "") {
        if (busy) return
        pending = null
        val game = request.game
        when (request.action) {
            LibraryAction.Add -> update("Game added.") {
                createFromRomUri(checkNotNull(request.uri), request.name, name)
            }
            LibraryAction.Rename -> update { rename(checkNotNull(game).id, name) }
            LibraryAction.Replace -> update("Game updated.") {
                replaceRomFromUri(checkNotNull(game).id, checkNotNull(request.uri), request.name)
            }
            LibraryAction.Import -> update("In-game save imported.") {
                importSavFromUri(checkNotNull(game).id, checkNotNull(request.uri))
            }
            LibraryAction.Restore -> update("Previous save restored.") { restoreBackup(checkNotNull(game).id) }
            LibraryAction.Delete -> update("Removed from your library.") { deleteInstance(checkNotNull(game).id) }
        }
    }
}
