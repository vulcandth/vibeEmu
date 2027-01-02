package com.example.vibeemua

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.*
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
internal fun TouchInput.Buttons(
    scene: LayoutScene, style: TouchStyle, enabled: Boolean, onPause: () -> Unit,
    boost: Boolean, onBoost: (Boolean) -> Unit, quickSave: Boolean, quickLoad: Boolean,
    soundEnabled: Boolean, onShortcut: (Control) -> Unit,
    allowSlow: Boolean = true,
) {
    DisposableEffect(this, enabled, scene) { onDispose { release() } }
    val face = remember(scene) { scene.boxes.filterKeys { it.face } }
    val menu = remember(scene) { scene.boxes.filterKeys { it.menu } }
    Keys("touch-actions", face, scene.layout, enabled, style.haptics)
    Keys("touch-start-select", menu, scene.layout, enabled, style.haptics)
    for ((key, box) in scene.boxes) {
        val spec = scene.layout.parts.getValue(key)
        val at = Modifier.atBounds(box, key).alpha(spec.opacity / 100f)
        when {
            key == Control.DPad -> TouchDPad(style, directions, { directions = it }, at, enabled)
            key == Control.Pause -> PauseButton(onPause, at)
            key == Control.FastForward -> SpeedButton(boost, { active ->
                if (active) slow = false
                onBoost(active)
            }, at, enabled)
            key == Control.Slow -> if (allowSlow) SpeedButton(slow && !boost, { active ->
                if (active) onBoost(false)
                slow = active
            }, at, enabled, slowMotion = true)
            key.turbo -> TurboKey(key, spec, at, enabled, style.haptics)
            key.shortcut -> ShortcutKey(key, at, enabled && when (key) {
                Control.QuickSave -> quickSave
                Control.QuickLoad -> quickLoad
                else -> true
            }, style.haptics, soundEnabled, onShortcut)
        }
    }
}

/** Capture the initial touch on the individual key. Only the moving finger
 * consults the other hit boxes. The empty space between keys stays available
 * for a different control, even when Start and Select are on opposite sides. */
@Composable
private fun TouchInput.Keys(tag: String, boxes: ControlBoxes, layout: PadLayout, enabled: Boolean, haptics: Boolean) {
    if (boxes.isEmpty()) return
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val vibrate by rememberUpdatedState(haptics)
    val area = boxes.envelope()
    fun press(source: Any, bits: Int) {
        val old = mask
        update(source, bits)
        if (vibrate && bits and old.inv() != 0) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    }
    Box(Modifier.atBounds(area).testTag(tag), contentAlignment = AbsoluteAlignment.TopLeft) {
        for ((key, box) in boxes) key(key) {
            val action = key.action!!
            val down = mask and action.mask != 0
            ControlArt(key, down, Modifier.atBounds(box.translate(-area.topLeft), key)
                .alpha(layout.parts.getValue(key).opacity / 100f)
                .semantics(mergeDescendants = true) {
                    role = Role.Button
                    stateDescription = if (down) "Pressed" else "Released"
                    if (enabled) {
                        onClick(label = "Press ${key.label}") {
                            scope.launch {
                                val source = Any()
                                press(source, action.mask)
                                try { delay(100) } finally { update(source, 0) }
                            }
                            true
                        }
                    } else disabled()
                }.pointerInput(this@Keys, enabled, boxes) {
                    if (!enabled) return@pointerInput
                    try {
                        awaitPointerEventScope {
                            while (true) {
                                val event = awaitPointerEvent()
                                var held = 0
                                for (point in event.changes) {
                                    if (point.pressed) {
                                        val relative = Offset(point.position.x / size.width * box.width,
                                            point.position.y / size.height * box.height)
                                        held = held or boxes.hit(box.topLeft + relative)
                                    }
                                    point.consume()
                                }
                                press(key, held)
                            }
                        }
                    } finally { update(key, 0) }
                })
        }
    }
}

@Composable
private fun TouchInput.TurboKey(key: Control, spec: ControlSpec, modifier: Modifier, enabled: Boolean,
                                haptics: Boolean) {
    val active = (if (key == Control.TurboA) turboA else turboB) > 0
    val current by rememberUpdatedState(active)
    val scope = rememberCoroutineScope()
    val view = LocalView.current
    fun change(down: Boolean) { turbo(key, if (down) spec.rate else 0) }
    ControlArt(key, active, modifier.clearAndSetSemantics {
        role = if (spec.toggle) Role.Switch else Role.Button
        contentDescription = key.label
        stateDescription = if (active) "On" else "Off"
        if (!enabled) disabled() else onClick {
            if (spec.toggle) change(!active)
            else scope.launch {
                change(true)
                try { delay(250) } finally { change(false) }
            }
            true
        }
    }.pointerInput(this, key, spec, enabled, haptics) {
        if (!enabled) return@pointerInput
        awaitEachGesture {
            awaitFirstDown().consume()
            if (haptics) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            if (!spec.toggle) change(true)
            try {
                val up = waitForUpOrCancellation()
                if (up != null) {
                    up.consume()
                    if (spec.toggle) change(!current)
                }
            } finally {
                if (!spec.toggle) change(false)
            }
        }
    })
}

@Composable
private fun ShortcutKey(key: Control, modifier: Modifier, enabled: Boolean, haptics: Boolean,
                        soundEnabled: Boolean, onShortcut: (Control) -> Unit) {
    val view = LocalView.current
    val source = remember { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    ControlArt(key, down, modifier.clip(CircleShape).alpha(if (enabled) 1f else .4f)
        .semantics { contentDescription = if (key == Control.Mute && !soundEnabled) "Unmute" else key.label }
        .clickable(source, indication = null, enabled = enabled, role = Role.Button) {
            if (haptics) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            onShortcut(key)
        }, soundEnabled = soundEnabled)
}
