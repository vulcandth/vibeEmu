package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.net.Inet4Address
import java.net.NetworkInterface
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal class LinkControls(
    val status: LinkStatus = LinkStatus(),
    val loaded: Boolean = false,
    val ready: Boolean = false,
    val start: (Boolean, LinkEndpoint) -> Unit = { _, _ -> },
    val stop: () -> Unit = {},
)

// Read only this device's addresses, and only while it is listening.
// No discovery broadcasts or third-party address lookup services.
private fun localAddresses(): String = runCatching {
    NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
        .filter { it.isUp && !it.isLoopback }
        .flatMap { it.inetAddresses.toList() }
        .filterIsInstance<Inet4Address>()
        .filter { it.isSiteLocalAddress }
        .mapNotNull { it.hostAddress }
        .distinct().joinToString(", ")
}.getOrDefault("")

@Composable
internal fun LinkSettings(saved: LinkEndpoint, controls: LinkControls, four: Boolean = false) {
    val status = controls.status
    var host by rememberSaveable(four) { mutableStateOf(saved.host) }
    var port by rememberSaveable(four) { mutableStateOf(saved.port.toString()) }
    val endpoint = LinkEndpoint(host.trim(), portNumber(port) ?: 0)
    val focus = LocalFocusManager.current
    val ready = controls.loaded && controls.ready && endpoint.port != 0
    fun start(listen: Boolean) {
        focus.clearFocus()
        controls.start(listen, endpoint)
    }

    Panel {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (status.active) {
                Text(status.label, Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    style = MaterialTheme.typography.titleMedium)
                if (status.room) {
                    status.seats.lineSequence().forEachIndexed { index, state ->
                        val you = index + 1 == status.player
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Text("Player ${index + 1}" + if (you) " (you)" else "",
                                Modifier.weight(1f), style = if (you) MaterialTheme.typography.titleSmall else MaterialTheme.typography.bodyMedium)
                            Text(state, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
                if (status.listeningPort != 0) {
                    if (status.room) Text("Port ${status.listeningPort}")
                    val addresses by produceState("", status.listeningPort) {
                        value = withContext(Dispatchers.IO) { localAddresses() }
                    }
                    if (addresses.isNotEmpty()) SelectionContainer {
                        Text(addresses, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleMedium)
                    }
                } else if (!status.connected) {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                OutlinedButton(controls.stop, Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    enabled = controls.ready, shape = itemShape) { Text(status.stopLabel) }
            } else {
                if (!controls.loaded) Note("Open a game to connect.")
                else Note("Unencrypted connection. Use a trusted network.")
                Endpoint("Host or IP address", host) { host = it }
                Endpoint("Port", port, digits = true) { port = it }
                if (endpoint.port == 0) Note("Enter a port from 1 to 65535.", danger = true)
                else if (endpoint.host.isNotEmpty() && !endpoint.canConnect)
                    Note("Enter a host name or IP address without spaces.", danger = true)
                else if (status.problem.isNotEmpty()) Note(status.problem, danger = true)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    FilledTonalButton({ start(true) }, Modifier.weight(1f).heightIn(min = 48.dp),
                        enabled = ready, shape = itemShape, contentPadding = PaddingValues(8.dp)) {
                        Text(if (four) "Host room" else "Listen")
                    }
                    Button({ start(false) }, Modifier.weight(1f).heightIn(min = 48.dp),
                        enabled = ready && endpoint.canConnect, shape = itemShape, contentPadding = PaddingValues(8.dp)) {
                        Text(if (four) "Join room" else "Connect")
                    }
                }
            }
        }
    }
}
