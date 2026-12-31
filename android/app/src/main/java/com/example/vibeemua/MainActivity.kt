package com.example.vibeemua

import android.content.Intent
import android.hardware.input.InputManager
import android.os.Bundle
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import kotlin.math.abs

class MainActivity : ComponentActivity(), InputManager.InputDeviceListener {
    private val vm: EmulatorViewModel by viewModels()
    private val library: LibraryModel by viewModels()
    private val boostKey = mutableStateOf(false)
    private var gameplayInputEnabled = false
    private var activityResumed = false
    private var windowFocused = false
    // A loss and regain of focus can happen between Compose frames. A Boolean
    // would then look unchanged even though we stopped the player and inputs.
    private var focusSequence = 0
    private val foregroundSession = mutableStateOf<Int?>(null)
    private val menuRequests = mutableIntStateOf(0)

    private val controllerSlots = ControllerSlots()
    private val rumblePad = mutableStateOf<Int?>(null)
    private val controllerPressedMasksState = mutableStateOf(List(4) { 0 })
    private val controllerNamesState = mutableStateOf(List(4) { "No controller" })
    private val keyboardPressedMaskState = mutableIntStateOf(0)

    private fun publishControllers() {
        rumblePad.value = controllerSlots.rumbleDevice(vm.emulator.isSgbHost)
        controllerPressedMasksState.value = controllerSlots.pressedMasks()
        controllerNamesState.value = controllerSlots.deviceIds().map { id ->
            id?.let { InputDevice.getDevice(it)?.name } ?: "No controller"
        }
    }

    override fun onInputDeviceAdded(deviceId: Int) {
        if (isGameControllerDevice(InputDevice.getDevice(deviceId))) {
            controllerSlots.assign(deviceId)
            publishControllers()
        }
    }
    override fun onInputDeviceRemoved(deviceId: Int) {
        controllerSlots.remove(deviceId)
        publishControllers()
    }
    override fun onInputDeviceChanged(deviceId: Int) {
        if (isGameControllerDevice(InputDevice.getDevice(deviceId))) onInputDeviceAdded(deviceId)
        else onInputDeviceRemoved(deviceId)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        InputMappingStore.init(this)
        val inputManager = getSystemService(InputManager::class.java)
        inputManager.registerInputDeviceListener(this, null)
        inputManager.inputDeviceIds.forEach(::onInputDeviceAdded)
        // The Activity-scoped library already owns a pending file across rotation.
        if (savedInstanceState == null) library.receive(intent)
        enableEdgeToEdge()
        setContent {
            PlayerApp(
                vm, library, foregroundSession.value,
                controllerNamesState.value, controllerPressedMasksState.value, rumblePad.value,
                keyboardPressedMaskState.intValue, boostKey.value, menuRequests.intValue,
                ::enableGameplay,
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        library.receive(intent)
    }

    private fun releaseInput() {
        boostKey.value = false
        controllerSlots.releaseButtons()
        keyboardPressedMaskState.intValue = 0
        publishControllers()
    }

    private fun enableGameplay(active: Boolean) {
        gameplayInputEnabled = active
        if (active) {
            rumblePad.value = controllerSlots.rumbleDevice(vm.emulator.isSgbHost)
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            releaseInput()
        }
    }

    private fun setControllerMaskBit(mask: Int, pressed: Boolean, deviceId: Int?) {
        if (deviceId != null) {
            controllerSlots.setButton(deviceId, mask, pressed)
            publishControllers()
        } else {
            val current = keyboardPressedMaskState.intValue
            keyboardPressedMaskState.intValue = if (pressed) current or mask else current and mask.inv()
        }
    }

    // This is the public Activity callback; AndroidX's internal superclass is
    // restricted, but forwarding unhandled events preserves Compose dispatch.
    @android.annotation.SuppressLint("RestrictedApi")
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val escape = event.keyCode == KeyEvent.KEYCODE_ESCAPE &&
            (vm.page == Destination.Play || vm.page == Destination.Pause)
        if (escape || event.keyCode == KeyEvent.KEYCODE_MENU || event.keyCode == KeyEvent.KEYCODE_BUTTON_MODE) {
            if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) menuRequests.intValue++
            return true
        }
        if (!gameplayInputEnabled) return super.dispatchKeyEvent(event)

        val isController = isGameControllerDevice(event.device)
        val mappings = InputMappingStore.get()
        val mask = mappings.maskForKeyEvent(event, isController)
        if (mask != 0) {
            when (event.action) {
                KeyEvent.ACTION_DOWN -> {
                    setControllerMaskBit(mask, true, if (isController) event.deviceId else null)
                    return true
                }
                KeyEvent.ACTION_UP -> {
                    setControllerMaskBit(mask, false, if (isController) event.deviceId else null)
                    return true
                }
            }
        }
        if ((isController && event.keyCode == KeyEvent.KEYCODE_BUTTON_R2) ||
            (!isController && event.keyCode == KeyEvent.KEYCODE_TAB)
        ) {
            boostKey.value = event.action == KeyEvent.ACTION_DOWN
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    private fun getCenteredAxis(event: MotionEvent, device: InputDevice, axis: Int): Float {
        val range = device.getMotionRange(axis, event.source) ?: return 0f
        val value = event.getAxisValue(axis)
        return if (abs(value) > range.flat) value else 0f
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        if (!gameplayInputEnabled) return super.dispatchGenericMotionEvent(event)
        if (event.action == MotionEvent.ACTION_MOVE && isGameControllerDevice(event.device)) {
            val device = event.device
            if (device != null && (event.source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK) {
                val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
                val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)

                val lx = getCenteredAxis(event, device, MotionEvent.AXIS_X)
                val ly = getCenteredAxis(event, device, MotionEvent.AXIS_Y)

                val threshold = 0.35f
                var dpadBits = 0

                // Prefer HAT if present; otherwise fall back to left stick.
                if (hatX <= -0.5f || lx <= -threshold) dpadBits = dpadBits or InputAction.Left.mask
                if (hatX >= 0.5f || lx >= threshold) dpadBits = dpadBits or InputAction.Right.mask
                if (hatY <= -0.5f || ly <= -threshold) dpadBits = dpadBits or InputAction.Up.mask
                if (hatY >= 0.5f || ly >= threshold) dpadBits = dpadBits or InputAction.Down.mask

                controllerSlots.setDirections(event.deviceId, dpadBits)
                publishControllers()
                return true
            }
        }
        return super.dispatchGenericMotionEvent(event)
    }

    override fun onResume() {
        super.onResume()
        activityResumed = true
        // During recreation Android can keep the focused window attached
        // without delivering another focus callback to the new Activity.
        // Sample it now and once the replacement content is attached.
        windowFocused = hasWindowFocus()
        updateForeground()
        window.decorView.post {
            if (activityResumed && !isDestroyed) {
                windowFocused = hasWindowFocus()
                updateForeground()
            }
        }
    }

    override fun onPause() {
        super.onPause()
        activityResumed = false
        updateForeground()
        vm.flush()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        windowFocused = hasFocus
        updateForeground()
    }

    private fun updateForeground() {
        val foreground = activityResumed && windowFocused
        if (foreground == (foregroundSession.value != null)) return
        foregroundSession.value = if (foreground) ++focusSequence else null
        vm.emulator.setForeground(foreground)
        if (!foreground) {
            enableGameplay(false)
            vm.releaseButtons()
        }
    }

    override fun onDestroy() {
        getSystemService(InputManager::class.java).unregisterInputDeviceListener(this)
        super.onDestroy()
    }
}
