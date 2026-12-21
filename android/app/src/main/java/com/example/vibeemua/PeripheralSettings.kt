package com.example.vibeemua

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*

@Composable
internal fun PeripheralSettings(
    options: AppOptions,
    update: (AppOptions) -> Unit,
    phone: () -> String,
    link: LinkControls,
) {
    val selected = options.serialPeripheral
    Panel {
        ChoiceRow("Serial device", selected, listOf(SerialPeripheral.None, SerialPeripheral.Printer,
            SerialPeripheral.MobileAdapterGb, SerialPeripheral.LinkCable, SerialPeripheral.FourPlayer), { it.label },
            enabled = !link.status.active) { update(options.copy(serialPeripheral = it)) }
    }
    when (selected) {
        SerialPeripheral.None -> Unit
        SerialPeripheral.Printer -> Note("Open Print gallery from the library or game menu.")
        SerialPeripheral.LinkCable -> LinkSettings(options.link, link, four = false)
        SerialPeripheral.FourPlayer -> LinkSettings(options.room, link, four = true)
        SerialPeripheral.MobileAdapterGb -> AdapterSettings(options, update, phone, link.loaded)
    }
    if (link.status.active || options.attachment != null) Note("Disconnect to use save states.")
}

@Composable
private fun AdapterSettings(
    options: AppOptions,
    update: (AppOptions) -> Unit,
    phone: () -> String,
    loaded: Boolean,
) {
    val current = options.mobile
    var device by rememberSaveable { mutableStateOf(current.device) }
    var unmetered by rememberSaveable { mutableStateOf(current.unmetered) }
    var dns1 by rememberSaveable { mutableStateOf(current.dns1) }
    var dns2 by rememberSaveable { mutableStateOf(current.dns2) }
    var relay by rememberSaveable { mutableStateOf(current.relay) }
    var port by rememberSaveable { mutableStateOf(current.port.toString()) }
    val number = portNumber(port)
    val candidate = MobileSettings(device, unmetered, dns1.trim(), dns2.trim(), relay.trim(), number ?: 0)
    val error = remember(candidate) {
        NativeBridge().validateMobile(candidate.json()) ?: "Could not validate the adapter settings."
    }
    Panel {
        if (loaded) {
            val value by produceState("", options.mobile) {
                while (isActive) {
                    value = withContext(Dispatchers.IO) { phone() }
                    delay(2000)
                }
            }
            ItemRow("Phone number", detail = value.ifEmpty { "Waiting for game…" })
            HorizontalDivider(Modifier.padding(horizontal = 16.dp))
        }
        Disclosure("Adapter settings", "Device, billing, DNS and relay") {
            ChoiceRow("Device", device, listOf("blue", "yellow", "green", "red"),
                { it.replaceFirstChar(Char::uppercase) }) { device = it }
            ToggleRow("Unmetered", unmetered) { unmetered = it }
            Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Endpoint("Primary DNS IP", dns1) { dns1 = it }
                Endpoint("Secondary DNS IP", dns2) { dns2 = it }
                Endpoint("Relay IP", relay) { relay = it }
                Endpoint("P2P port", port, true) { port = it }
                if (error.isNotEmpty()) Note(error, danger = true)
                else Note("Blank addresses are disabled.")
                Button({ update(options.copy(mobile = candidate)) },
                    enabled = error.isEmpty() && candidate != current,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = itemShape) {
                    Text("Apply adapter settings")
                }
            }
        }
    }
}

internal fun portNumber(text: String): Int? =
    text.trim().takeIf { it.all { c -> c in '0'..'9' } }?.toIntOrNull()?.takeIf { it in 1..65535 }

@Composable
internal fun Endpoint(
    label: String,
    value: String,
    digits: Boolean = false,
    enabled: Boolean = true,
    change: (String) -> Unit,
) {
    OutlinedTextField(value, change, Modifier.fillMaxWidth(), label = { Text(label) }, singleLine = true,
        enabled = enabled, isError = digits && portNumber(value) == null,
        keyboardOptions = KeyboardOptions(keyboardType = if (digits) KeyboardType.Number else KeyboardType.Ascii),
        shape = itemShape)
}
