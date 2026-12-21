package com.example.vibeemua

import androidx.annotation.Keep
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.*

/** Only these fields are persisted. Starting a listener always takes a tap. */
data class LinkEndpoint(val host: String = "", val port: Int = 5000) {
    internal val canConnect get() = port in 1..65535 && host.isNotEmpty() &&
        host.toByteArray().size <= 253 && host.none(Char::isWhitespace)
}

/** Constructed by NativeBridge.pollLink on the emulator dispatcher. */
@Keep
data class LinkStatus(
    val active: Boolean = false,
    val listeningPort: Int = 0,
    val connected: Boolean = false,
    val peerPaused: Boolean = false,
    val problem: String = "",
    val player: Int = 0,
    val playing: Boolean = false,
    val seats: String = "",
) {
    val room get() = player != 0
    val pausedLabel get() = if (room) "Room paused" else "Partner paused"
    val label: String get() = when {
        problem.isNotEmpty() -> "Link failed"
        peerPaused -> pausedLabel
        room -> "Player $player · " + if (playing) "In game" else "Lobby"
        connected -> "Connected"
        listeningPort != 0 -> "Listening on port $listeningPort"
        active -> "Connecting…"
        else -> "Disconnected"
    }
    val stopLabel: String get() = when {
        room -> if (player == 1) "Close room" else "Leave room"
        connected -> "Disconnect"
        listeningPort != 0 -> "Stop listening"
        else -> "Cancel connection"
    }
}

/** One observer per game. Only native I/O runs outside the main dispatcher.
 * The view model survives rotation, including an in-progress handshake. */
internal class LinkSession(
    private val emulator: Emulator,
    private val dispatcher: CoroutineDispatcher,
    private val scope: CoroutineScope,
) {
    var status by mutableStateOf(LinkStatus())
        private set
    var notice by mutableStateOf<String?>(null)
    // Never echo a remote pause. Our partner might be waiting for us to resume.
    var localPaused = true
    private var monitor: Job? = null

    suspend fun start(listen: Boolean, endpoint: LinkEndpoint, four: Boolean) {
        if (status.active) return
        forget()
        val started = withContext(dispatcher) { emulator.startLink(listen, endpoint, four) }
        if (!started) {
            status = LinkStatus(problem = "Could not connect. Check the game, host and port.")
            return
        }
        status = LinkStatus(active = true)
        monitor = scope.launch {
            while (isActive) {
                val paused = localPaused
                val next = withContext(dispatcher) { emulator.pollLink(paused) }
                val wasConnected = status.connected
                status = next
                if (!next.active) {
                    notice = if (next.problem.isEmpty()) "Link disconnected" else next.problem
                    break
                }
                if (next.connected && !wasConnected) {
                    notice = if (next.room) "Joined as player ${next.player}" else "Link connected"
                }
                delay(75)
            }
        }
    }

    suspend fun disconnect() {
        monitor?.cancelAndJoin()
        withContext(dispatcher) { emulator.disconnectLink() }
        forget()
    }

    /** Call only when the underlying handle has already been retired or reset. */
    fun forget() {
        monitor?.cancel()
        monitor = null
        status = LinkStatus()
        notice = null
    }
}
