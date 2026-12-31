//! C layouts used at the libretro v1 boundary. Defined against the
//! [public ABI](https://github.com/libretro/RetroArch/blob/v1.22.2/libretro-common/include/libretro.h).
//! Header copyright (C) 2010-2024 The RetroArch team, MIT. See
//! THIRD_PARTY_LICENSES.md in this crate for the complete notice.
//! The core owns its memory. Callbacks and option strings come from the host.

use std::ffi::{c_char, c_void};

pub type Environment = unsafe extern "C" fn(u32, *mut c_void) -> bool;
pub type Poll = unsafe extern "C" fn();
pub type Input = unsafe extern "C" fn(u32, u32, u32, u32) -> i16;
pub type Video = unsafe extern "C" fn(*const c_void, u32, u32, usize);
pub type Sample = unsafe extern "C" fn(i16, i16);
pub type Batch = unsafe extern "C" fn(*const i16, usize) -> usize;

pub type SetRumble = unsafe extern "C" fn(u32, std::ffi::c_int, u16) -> bool;
#[repr(C)]
#[derive(Default)]
pub struct RumbleInterface {
    pub set_rumble_state: Option<SetRumble>,
}

pub const RUMBLE_STRONG: std::ffi::c_int = 0;
pub const GET_RUMBLE_INTERFACE: u32 = 23;
pub const SET_PIXEL_FORMAT: u32 = 10;
pub const SET_INPUT_DESCRIPTORS: u32 = 11;
pub const GET_VARIABLE: u32 = 15;
pub const SET_VARIABLES: u32 = 16;
const EXPERIMENTAL: u32 = 0x10000;
pub const SET_MEMORY_MAPS: u32 = 36 | EXPERIMENTAL;
pub const SET_SUPPORT_ACHIEVEMENTS: u32 = 42 | EXPERIMENTAL;
pub const XRGB8888: u32 = 1;
pub const JOYPAD: u32 = 1;
pub const ANALOG: u32 = 5;
pub const ANALOG_RIGHT: u32 = 1;

pub const SAVE: u32 = 0;
pub const RTC: u32 = 1;
pub const SYSTEM: u32 = 2;
pub const VIDEO: u32 = 3;

pub const CONST: u64 = 1;
pub const SYSTEM_RAM: u64 = 1 << 2;
pub const SAVE_RAM: u64 = 1 << 3;
pub const VIDEO_RAM: u64 = 1 << 4;

#[repr(C)]
pub struct Info {
    pub name: *const c_char,
    pub version: *const c_char,
    pub extensions: *const c_char,
    pub need_fullpath: bool,
    pub block_extract: bool,
}

#[repr(C)]
pub struct Game {
    pub path: *const c_char,
    pub data: *const c_void,
    pub size: usize,
    pub meta: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub max_width: u32,
    pub max_height: u32,
    pub aspect: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Timing {
    pub fps: f64,
    pub sample_rate: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Av {
    pub geometry: Geometry,
    pub timing: Timing,
}

#[repr(C)]
#[derive(Default)]
pub struct Variable {
    pub key: *const c_char,
    pub value: *const c_char,
}

#[repr(C)]
#[derive(Default)]
pub struct InputDescriptor {
    pub port: u32,
    pub device: u32,
    pub index: u32,
    pub id: u32,
    pub description: *const c_char,
}

#[repr(C)]
#[derive(Default)]
pub struct Descriptor {
    pub flags: u64,
    pub ptr: *mut c_void,
    pub offset: usize,
    pub start: usize,
    pub select: usize,
    pub disconnect: usize,
    pub len: usize,
    pub space: *const c_char,
}

#[repr(C)]
pub struct MemoryMap {
    pub descriptors: *const Descriptor,
    pub count: u32,
}
