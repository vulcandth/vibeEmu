package com.example.vibeemua

import android.app.Application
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
    val lastWrite: Long?,
    val hasBackup: Boolean,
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

    private fun work(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try { block() }
            catch (cancel: CancellationException) { throw cancel }
            catch (exception: Exception) { error = exception.message ?: "The file operation failed. Please try again." }
            finally { busy = false; loaded = true }
        }
    }

    fun refresh() = update()

    private fun update(notice: String? = null, change: GameInstancesRepository.() -> Unit = {}) = work {
        games = withContext(Dispatchers.IO) {
            repository.change()
            repository.list().map { game ->
                LibraryGame(game, repository.savLastWriteMillis(game.id), repository.backupFile(game.id).isFile)
            }
        }
        if (notice != null) message = notice
    }

    fun runDemo() = work { play = withContext(Dispatchers.IO) { repository.demo() } }
    fun favorite(game: GameInstance) = update { toggleFavorite(game.id) }
    fun export(id: String, uri: Uri) = update("Battery save exported.") { exportSavToUri(id, uri) }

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
            LibraryAction.Import -> update("Battery save imported.") {
                importSavFromUri(checkNotNull(game).id, checkNotNull(request.uri))
            }
            LibraryAction.Restore -> update("Previous battery save restored.") { restoreBackup(checkNotNull(game).id) }
            LibraryAction.Delete -> update("Removed from your library.") { deleteInstance(checkNotNull(game).id) }
        }
    }
}
