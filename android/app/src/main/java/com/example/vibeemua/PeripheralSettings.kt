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
internal fun PeripheralSettings(options: AppOptions, update: (AppOptions) -> Unit, phone: () -> String) {
    val current = options.mobile
    var device by rememberSaveable { mutableStateOf(current.device) }
    var unmetered by rememberSaveable { mutableStateOf(current.unmetered) }
    var dns1 by rememberSaveable { mutableStateOf(current.dns1) }
    var dns2 by rememberSaveable { mutableStateOf(current.dns2) }
    var relay by rememberSaveable { mutableStateOf(current.relay) }
    var port by rememberSaveable { mutableStateOf(current.port.toString()) }
    val number = port.toIntOrNull()?.takeIf { it in 1..65535 }
    val candidate = MobileSettings(device, unmetered, dns1.trim(), dns2.trim(), relay.trim(), number ?: 0)
    val error = remember(candidate) {
        NativeBridge().validateMobile(candidate.json()) ?: "Could not validate the adapter settings."
    }
    val connected = options.serialPeripheral == SerialPeripheral.MobileAdapterGb
    Panel {
        ToggleRow("Mobile Adapter GB", connected, "Connect games that use the phone adapter.") {
            update(options.copy(serialPeripheral = if (it) SerialPeripheral.MobileAdapterGb else SerialPeripheral.None))
        }
        if (connected) {
            val value by produceState("", options.mobile) {
                while (isActive) {
                    value = withContext(Dispatchers.IO) { phone() }
                    delay(2000)
                }
            }
            ItemRow("Phone number", detail = value.ifEmpty { "Waiting for a game to initialize the adapter." })
        }
    }
    Note("Save states are unavailable when a serial device is connected. Your battery save still works.")
    SectionTitle("Mobile Adapter GB")
    Panel {
        ChoiceRow("Device", device, listOf("blue", "yellow", "green", "red"),
            { it.replaceFirstChar(Char::uppercase) }) { device = it }
        ToggleRow("Unmetered", unmetered) { unmetered = it }
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Endpoint("Primary DNS IP", dns1) { dns1 = it }
            Endpoint("Secondary DNS IP", dns2) { dns2 = it }
            Endpoint("Relay IP", relay) { relay = it }
            Endpoint("P2P port", port, true) { port = it.filter(Char::isDigit).take(5) }
            if (error.isNotEmpty()) Note(error, danger = true)
            else Note("Leave an endpoint blank to disable it. To specify a port, use 192.0.2.1:53 or [2001:db8::1]:53.")
            Button({ update(options.copy(mobile = candidate)) },
                enabled = error.isEmpty() && candidate != current,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = itemShape) {
                Text("Apply adapter settings")
            }
        }
    }
}

@Composable
internal fun Endpoint(label: String, value: String, digits: Boolean = false, change: (String) -> Unit) {
    OutlinedTextField(value, change, Modifier.fillMaxWidth(), label = { Text(label) }, singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = if (digits) KeyboardType.Number else KeyboardType.Ascii),
        shape = itemShape)
}
