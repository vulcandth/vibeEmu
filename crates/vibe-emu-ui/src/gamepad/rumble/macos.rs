//! gilrs uses IOKit for input. Apple's GameController framework has a
//! separate device list and exposes controller haptics on macOS 11+.
use super::{GamepadId, Gilrs, PULSE_MS};
use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
};

unsafe extern "C" {
    fn vibe_motor_open(name: *const c_char, only_pad: bool) -> *mut c_void;
    fn vibe_motor_play(handle: *mut c_void, strength: f32, seconds: f64);
    fn vibe_motor_stop(handle: *mut c_void);
    fn vibe_motor_close(handle: *mut c_void);
}

pub(super) struct Motor(NonNull<c_void>);

impl Motor {
    pub(super) fn open(gilrs: &mut Gilrs, id: GamepadId) -> Option<Self> {
        let gamepad = gilrs.connected_gamepad(id)?;
        let name = gamepad.os_name();
        let only_pad = gilrs.gamepads().count() == 1;
        // No common device ID. Two identical models cannot be matched safely.
        if !only_pad
            && gilrs
                .gamepads()
                .any(|(other, pad)| other != id && pad.os_name() == name)
        {
            return None;
        }
        let name = CString::new(name).ok()?;
        // SAFETY: The string lives through this synchronous call. A non-null
        // result transfers one retained object to this main-thread owner.
        NonNull::new(unsafe { vibe_motor_open(name.as_ptr(), only_pad) }).map(Self)
    }

    pub(super) fn play(&self, strength: u16) {
        let level = f32::from(strength) / f32::from(u16::MAX);
        // SAFETY: All calls borrow the live object on the input thread.
        unsafe { vibe_motor_play(self.0.as_ptr(), level, f64::from(PULSE_MS) / 1000.) }
    }

    pub(super) fn stop(&self) {
        // SAFETY: The handle is owned until Drop.
        unsafe { vibe_motor_stop(self.0.as_ptr()) }
    }
}

impl Drop for Motor {
    fn drop(&mut self) {
        // SAFETY: The owner is unique. This balances vibe_motor_open.
        unsafe { vibe_motor_close(self.0.as_ptr()) }
    }
}
