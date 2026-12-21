package com.example.vibeemua

// Ordinals 0 and 1 belong to the original None and Mobile Adapter options.
enum class SerialPeripheral(val label: String) {
    None("None"),
    MobileAdapterGb("Mobile Adapter GB"),
    Printer("Game Boy Printer"),
    LinkCable("Link cable"),
}

/** Selecting Link cable only opens its controls. The port stays free until Listen or Connect. */
internal sealed interface Attachment {
    data object Printer : Attachment
    data class Mobile(val settings: MobileSettings) : Attachment
}

internal val AppOptions.attachment: Attachment?
    get() = when (serialPeripheral) {
        SerialPeripheral.MobileAdapterGb -> Attachment.Mobile(mobile)
        SerialPeripheral.Printer -> Attachment.Printer
        SerialPeripheral.LinkCable, SerialPeripheral.None -> null
    }
