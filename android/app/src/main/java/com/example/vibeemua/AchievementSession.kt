package com.example.vibeemua

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.*
import org.json.JSONObject

internal enum class AchievementPhase { SignedOut, SigningIn, Loading, Playing, Unknown, Expired, Failed, Account }

internal data class Achievement(
    val id: Long,
    val title: String,
    val description: String,
    val points: Long,
    val measured: String = "",
    val earned: Boolean = false,
    val unsupported: Boolean = false,
    val unsynced: Boolean = false,
    val badge: String = "",
    val challenge: Boolean = false,
)

internal data class Leaderboard(val title: String, val description: String, val value: String)

internal data class AchievementUnlock(val title: String, val points: Long, val badge: String)

internal data class AchievementNotice(val message: String, val unlock: AchievementUnlock?, val indicator: Boolean = false) {
    companion object {
        fun read(json: String?): AchievementNotice? {
            if (json == null) return null
            return try {
                val data = JSONObject(json)
                AchievementNotice(data.getString("message"), data.optJSONObject("unlock")?.let {
                    AchievementUnlock(it.getString("title"), it.getLong("points"), it.optString("badge"))
                }, data.optBoolean("indicator"))
            } catch (_: org.json.JSONException) { null }
        }
    }
}

internal data class AchievementProgress(
    val phase: AchievementPhase = AchievementPhase.SignedOut,
    val user: String = "",
    val game: String = "",
    val gameId: Long = 0,
    val message: String = "",
    val disconnected: Boolean = false,
    val items: List<Achievement> = emptyList(),
    val hardcore: Boolean = false,
    val presence: String = "",
    val leaderboards: List<Leaderboard> = emptyList(),
) {
    val pending get() = phase == AchievementPhase.SigningIn || phase == AchievementPhase.Loading
    val login get() = phase == AchievementPhase.SignedOut || phase == AchievementPhase.Failed || phase == AchievementPhase.Expired

    companion object {
        fun account(message: String = "Open a game to load its achievements.") =
            AchievementProgress(AchievementPhase.Account, message = message)

        fun failed() = AchievementProgress(AchievementPhase.Failed, message = "Could not read achievements.")

        fun read(json: String?): AchievementProgress {
            if (json == null) return failed()
            return try {
                val data = JSONObject(json)
                val items = data.getJSONArray("achievements")
                AchievementProgress(
                    AchievementPhase.valueOf(data.getString("phase")),
                    data.getString("user"), data.getString("game"), data.getLong("game_id"),
                    data.getString("message"), data.getBoolean("disconnected"),
                    List(items.length()) { index ->
                        val a = items.getJSONObject(index)
                        Achievement(a.getLong("id"), a.getString("title"), a.getString("description"),
                            a.getLong("points"), a.getString("measured"), a.getBoolean("earned"),
                            a.getBoolean("unsupported"), a.getBoolean("unsynced"), a.optString("badge"),
                            a.optBoolean("challenge"))
                    },
                    data.optBoolean("hardcore"), data.optString("presence"),
                    data.optJSONArray("leaderboards")?.let { boards ->
                        List(boards.length()) { index ->
                            val board = boards.getJSONObject(index)
                            Leaderboard(board.getString("title"), board.getString("description"), board.getString("value"))
                        }
                    }.orEmpty(),
                )
            } catch (_: org.json.JSONException) {
                failed()
            } catch (_: IllegalArgumentException) {
                failed()
            }
        }
    }
}

internal interface AchievementPort {
    fun signIn(user: String, password: String): Boolean
    fun resume(token: ByteArray): Boolean
    fun takeToken(): ByteArray?
    fun signOut()
    fun idle() {}
    fun progress(): String?
    fun notice(): String?
}

/** The account lasts across cartridges. Its tokens stay out of the UI,
 * navigation history, saved instance state and public progress JSON. */
internal class AchievementSession(
    private val current: () -> AchievementPort?,
    private val dispatcher: CoroutineDispatcher,
    private val scope: CoroutineScope,
    private val store: AchievementStore? = null,
    private val storageDispatcher: CoroutineDispatcher = deviceIO,
) {
    private companion object {
        // Keep key operations in order across activity or view model restarts.
        val deviceIO = Dispatchers.IO.limitedParallelism(1)
    }

    private var persistent = store?.exists() == true
    private var token: ByteArray? = null
    private var remember = false
    private var start: Job? = null
    private var remainingMs = 0L
    private var readingNotice = false
    var unlock by mutableStateOf<AchievementUnlock?>(null)
        private set
    var indicator by mutableStateOf("")
        private set

    var hasAccount by mutableStateOf(persistent)
        private set
    var warning by mutableStateOf<String?>(null)
        private set
    var progress by mutableStateOf(emptyProgress())
        private set
    var connection by mutableStateOf<AchievementPort?>(null)
        private set
    var polling by mutableStateOf(false)
        private set

    private fun emptyProgress() =
        if (hasAccount) AchievementProgress.account() else AchievementProgress()

    fun signIn(user: String, password: String, rememberMe: Boolean = false) {
        if (hasAccount || !progress.login) return
        val game = current() ?: return
        remember = rememberMe
        warning = null
        connect(game) { withContext(dispatcher) { game.signIn(user, password) } }
    }

    /** Restore only after the new handle is installed. Displaying the
     * library needs neither a network request nor a Keystore prompt. */
    fun opened() {
        detach()
        if (hasAccount) retry()
    }

    fun retry() {
        if (!hasAccount || progress.pending) return
        val game = current() ?: return
        connect(game) {
            if (token == null) withContext(NonCancellable) {
                val loaded = withContext(storageDispatcher) {
                    try { store?.load() } catch (_: Exception) { null }
                }
                if (connection === game) token = loaded else loaded?.fill(0)
            }
            if (connection !== game) return@connect false
            val copy = token?.copyOf() ?: return@connect false
            try { withContext(dispatcher) { game.resume(copy) } }
            finally { copy.fill(0) }
        }
    }

    private fun connect(game: AchievementPort, begin: suspend () -> Boolean) {
        connection = game
        progress = AchievementProgress(AchievementPhase.SigningIn)
        start = scope.launch {
            val started = begin()
            if (connection !== game) return@launch
            if (started) polling = true
            else progress = if (hasAccount) AchievementProgress.account("Could not use the saved sign-in.")
                else AchievementProgress.failed()
        }
    }

    private fun accept(next: ByteArray) {
        val changed = !next.contentEquals(token)
        token?.fill(0)
        token = next
        hasAccount = true
        val save = persistent || remember
        remember = false
        if (!changed || !save) return
        persistent = true
        val copy = next.copyOf()
        // Enqueue before returning. Sign-out uses the same serial queue
        // even if the screen closes before an earlier save finishes.
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            val success = withContext(NonCancellable + storageDispatcher) {
                try {
                    checkNotNull(store).save(copy)
                    true
                } catch (_: Exception) {
                    runCatching { store?.clear() }
                    false
                } finally {
                    copy.fill(0)
                }
            }
            if (!success && token === next) {
                persistent = false
                warning = "Could not save the sign-in. It will last until you quit."
            }
        }
    }

    /** An open list needs full snapshots. The native client processes
     * challenges with every completed frame, including fast-forward. */
    suspend fun observe(page: Destination, notify: (String) -> Unit) {
        val game = connection ?: return
        start?.join()
        while (currentCoroutineContext().isActive && polling && connection === game) {
            if (progress.pending || page == Destination.Achievements) {
                val next = withContext(dispatcher) { AchievementProgress.read(game.progress()) }
                if (connection !== game) return
                if (progress.phase == AchievementPhase.SigningIn && next.phase != AchievementPhase.SigningIn) {
                    // Finish the one-shot handoff if the player switches
                    // screens while the native call is still in flight.
                    withContext(NonCancellable) {
                        val received = withContext(dispatcher) { game.takeToken() }
                        if (connection !== game) received?.fill(0) else if (received != null) accept(received)
                    }
                    if (connection !== game) return
                }
                if (next.phase == AchievementPhase.Expired) {
                    signOut()
                    progress = next
                    return
                }
                progress = if (next.login && hasAccount) AchievementProgress.account(next.message) else next
                if (next.login || next.phase == AchievementPhase.Unknown) {
                    polling = false
                    if (next.login) withContext(dispatcher) { game.signOut() }
                    return
                }
            } else if (page != Destination.Play) {
                // Service retries in foreground menus without consuming banners
                // or copying the full list of achievements.
                withContext(dispatcher) { game.idle() }
                delay(1000)
                continue
            } else if (!readingNotice) {
                if (unlock == null) readNotice(game, notify)
                val shown = unlock
                if (shown != null && connection === game && currentCoroutineContext().isActive) {
                    val started = SystemClock.elapsedRealtime()
                    try {
                        delay(remainingMs)
                    } finally {
                        // Leaving play cancels this observer. Resume the same
                        // banner with just its unspent display time.
                        if (unlock === shown) {
                            remainingMs -= SystemClock.elapsedRealtime() - started
                            if (remainingMs <= 0L) unlock = null
                        }
                    }
                }
            }
            delay(250)
        }
    }

    private suspend fun readNotice(game: AchievementPort, notify: (String) -> Unit) {
        // The emulation thread may already have removed a notice when the page
        // changes. Finish that handoff before another observer can dequeue one.
        var plainNoticeShown = false
        readingNotice = true
        try {
            withContext(NonCancellable) {
                val notice = withContext(dispatcher) { AchievementNotice.read(game.notice()) }
                if (connection === game && notice != null) {
                    if (notice.indicator) {
                        indicator = notice.message
                    } else if (notice.unlock != null) {
                        remainingMs = 4000L
                        unlock = notice.unlock
                    } else {
                        plainNoticeShown = true
                        notify(notice.message)
                    }
                }
            }
        } finally {
            readingNotice = false
        }
        if (plainNoticeShown) delay(4000)
    }

    fun signOut() {
        val game = connection
        val clear = persistent
        persistent = false
        hasAccount = false
        warning = null
        close()
        if (game != null) scope.launch(dispatcher) { game.signOut() }
        if (clear) scope.launch(start = CoroutineStart.UNDISPATCHED) {
            val removed = withContext(NonCancellable + storageDispatcher) {
                runCatching { store?.clear() }.isSuccess
            }
            if (!removed && !hasAccount) warning = "Could not remove the saved sign-in."
        }
    }

    fun detach() {
        remainingMs = 0L
        unlock = null
        indicator = ""
        start?.cancel()
        start = null
        polling = false
        connection = null
        remember = false
        progress = emptyProgress()
    }

    fun close() {
        detach()
        token?.fill(0)
        token = null
    }
}
