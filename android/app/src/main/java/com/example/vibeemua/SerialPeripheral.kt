package com.example.vibeemua

// Ordinals 0 and 1 belong to the original None and Mobile Adapter options.
enum class SerialPeripheral(val label: String) {
    None("None"),
    MobileAdapterGb("Mobile Adapter GB"),
    Printer("Game Boy Printer"),
    LinkCable("Link cable"),
    FourPlayer("Four Player Adapter"),
}

/** Selecting either network device only opens its controls. */
internal sealed interface Attachment {
    data object Printer : Attachment
    data class Mobile(val settings: MobileSettings) : Attachment
}

internal val AppOptions.attachment: Attachment?
    get() = when (serialPeripheral) {
        SerialPeripheral.MobileAdapterGb -> Attachment.Mobile(mobile)
        SerialPeripheral.Printer -> Attachment.Printer
        SerialPeripheral.LinkCable, SerialPeripheral.FourPlayer, SerialPeripheral.None -> null
    }
