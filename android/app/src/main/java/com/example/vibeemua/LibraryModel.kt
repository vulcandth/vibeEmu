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
    val artRevision: Long? = null,
)

internal fun GameInstancesRepository.libraryEntry(game: GameInstance) = LibraryGame(
    game,
    hasSave = savFile(game.id).isFile,
    hasBackup = backupFile(game.id).isFile,
    hasSession = lastSession(game.id).present,
    hasStates = stateDirectory(game.id).isDirectory,
    currentDemo = isCurrentDemo(game),
    artRevision = boxArt(game.id).takeIf { it.isFile }?.lastModified(),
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
    private enum class Work { Idle, Favorite, Files }
    private var workState by mutableStateOf(Work.Idle)
    val busy get() = workState != Work.Idle
    val showProgress get() = workState == Work.Files
    var pending by mutableStateOf<LibraryRequest?>(null)
    var play by mutableStateOf<GameInstance?>(null)
    var error by mutableStateOf<String?>(null)
    var message by mutableStateOf<String?>(null)

    var incoming by mutableStateOf<ViewRom?>(null)
        private set

    var restore by mutableStateOf<ProgressRestore?>(null)
        private set

    fun backUpProgress(uri: Uri, touch: TouchStyle) = work {
        withContext(Dispatchers.IO) {
            context.contentResolver.openOutputStream(uri, "wt")?.use {
                repository.writeProgress(context.filesDir, touch, it)
            } ?: error("Cannot write the backup.")
        }
        message = "Progress backed up. Keep your ROMs separately."
    }

    fun previewProgress(uri: Uri) = work(failed = {
        error = if (it is IllegalStateException) it.message else "Cannot read this progress backup."
    }) {
        var next: ProgressRestore? = null
        try {
            withContext(Dispatchers.IO) {
                next = context.openDocument(uri).use { ProgressRestore.prepare(context, repository, it) }
            }
            restore?.close()
            restore = next
        } finally {
            if (restore !== next) next?.close()
        }
    }

    fun locateRom(digest: String, uri: Uri) = work {
        val pending = restore ?: return@work
        restore = withContext(Dispatchers.IO) {
            context.openDocument(uri).use { pending.attach(digest, it) }
        }
    }

    fun cancelPreview() {
        val pending = restore ?: return
        restore = null
        viewModelScope.launch(Dispatchers.IO) { pending.close() }
    }

    fun restoreProgress(chosen: Set<String>, prints: Boolean, applyControls: ((TouchStyle) -> Unit)?) = work {
        val pending = restore ?: return@work
        withContext(Dispatchers.IO) { repository.restore(pending, chosen, prints) }
        cancelPreview()
        applyControls?.invoke(pending.progress.touch)
        games = withContext(Dispatchers.IO) { entries() }
        message = when (chosen.size) {
            0 -> "Backup restored."
            1 -> "Restored one playthrough."
            else -> "Restored ${chosen.size} playthroughs."
        }
    }

    private fun work(
        kind: Work = Work.Files,
        failed: (Exception) -> Unit = { error = it.message ?: "The file operation failed. Please try again." },
        block: suspend () -> Unit,
    ) {
        if (busy) return
        workState = kind
        error = null
        viewModelScope.launch {
            try { block() }
            catch (cancel: CancellationException) { throw cancel }
            catch (exception: Exception) { failed(exception) }
            finally { workState = Work.Idle; loaded = true }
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
        restore?.close()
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

    private fun entries() = repository.list().map(repository::libraryEntry)

    private fun update(notice: String? = null, change: GameInstancesRepository.() -> Unit = {}) = work {
        games = withContext(Dispatchers.IO) {
            repository.change()
            entries()
        }
        if (notice != null) message = notice
    }

    fun runDemo() = work { play = withContext(Dispatchers.IO) { repository.demo() } }
    fun favorite(game: GameInstance) = work(Work.Favorite) {
        // Updating a heart changes only the index. Keep the thumbnails and
        // session details without scanning every game directory again.
        val updated = withContext(Dispatchers.IO) { repository.toggleFavorite(game.id) }
        games = games?.map { if (it.game.id == updated.id) it.copy(game = updated) else it }
    }
    fun changeArt(id: String, uri: Uri?) = update { setBoxArt(id, uri) }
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
