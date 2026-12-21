package com.example.vibeemua

import android.content.Context
import androidx.core.content.edit
import android.view.InputDevice
import android.view.KeyEvent

enum class InputAction(val label: String, val mask: Int) {
    Up("Up", 0x04),
    Down("Down", 0x08),
    Left("Left", 0x02),
    Right("Right", 0x01),
    A("A", 0x10),
    B("B", 0x20),
    Select("Select", 0x40),
    Start("Start", 0x80),
}

data class InputMappings(
    val keyboard: Map<InputAction, Int>,
    val controller: Map<InputAction, Int>,
) {
    fun bindings(pad: Boolean) = if (pad) controller else keyboard

    fun conflicting(action: InputAction, pad: Boolean, code: Int): InputAction? =
        bindings(pad).entries.firstOrNull { it.key != action && it.value == code }?.key

    /** Swap with the existing action so accepting a conflict never strands a button. */
    fun assign(action: InputAction, pad: Boolean, code: Int): InputMappings {
        val updated = bindings(pad).toMutableMap()
        val previous = updated.getValue(action)
        conflicting(action, pad, code)?.let { updated[it] = previous }
        updated[action] = code
        return if (pad) copy(controller = updated) else copy(keyboard = updated)
    }

    fun maskForKeyEvent(event: KeyEvent, isController: Boolean): Int {
        val map = bindings(isController)
        val keyCode = event.keyCode
        val action = map.entries.firstOrNull { it.value == keyCode }?.key
        return action?.mask ?: 0
    }
}

class InputMappingsRepository(context: Context) {
    private val prefs = context.getSharedPreferences("vibeEmuA_input_mappings", Context.MODE_PRIVATE)

    fun load(): InputMappings {
        val keyboard = InputAction.entries.associateWith { a ->
            prefs.getInt("kb_${a.name}", defaultKeyboard(a))
        }
        val controller = InputAction.entries.associateWith { a ->
            prefs.getInt("pad_${a.name}", defaultController(a))
        }
        return InputMappings(keyboard = keyboard, controller = controller)
    }

    fun save(mappings: InputMappings) {
        prefs.edit {
            mappings.keyboard.forEach { (a, code) -> putInt("kb_${a.name}", code) }
            mappings.controller.forEach { (a, code) -> putInt("pad_${a.name}", code) }
        }
    }

    fun defaults() = InputMappings(
        InputAction.entries.associateWith(::defaultKeyboard),
        InputAction.entries.associateWith(::defaultController),
    )

    private fun defaultController(a: InputAction): Int {
        return when (a) {
            InputAction.Up -> KeyEvent.KEYCODE_DPAD_UP
            InputAction.Down -> KeyEvent.KEYCODE_DPAD_DOWN
            InputAction.Left -> KeyEvent.KEYCODE_DPAD_LEFT
            InputAction.Right -> KeyEvent.KEYCODE_DPAD_RIGHT
            InputAction.A -> KeyEvent.KEYCODE_BUTTON_A
            InputAction.B -> KeyEvent.KEYCODE_BUTTON_B
            InputAction.Start -> KeyEvent.KEYCODE_BUTTON_START
            InputAction.Select -> KeyEvent.KEYCODE_BUTTON_SELECT
        }
    }

    private fun defaultKeyboard(a: InputAction): Int {
        return when (a) {
            InputAction.Up -> KeyEvent.KEYCODE_DPAD_UP
            InputAction.Down -> KeyEvent.KEYCODE_DPAD_DOWN
            InputAction.Left -> KeyEvent.KEYCODE_DPAD_LEFT
            InputAction.Right -> KeyEvent.KEYCODE_DPAD_RIGHT
            InputAction.A -> KeyEvent.KEYCODE_X
            InputAction.B -> KeyEvent.KEYCODE_Z
            InputAction.Start -> KeyEvent.KEYCODE_ENTER
            InputAction.Select -> KeyEvent.KEYCODE_SHIFT_LEFT
        }
    }
}

object InputMappingStore {
    @Volatile
    private var current: InputMappings = InputMappings(
        keyboard = InputAction.entries.associateWith { KeyEvent.KEYCODE_UNKNOWN },
        controller = InputAction.entries.associateWith { KeyEvent.KEYCODE_UNKNOWN },
    )

    fun init(context: Context) {
        current = InputMappingsRepository(context).load()
    }

    fun get(): InputMappings = current

    fun set(context: Context, mappings: InputMappings) {
        current = mappings
        InputMappingsRepository(context).save(mappings)
    }
}

fun isGameControllerDevice(device: InputDevice?): Boolean {
    device ?: return false
    return isGameControllerSources(device.sources, device.keyboardType == InputDevice.KEYBOARD_TYPE_ALPHABETIC)
}

/** Keyboards often advertise SOURCE_DPAD for their arrow keys. They must not
 * occupy SGB controller slots or hide the phone's touch controls. */
internal fun isGameControllerSources(sources: Int, alphabeticKeyboard: Boolean): Boolean {
    return (sources and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
        (sources and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK ||
        (!alphabeticKeyboard && (sources and InputDevice.SOURCE_DPAD) == InputDevice.SOURCE_DPAD)
}
