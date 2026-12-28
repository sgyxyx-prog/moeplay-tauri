//! Native Windows multi-backend gamepad engine.
//!
//! Edge WebView2 on Windows has several well-documented gamepad failure modes:
//! 1. Drops `gamepadconnected` or returns zeroed inputs until WebView2 receives
//!    programmatic `ICoreWebView2Controller::MoveFocus`.
//! 2. XInput-only polling misses PlayStation DualSense / DualShock 4, Nintendo
//!    Switch Pro / Joy-Con, DirectInput pads, and virtual HID drivers (e.g.
//!    UU远程 `UUYCInput HID`).
//! 3. Background overlays / streaming toolbars (e.g. `GameViewer.exe`) can
//!    briefly steal `GetForegroundWindow()`, silencing strictly-PID-checked pads.
//!
//! Borrowing proven patterns from `PS5-GameLauncher` (XInputGetStateEx #100,
//! XInputGetCapabilitiesEx #108, WebView2 `MoveFocus`), `tauri-plugin-gamepad` /
//! `gilrs` (Windows.Gaming.Input WinRT), and `Playnite` / SDL2 (VID/PID button
//! profile normalization), this module polls three native Windows backends in
//! priority order with cross-backend deduplication:
//!   1. Win32 XInput (`XInputGetStateEx` #100 / `XInputGetState`) -> slots 100..103
//!   2. WinRT `Windows.Gaming.Input` (`Gamepad` -> 200+, `RawGameController` -> 300+)
//!   3. Win32 WinMM (`joyGetPosEx` + `joyGetDevCapsW`) -> 400+

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::State;

pub const WINDOWS_GAMEPAD_STATE_EVENT: &str = "windows-gamepad-state";
pub const WINDOWS_GAMEPAD_GUIDE_EVENT: &str = "windows-gamepad-guide";
/// Offset native slot indices away from Web Gamepad API slots (0..3)
/// so axis hysteresis and trigger baselines never collide across backends.
pub const NATIVE_XINPUT_INDEX_BASE: usize = 100;
pub const NATIVE_WGI_GAMEPAD_INDEX_BASE: usize = 200;
pub const NATIVE_WGI_RAW_INDEX_BASE: usize = 300;
pub const NATIVE_WINMM_INDEX_BASE: usize = 400;

const XINPUT_STICK_DEADZONE: i32 = 4096;
const XINPUT_TRIGGER_DEADZONE: u8 = 20;
const XINPUT_TRIGGER_PRESSED: u8 = 30;
const FLOAT_STICK_DEADZONE: f32 = 0.14;
const FLOAT_TRIGGER_DEADZONE: f32 = 0.08;
const FLOAT_TRIGGER_PRESSED: f32 = 0.12;

// Win32 XINPUT_GAMEPAD wButtons bitmasks (including Guide 0x0400 via XInputGetStateEx #100)
const XINPUT_GAMEPAD_DPAD_UP: u16 = 0x0001;
const XINPUT_GAMEPAD_DPAD_DOWN: u16 = 0x0002;
const XINPUT_GAMEPAD_DPAD_LEFT: u16 = 0x0004;
const XINPUT_GAMEPAD_DPAD_RIGHT: u16 = 0x0008;
const XINPUT_GAMEPAD_START: u16 = 0x0010;
const XINPUT_GAMEPAD_BACK: u16 = 0x0020;
const XINPUT_GAMEPAD_LEFT_THUMB: u16 = 0x0040;
const XINPUT_GAMEPAD_RIGHT_THUMB: u16 = 0x0080;
const XINPUT_GAMEPAD_LEFT_SHOULDER: u16 = 0x0100;
const XINPUT_GAMEPAD_RIGHT_SHOULDER: u16 = 0x0200;
const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;
const XINPUT_GAMEPAD_A: u16 = 0x1000;
const XINPUT_GAMEPAD_B: u16 = 0x2000;
const XINPUT_GAMEPAD_X: u16 = 0x4000;
const XINPUT_GAMEPAD_Y: u16 = 0x8000;

const VENDOR_MICROSOFT: u16 = 0x045E;
const VENDOR_SONY: u16 = 0x054C;
const VENDOR_NINTENDO: u16 = 0x057E;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeGamepadButton {
    pub pressed: bool,
    pub value: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeGamepadSnapshot {
    pub id: String,
    pub index: usize,
    pub connected: bool,
    pub mapping: &'static str,
    pub backend: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor_id: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_id: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_level: Option<&'static str>,
    pub buttons: Vec<NativeGamepadButton>,
    pub axes: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsGamepadGuideEvent {
    pub brought_to_front: bool,
    pub pad_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsGamepadFrame {
    pub available: bool,
    pub foreground: bool,
    pub allow_background_input: bool,
    pub backends: Vec<String>,
    pub pads: Vec<NativeGamepadSnapshot>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsGamepadOptions {
    pub allow_background_input: bool,
}

#[cfg(windows)]
type RumbleSender = Arc<Mutex<Option<std::sync::mpsc::Sender<(f32, u32)>>>>;

#[derive(Clone, Default)]
pub struct WindowsGamepadState {
    latest: Arc<Mutex<WindowsGamepadFrame>>,
    allow_background_input: Arc<AtomicBool>,
    #[cfg(windows)]
    rumble_tx: RumbleSender,
}

impl WindowsGamepadState {
    pub fn snapshot(&self) -> WindowsGamepadFrame {
        let mut frame = self
            .latest
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        frame.allow_background_input = self.allow_background_input();
        frame
    }

    pub fn allow_background_input(&self) -> bool {
        self.allow_background_input.load(Ordering::Relaxed)
    }

    pub fn set_allow_background_input(&self, enabled: bool) {
        self.allow_background_input
            .store(enabled, Ordering::Relaxed);
        if let Ok(mut guard) = self.latest.lock() {
            guard.allow_background_input = enabled;
        }
    }

    #[cfg(windows)]
    fn set_rumble_sender(&self, tx: std::sync::mpsc::Sender<(f32, u32)>) {
        if let Ok(mut guard) = self.rumble_tx.lock() {
            *guard = Some(tx);
        }
    }

    #[cfg(windows)]
    fn trigger_rumble(&self, strength: f32, duration_ms: u32) -> bool {
        let (clamped_strength, clamped_ms) = clamp_rumble_params(strength, duration_ms);
        if clamped_strength <= 0.0 || clamped_ms == 0 {
            return false;
        }
        if let Ok(guard) = self.rumble_tx.lock() {
            if let Some(tx) = guard.as_ref() {
                return tx.send((clamped_strength, clamped_ms)).is_ok();
            }
        }
        false
    }

    #[cfg(windows)]
    fn update(&self, frame: WindowsGamepadFrame) {
        if let Ok(mut guard) = self.latest.lock() {
            *guard = frame;
        }
    }
}

/// Clamp UI tactile rumble requests to safe strength and pulse duration bounds.
pub(crate) fn clamp_rumble_params(strength: f32, duration_ms: u32) -> (f32, u32) {
    if !strength.is_finite() || strength <= 0.0 || duration_ms == 0 {
        return (0.0, 0);
    }
    (strength.clamp(0.05, 1.0), duration_ms.clamp(12, 500))
}

/// Map Win32 `XINPUT_BATTERY_INFORMATION` (type, level) into a display label.
/// Type: 0=disconnected, 1=wired, 2=alkaline, 3=nimh, 0xFF=unknown.
/// Level: 0=empty, 1=low, 2=medium, 3=full.
pub(crate) fn map_xinput_battery(battery_type: u8, battery_level: u8) -> Option<&'static str> {
    match battery_type {
        1 => Some("wired"),
        2 | 3 => match battery_level {
            0 => Some("empty"),
            1 => Some("low"),
            2 => Some("medium"),
            3 => Some("full"),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct XInputBatteryInformation {
    battery_type: u8,
    battery_level: u8,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct XInputGamepad {
    pub w_buttons: u16,
    pub b_left_trigger: u8,
    pub b_right_trigger: u8,
    pub s_thumb_lx: i16,
    pub s_thumb_ly: i16,
    pub s_thumb_rx: i16,
    pub s_thumb_ry: i16,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct XInputState {
    dw_packet_number: u32,
    gamepad: XInputGamepad,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct XInputVibration {
    w_left_motor_speed: u16,
    w_right_motor_speed: u16,
}

/// Undocumented XInputGetCapabilitiesEx (ordinal #108): exposes real USB VID/PID.
#[cfg(windows)]
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct XInputCapabilitiesEx {
    dev_type: u8,
    sub_type: u8,
    flags: u16,
    gamepad: XInputGamepad,
    vibration: XInputVibration,
    vendor_id: u16,
    product_id: u16,
    product_version: u16,
    unknown1: u16,
    unknown2: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HatDirection {
    Center,
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
}

impl HatDirection {
    pub(crate) fn from_wgi_switch(pos: i32) -> Self {
        match pos {
            1 => Self::Up,
            2 => Self::UpRight,
            3 => Self::Right,
            4 => Self::DownRight,
            5 => Self::Down,
            6 => Self::DownLeft,
            7 => Self::Left,
            8 => Self::UpLeft,
            _ => Self::Center,
        }
    }

    /// WinMM `dwPOV` is in hundredths of a degree (`0..35900`); `65535` (or >= 36000) is centered.
    pub(crate) fn from_winmm_pov(pov: u32) -> Self {
        if pov >= 36_000 {
            return Self::Center;
        }
        match ((pov + 2250) / 4500) % 8 {
            0 => Self::Up,
            1 => Self::UpRight,
            2 => Self::Right,
            3 => Self::DownRight,
            4 => Self::Down,
            5 => Self::DownLeft,
            6 => Self::Left,
            7 => Self::UpLeft,
            _ => Self::Center,
        }
    }

    pub(crate) fn dpad(self) -> (bool, bool, bool, bool) {
        let up = matches!(self, Self::Up | Self::UpRight | Self::UpLeft);
        let down = matches!(self, Self::Down | Self::DownRight | Self::DownLeft);
        let left = matches!(self, Self::Left | Self::UpLeft | Self::DownLeft);
        let right = matches!(self, Self::Right | Self::UpRight | Self::DownRight);
        (up, down, left, right)
    }
}

fn btn(pressed: bool) -> NativeGamepadButton {
    NativeGamepadButton {
        pressed,
        value: if pressed { 1.0 } else { 0.0 },
    }
}

fn digital_button(buttons: u16, mask: u16) -> NativeGamepadButton {
    btn((buttons & mask) != 0)
}

fn normalize_trigger(raw: u8) -> NativeGamepadButton {
    if raw < XINPUT_TRIGGER_DEADZONE {
        return NativeGamepadButton {
            pressed: false,
            value: 0.0,
        };
    }
    let value = ((raw as f32 / 255.0) * 100.0).round() / 100.0;
    NativeGamepadButton {
        pressed: raw >= XINPUT_TRIGGER_PRESSED,
        value: value.clamp(0.0, 1.0),
    }
}

fn normalize_float_trigger(raw: f64) -> NativeGamepadButton {
    let clamped = (raw as f32).clamp(0.0, 1.0);
    if !clamped.is_finite() || clamped < FLOAT_TRIGGER_DEADZONE {
        return NativeGamepadButton {
            pressed: false,
            value: 0.0,
        };
    }
    let value = (clamped * 100.0).round() / 100.0;
    NativeGamepadButton {
        pressed: clamped >= FLOAT_TRIGGER_PRESSED,
        value: value.clamp(0.0, 1.0),
    }
}

fn normalize_thumb(raw: i16, invert: bool) -> f32 {
    let raw_i32 = raw as i32;
    if raw_i32.abs() < XINPUT_STICK_DEADZONE {
        return 0.0;
    }
    let scaled = if raw_i32 < 0 {
        (raw_i32 as f32 / 32768.0).clamp(-1.0, 0.0)
    } else {
        (raw_i32 as f32 / 32767.0).clamp(0.0, 1.0)
    };
    let oriented = if invert { -scaled } else { scaled };
    quantize_axis(oriented)
}

fn normalize_float_axis(raw: f64, invert: bool) -> f32 {
    if !raw.is_finite() {
        return 0.0;
    }
    let mut v = (raw as f32).clamp(-1.0, 1.0);
    if v.abs() < FLOAT_STICK_DEADZONE {
        return 0.0;
    }
    if invert {
        v = -v;
    }
    quantize_axis(v)
}

/// Normalize an unsigned `[0.0, 1.0]` raw HID axis into `[-1.0, 1.0]`.
fn normalize_unit_axis(raw: f64) -> f32 {
    if !raw.is_finite() {
        return 0.0;
    }
    normalize_float_axis((raw * 2.0) - 1.0, false)
}

fn normalize_winmm_axis(value: u32, min: u32, max: u32) -> f32 {
    if max <= min {
        return 0.0;
    }
    let span = (max - min) as f64;
    let clamped = value.clamp(min, max) as f64;
    let unit = (clamped - min as f64) / span;
    normalize_unit_axis(unit)
}

fn quantize_axis(oriented: f32) -> f32 {
    let quantized = (oriented * 100.0).round() / 100.0;
    if quantized == 0.0 {
        0.0
    } else {
        quantized.clamp(-1.0, 1.0)
    }
}

fn neutral_buttons() -> Vec<NativeGamepadButton> {
    vec![
        NativeGamepadButton {
            pressed: false,
            value: 0.0,
        };
        17
    ]
}

fn format_xinput_id(slot: u32, vid_pid: Option<(u16, u16)>) -> String {
    match vid_pid {
        Some((vid, pid)) if vid != 0 || pid != 0 => format!(
            "Xbox 360 Controller (XInput Slot {} Vendor: {:04x} Product: {:04x})",
            slot + 1,
            vid,
            pid
        ),
        _ => format!("Xbox 360 Controller (XInput Slot {})", slot + 1),
    }
}

fn format_hid_id(base: &str, backend: &str, vid: u16, pid: u16) -> String {
    let trimmed = base.trim();
    let label = if !trimmed.is_empty() {
        trimmed.to_string()
    } else if vid == VENDOR_SONY {
        "PlayStation Wireless Controller".to_string()
    } else if vid == VENDOR_NINTENDO {
        "Nintendo Switch Controller".to_string()
    } else if vid == VENDOR_MICROSOFT {
        "Xbox Controller".to_string()
    } else {
        "HID Game Controller".to_string()
    };
    if vid != 0 || pid != 0 {
        format!("{label} ({backend} Vendor: {vid:04x} Product: {pid:04x})")
    } else {
        format!("{label} ({backend})")
    }
}

/// Convert a Win32 `XINPUT_GAMEPAD` payload into a W3C Standard Gamepad snapshot.
/// When `active` is false, buttons and axes are forced neutral so connection
/// badges remain accurate while zero inputs bleed into a backgrounded app.
#[cfg(test)]
pub(crate) fn xinput_to_snapshot(
    slot: u32,
    raw: &XInputGamepad,
    active: bool,
) -> NativeGamepadSnapshot {
    xinput_to_snapshot_with_ids(slot, raw, active, None)
}

pub(crate) fn xinput_to_snapshot_with_ids(
    slot: u32,
    raw: &XInputGamepad,
    active: bool,
    vid_pid: Option<(u16, u16)>,
) -> NativeGamepadSnapshot {
    let effective = if active {
        *raw
    } else {
        XInputGamepad::default()
    };
    let b = effective.w_buttons;
    let (vendor_id, product_id) = match vid_pid {
        Some((v, p)) if v != 0 || p != 0 => (Some(v), Some(p)),
        _ => (None, None),
    };
    NativeGamepadSnapshot {
        id: format_xinput_id(slot, vid_pid),
        index: NATIVE_XINPUT_INDEX_BASE + slot as usize,
        connected: true,
        mapping: "standard",
        backend: "xinput",
        vendor_id,
        product_id,
        battery_level: None,
        buttons: vec![
            digital_button(b, XINPUT_GAMEPAD_A),              // 0: A
            digital_button(b, XINPUT_GAMEPAD_B),              // 1: B
            digital_button(b, XINPUT_GAMEPAD_X),              // 2: X
            digital_button(b, XINPUT_GAMEPAD_Y),              // 3: Y
            digital_button(b, XINPUT_GAMEPAD_LEFT_SHOULDER),  // 4: LB
            digital_button(b, XINPUT_GAMEPAD_RIGHT_SHOULDER), // 5: RB
            normalize_trigger(effective.b_left_trigger),      // 6: LT
            normalize_trigger(effective.b_right_trigger),     // 7: RT
            digital_button(b, XINPUT_GAMEPAD_BACK),           // 8: VIEW / BACK
            digital_button(b, XINPUT_GAMEPAD_START),          // 9: START
            digital_button(b, XINPUT_GAMEPAD_LEFT_THUMB),     // 10: L3
            digital_button(b, XINPUT_GAMEPAD_RIGHT_THUMB),    // 11: R3
            digital_button(b, XINPUT_GAMEPAD_DPAD_UP),        // 12: DPAD UP
            digital_button(b, XINPUT_GAMEPAD_DPAD_DOWN),      // 13: DPAD DOWN
            digital_button(b, XINPUT_GAMEPAD_DPAD_LEFT),      // 14: DPAD LEFT
            digital_button(b, XINPUT_GAMEPAD_DPAD_RIGHT),     // 15: DPAD RIGHT
            digital_button(b, XINPUT_GAMEPAD_GUIDE),          // 16: GUIDE / HOME
        ],
        axes: [
            normalize_thumb(effective.s_thumb_lx, false),
            normalize_thumb(effective.s_thumb_ly, true),
            normalize_thumb(effective.s_thumb_rx, false),
            normalize_thumb(effective.s_thumb_ry, true),
        ],
    }
}

/// Convert a WinRT `Windows.Gaming.Input.GamepadReading` bitmask & analogs into a
/// W3C Standard Gamepad snapshot.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wgi_gamepad_to_snapshot(
    slot: usize,
    display_name: &str,
    vid: u16,
    pid: u16,
    buttons_bits: u32,
    lt: f64,
    rt: f64,
    lx: f64,
    ly: f64,
    rx: f64,
    ry: f64,
    active: bool,
) -> NativeGamepadSnapshot {
    let vendor_id = (vid != 0 || pid != 0).then_some(vid);
    let product_id = (vid != 0 || pid != 0).then_some(pid);
    if !active {
        return NativeGamepadSnapshot {
            id: format_hid_id(display_name, "WGI", vid, pid),
            index: NATIVE_WGI_GAMEPAD_INDEX_BASE + slot,
            connected: true,
            mapping: "standard",
            backend: "wgi-gamepad",
            vendor_id,
            product_id,
            battery_level: None,
            buttons: neutral_buttons(),
            axes: [0.0, 0.0, 0.0, 0.0],
        };
    }

    // Windows.Gaming.Input.GamepadButtons bit flags:
    // Menu=1, View=2, A=4, B=8, X=16, Y=32, DPadUp=64, DPadDown=128,
    // DPadLeft=256, DPadRight=512, LeftShoulder=1024, RightShoulder=2048,
    // LeftThumbstick=4096, RightThumbstick=8192
    let has = |bit: u32| (buttons_bits & bit) != 0;
    NativeGamepadSnapshot {
        id: format_hid_id(display_name, "WGI", vid, pid),
        index: NATIVE_WGI_GAMEPAD_INDEX_BASE + slot,
        connected: true,
        mapping: "standard",
        backend: "wgi-gamepad",
        vendor_id,
        product_id,
        battery_level: None,
        buttons: vec![
            btn(has(4)),                 // 0: A
            btn(has(8)),                 // 1: B
            btn(has(16)),                // 2: X
            btn(has(32)),                // 3: Y
            btn(has(1024)),              // 4: LB
            btn(has(2048)),              // 5: RB
            normalize_float_trigger(lt), // 6: LT
            normalize_float_trigger(rt), // 7: RT
            btn(has(2)),                 // 8: View
            btn(has(1)),                 // 9: Menu / Start
            btn(has(4096)),              // 10: L3
            btn(has(8192)),              // 11: R3
            btn(has(64)),                // 12: DPadUp
            btn(has(128)),               // 13: DPadDown
            btn(has(256)),               // 14: DPadLeft
            btn(has(512)),               // 15: DPadRight
            btn(false),                  // 16: Guide
        ],
        axes: [
            normalize_float_axis(lx, false),
            normalize_float_axis(ly, true), // WGI +Y is UP -> W3C -1.0
            normalize_float_axis(rx, false),
            normalize_float_axis(ry, true),
        ],
    }
}

/// Convert a WinRT `Windows.Gaming.Input.RawGameController` reading (DualSense,
/// DualShock 4, Switch Pro, Joy-Con, UUYCInput Virtual HID, DirectInput HID)
/// into a normalized W3C Standard Gamepad snapshot using VID/PID profiles.
#[allow(clippy::too_many_arguments)]
pub(crate) fn raw_hid_to_snapshot(
    slot: usize,
    display_name: &str,
    backend: &'static str,
    index_base: usize,
    vid: u16,
    pid: u16,
    raw_buttons: &[bool],
    hat: HatDirection,
    raw_axes: &[f64],
    active: bool,
) -> NativeGamepadSnapshot {
    let vendor_id = (vid != 0 || pid != 0).then_some(vid);
    let product_id = (vid != 0 || pid != 0).then_some(pid);
    let id = format_hid_id(display_name, backend, vid, pid);
    if !active {
        return NativeGamepadSnapshot {
            id,
            index: index_base + slot,
            connected: true,
            mapping: "standard",
            backend,
            vendor_id,
            product_id,
            battery_level: None,
            buttons: neutral_buttons(),
            axes: [0.0, 0.0, 0.0, 0.0],
        };
    }

    let get_btn = |idx: usize| raw_buttons.get(idx).copied().unwrap_or(false);
    let get_axis = |idx: usize| {
        raw_axes
            .get(idx)
            .copied()
            .map(normalize_unit_axis)
            .unwrap_or(0.0)
    };
    let (mut dpad_up, mut dpad_down, mut dpad_left, mut dpad_right) = hat.dpad();

    let (south, east, west, north, lb, rb, lt, rt, view, start, l3, r3, guide, axes) =
        if vid == VENDOR_SONY {
            // Sony DualShock 4 / DualSense Windows HID standard report layout:
            // Buttons: 0=Square(West), 1=Cross(South), 2=Circle(East), 3=Triangle(North),
            // 4=L1, 5=R1, 6=L2, 7=R2, 8=Share/Create, 9=Options, 10=L3, 11=R3, 12=PS.
            // Axes: 0=LX, 1=LY, 2=RX, 3=L2(or RY if <6 axes), 4=R2, 5=RY.
            let ry_idx = if raw_axes.len() >= 6 { 5 } else { 3 };
            let lt_btn = if raw_buttons.len() > 6 && get_btn(6) {
                btn(true)
            } else if raw_axes.len() >= 6 {
                normalize_float_trigger(raw_axes[3])
            } else {
                btn(false)
            };
            let rt_btn = if raw_buttons.len() > 7 && get_btn(7) {
                btn(true)
            } else if raw_axes.len() >= 6 {
                normalize_float_trigger(raw_axes[4])
            } else {
                btn(false)
            };
            (
                btn(get_btn(1)),
                btn(get_btn(2)),
                btn(get_btn(0)),
                btn(get_btn(3)),
                btn(get_btn(4)),
                btn(get_btn(5)),
                lt_btn,
                rt_btn,
                btn(get_btn(8)),
                btn(get_btn(9)),
                btn(get_btn(10)),
                btn(get_btn(11)),
                btn(get_btn(12)),
                [get_axis(0), get_axis(1), get_axis(2), get_axis(ry_idx)],
            )
        } else if vid == VENDOR_NINTENDO {
            // Nintendo Switch Pro / Joy-Con Windows HID layout:
            // 0=B(South), 1=A(East), 2=Y(West), 3=X(North),
            // 4=L, 5=R, 6=ZL, 7=ZR, 8=Minus, 9=Plus, 10=L3, 11=R3, 12=Home.
            // Note: MoeGame's `gamepadLayout.ts` detects `057e`/`Nintendo` in `id`
            // and swaps 0<->1 & 2<->3 automatically so Nintendo A (East) confirms.
            let rx_idx = if raw_axes.len() >= 4 { 2 } else { 0 };
            let ry_idx = if raw_axes.len() >= 4 { 3 } else { 1 };
            (
                btn(get_btn(0)),
                btn(get_btn(1)),
                btn(get_btn(2)),
                btn(get_btn(3)),
                btn(get_btn(4)),
                btn(get_btn(5)),
                btn(get_btn(6)),
                btn(get_btn(7)),
                btn(get_btn(8)),
                btn(get_btn(9)),
                btn(get_btn(10)),
                btn(get_btn(11)),
                btn(get_btn(12)),
                [
                    get_axis(0),
                    get_axis(1),
                    if raw_axes.len() >= 4 {
                        get_axis(rx_idx)
                    } else {
                        0.0
                    },
                    if raw_axes.len() >= 4 {
                        get_axis(ry_idx)
                    } else {
                        0.0
                    },
                ],
            )
        } else {
            // Generic DirectInput / HID / Virtual HID (UUYCInput, Flydigi, 8BitDo, Betop, GameSir):
            // Most Windows HID gamepads expose 0=A, 1=B, 2=X, 3=Y, 4=LB, 5=RB,
            // 6=View/Back (or LT if >=12 buttons), 7=Start (or RT if >=12 buttons).
            let has_trigger_buttons = raw_buttons.len() >= 12;
            let (lt_btn, rt_btn, view_btn, start_btn, l3_btn, r3_btn) = if has_trigger_buttons {
                (
                    btn(get_btn(6)),
                    btn(get_btn(7)),
                    btn(get_btn(8)),
                    btn(get_btn(9)),
                    btn(get_btn(10)),
                    btn(get_btn(11)),
                )
            } else {
                (
                    btn(false),
                    btn(false),
                    btn(get_btn(6)),
                    btn(get_btn(7)),
                    btn(get_btn(8)),
                    btn(get_btn(9)),
                )
            };
            // Some HID pads report D-Pad on digital buttons 12..15 instead of a HAT switch.
            if raw_buttons.len() >= 16 {
                dpad_up |= get_btn(12);
                dpad_down |= get_btn(13);
                dpad_left |= get_btn(14);
                dpad_right |= get_btn(15);
            }
            (
                btn(get_btn(0)),
                btn(get_btn(1)),
                btn(get_btn(2)),
                btn(get_btn(3)),
                btn(get_btn(4)),
                btn(get_btn(5)),
                lt_btn,
                rt_btn,
                view_btn,
                start_btn,
                l3_btn,
                r3_btn,
                btn(get_btn(16)),
                [get_axis(0), get_axis(1), get_axis(2), get_axis(3)],
            )
        };

    NativeGamepadSnapshot {
        id,
        index: index_base + slot,
        connected: true,
        mapping: "standard",
        backend,
        vendor_id,
        product_id,
        battery_level: None,
        buttons: vec![
            south,
            east,
            west,
            north,
            lb,
            rb,
            lt,
            rt,
            view,
            start,
            l3,
            r3,
            btn(dpad_up),
            btn(dpad_down),
            btn(dpad_left),
            btn(dpad_right),
            guide,
        ],
        axes,
    }
}

/// Returns true if any button or stick is actively engaged on a snapshot.
pub(crate) fn snapshot_has_activity(pad: &NativeGamepadSnapshot) -> bool {
    pad.buttons.iter().any(|b| b.pressed || b.value >= 0.5)
        || pad.axes.iter().any(|a| a.abs() >= 0.45)
}

/// Decide whether native gamepad readings should be forwarded to the UI.
/// - Foreground window always forwards.
/// - When `allow_background_input` is explicitly enabled (streaming/overlay compat),
///   forward while main window is visible & not minimized AND no tracked game is running.
pub(crate) fn should_forward_input(
    is_foreground: bool,
    allow_background_input: bool,
    window_visible_not_minimized: bool,
    running_games_count: usize,
) -> bool {
    if is_foreground {
        return true;
    }
    allow_background_input && window_visible_not_minimized && running_games_count == 0
}

#[tauri::command]
pub fn windows_gamepad_state(state: State<'_, WindowsGamepadState>) -> WindowsGamepadFrame {
    state.snapshot()
}

#[tauri::command]
pub fn windows_gamepad_set_options(
    state: State<'_, WindowsGamepadState>,
    options: WindowsGamepadOptions,
) -> WindowsGamepadFrame {
    state.set_allow_background_input(options.allow_background_input);
    tracing::info!(
        allow_background_input = options.allow_background_input,
        "Updated native Windows gamepad options"
    );
    state.snapshot()
}

#[tauri::command]
pub fn windows_gamepad_rumble(
    state: State<'_, WindowsGamepadState>,
    strength: f32,
    duration_ms: u32,
) -> bool {
    #[cfg(windows)]
    {
        state.trigger_rumble(strength, duration_ms)
    }
    #[cfg(not(windows))]
    {
        let _ = (state, strength, duration_ms);
        false
    }
}

/// Restoring or launching a fullscreen Win32/Tauri window does not always give
/// keyboard/gamepad focus to its hosted WebView2 page (borrowed from PS5-GameLauncher).
#[cfg(windows)]
pub fn focus_webview_page(win: &tauri::WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;

    let _ = win.with_webview(|platform| unsafe {
        let _ = platform
            .controller()
            .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    });
}

#[cfg(windows)]
pub fn focus_webview_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("main") {
        focus_webview_page(&win);
    }
}

#[cfg(not(windows))]
pub fn start_gamepad_poller(_app: tauri::AppHandle) {}

#[cfg(windows)]
pub fn start_gamepad_poller(app: tauri::AppHandle) {
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::time::Duration;
    use tauri::{Emitter, Manager};
    use windows::Foundation::EventHandler;
    use windows::Gaming::Input::{Gamepad, RawGameController};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Media::Multimedia::{
        joyGetDevCapsW, joyGetNumDevs, joyGetPosEx, JOYCAPSW, JOYINFOEX, JOY_RETURNBUTTONS,
        JOY_RETURNPOV, JOY_RETURNR, JOY_RETURNX, JOY_RETURNY, JOY_RETURNZ,
    };
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GetWindowThreadProcessId, IsChild, IsIconic,
        IsWindowVisible, GA_ROOT, GA_ROOTOWNER,
    };

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
    type XInputGetCapabilitiesExFn =
        unsafe extern "system" fn(u32, u32, u32, *mut XInputCapabilitiesEx) -> u32;
    type XInputSetStateFn = unsafe extern "system" fn(u32, *const XInputVibration) -> u32;
    type XInputGetBatteryInformationFn =
        unsafe extern "system" fn(u32, u8, *mut XInputBatteryInformation) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    struct XInputDriver {
        get_state: XInputGetStateFn,
        get_caps_ex: Option<XInputGetCapabilitiesExFn>,
        set_state: Option<XInputSetStateFn>,
        get_battery: Option<XInputGetBatteryInformationFn>,
        has_guide: bool,
        dll: &'static str,
    }

    fn load_xinput_driver() -> Option<XInputDriver> {
        const DLLS: &[&str] = &["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"];
        for dll in DLLS {
            let wide: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module.is_null() {
                continue;
            }
            // Prefer XInputGetStateEx (ordinal #100) so Guide button (0x0400) works too.
            let ex_proc = unsafe { GetProcAddress(module, 100usize as *const u8) };
            let (proc, has_guide) = if !ex_proc.is_null() {
                (ex_proc, true)
            } else {
                let std_proc =
                    unsafe { GetProcAddress(module, c"XInputGetState".as_ptr().cast::<u8>()) };
                (std_proc, false)
            };
            if proc.is_null() {
                continue;
            }
            let caps_proc = unsafe { GetProcAddress(module, 108usize as *const u8) };
            let get_caps_ex = if !caps_proc.is_null() {
                Some(unsafe {
                    std::mem::transmute::<*const c_void, XInputGetCapabilitiesExFn>(caps_proc)
                })
            } else {
                None
            };
            let set_proc =
                unsafe { GetProcAddress(module, c"XInputSetState".as_ptr().cast::<u8>()) };
            let set_state = if !set_proc.is_null() {
                Some(unsafe { std::mem::transmute::<*const c_void, XInputSetStateFn>(set_proc) })
            } else {
                None
            };
            let bat_proc = unsafe {
                GetProcAddress(module, c"XInputGetBatteryInformation".as_ptr().cast::<u8>())
            };
            let get_battery = if !bat_proc.is_null() {
                Some(unsafe {
                    std::mem::transmute::<*const c_void, XInputGetBatteryInformationFn>(bat_proc)
                })
            } else {
                None
            };
            let get_state: XInputGetStateFn = unsafe { std::mem::transmute(proc) };
            return Some(XInputDriver {
                get_state,
                get_caps_ex,
                set_state,
                get_battery,
                has_guide,
                dll,
            });
        }
        None
    }

    fn probe_window_state(app: &tauri::AppHandle) -> (bool, bool) {
        let mut tauri_focused = false;
        let mut visible_not_minimized = false;
        let mut main_hwnd: Option<HWND> = None;

        if let Some(win) = app.get_webview_window("main") {
            tauri_focused = win.is_focused().unwrap_or(false);
            if let Ok(raw_hwnd) = win.hwnd() {
                let hwnd = HWND(raw_hwnd.0);
                main_hwnd = Some(hwnd);
                unsafe {
                    visible_not_minimized =
                        IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool();
                }
            }
        }

        let current_pid = std::process::id();
        let win32_foreground = unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() || IsIconic(fg).as_bool() {
                false
            } else {
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(fg, Some(&mut pid));
                if pid == current_pid {
                    true
                } else {
                    let owner = GetAncestor(fg, GA_ROOTOWNER);
                    let mut owner_pid: u32 = 0;
                    if !owner.0.is_null() {
                        GetWindowThreadProcessId(owner, Some(&mut owner_pid));
                    }
                    if owner_pid == current_pid {
                        true
                    } else if let Some(main) = main_hwnd {
                        let root = GetAncestor(fg, GA_ROOT);
                        root == main || IsChild(main, fg).as_bool()
                    } else {
                        false
                    }
                }
            }
        };

        let is_foreground = (tauri_focused && visible_not_minimized) || win32_foreground;
        (is_foreground, visible_not_minimized)
    }

    fn init_wgi_events() -> bool {
        let added_gp = Gamepad::GamepadAdded(&EventHandler::new(|_, _| Ok(())));
        let added_raw =
            RawGameController::RawGameControllerAdded(&EventHandler::new(|_, _| Ok(())));
        // Touch the static collections once to trigger async WinRT device discovery.
        let _ = Gamepad::Gamepads();
        let _ = RawGameController::RawGameControllers();
        added_gp.is_ok() || added_raw.is_ok()
    }

    std::thread::Builder::new()
        .name("moeplay-gamepad".to_string())
        .spawn(move || {
            // Initialize WinRT MTA for Windows.Gaming.Input on this dedicated poller thread.
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };

            let xinput = load_xinput_driver();
            let wgi_ok = init_wgi_events();
            let winmm_devs = unsafe { joyGetNumDevs() };
            let winmm_ok = winmm_devs > 0;

            let mut backends = Vec::new();
            if let Some(ref drv) = xinput {
                backends.push(if drv.has_guide {
                    "xinput-ex".to_string()
                } else {
                    "xinput".to_string()
                });
            }
            if wgi_ok {
                backends.push("wgi".to_string());
            }
            if winmm_ok {
                backends.push("winmm".to_string());
            }

            tracing::info!(
                xinput_dll = xinput.as_ref().map(|d| d.dll).unwrap_or("none"),
                xinput_guide = xinput.as_ref().map(|d| d.has_guide).unwrap_or(false),
                wgi_ok,
                winmm_devs,
                "Native Windows multi-backend gamepad engine initialized"
            );

            let state = app.state::<WindowsGamepadState>().inner().clone();
            if let Some(set_state_fn) = xinput.as_ref().and_then(|d| d.set_state) {
                let (tx, rx) = std::sync::mpsc::channel::<(f32, u32)>();
                state.set_rumble_sender(tx);
                let _ = std::thread::Builder::new()
                    .name("moeplay-gamepad-rumble".to_string())
                    .spawn(move || {
                        let mut active_until: Option<std::time::Instant> = None;
                        loop {
                            let recv = if let Some(deadline) = active_until {
                                let remaining =
                                    deadline.saturating_duration_since(std::time::Instant::now());
                                if remaining.is_zero() {
                                    let zero = XInputVibration::default();
                                    for slot in 0..4u32 {
                                        unsafe {
                                            let _ = set_state_fn(slot, &zero);
                                        }
                                    }
                                    active_until = None;
                                    continue;
                                }
                                rx.recv_timeout(remaining)
                            } else {
                                rx.recv()
                                    .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected)
                            };
                            match recv {
                                Ok((strength, ms)) => {
                                    let strong = (strength * 0.42 * 65535.0) as u16;
                                    let weak = (strength * 65535.0) as u16;
                                    let vib = XInputVibration {
                                        w_left_motor_speed: strong,
                                        w_right_motor_speed: weak,
                                    };
                                    for slot in 0..4u32 {
                                        unsafe {
                                            let _ = set_state_fn(slot, &vib);
                                        }
                                    }
                                    active_until = Some(
                                        std::time::Instant::now()
                                            + Duration::from_millis(u64::from(ms)),
                                    );
                                }
                                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                                    let zero = XInputVibration::default();
                                    for slot in 0..4u32 {
                                        unsafe {
                                            let _ = set_state_fn(slot, &zero);
                                        }
                                    }
                                    active_until = None;
                                }
                                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                            }
                        }
                    });
            }

            let process_monitor = app
                .state::<crate::process_monitor::ProcessMonitor>()
                .inner();
            let mut last_emitted: Option<WindowsGamepadFrame> = None;
            let mut last_foreground: Option<bool> = None;
            let mut known_pad_ids: HashSet<String> = HashSet::new();
            let mut logged_activity_ids: HashSet<String> = HashSet::new();
            let mut xinput_vid_cache: HashMap<u32, (u16, u16)> = HashMap::new();
            let mut xinput_battery_cache: HashMap<u32, (std::time::Instant, Option<&'static str>)> =
                HashMap::new();
            let mut prev_guide_pressed = false;
            let mut last_guide_emit: Option<std::time::Instant> = None;

            loop {
                let (is_foreground, visible_not_minimized) = probe_window_state(&app);
                let allow_bg = state.allow_background_input();
                let running_games = process_monitor.running_count();
                let active_input = should_forward_input(
                    is_foreground,
                    allow_bg,
                    visible_not_minimized,
                    running_games,
                );

                if last_foreground != Some(active_input) {
                    tracing::info!(
                        is_foreground,
                        allow_bg,
                        visible_not_minimized,
                        running_games,
                        active_input,
                        "Native gamepad input routing state changed"
                    );
                    last_foreground = Some(active_input);
                }

                let mut pads: Vec<NativeGamepadSnapshot> = Vec::new();
                let mut xinput_vid_pids: HashSet<(u16, u16)> = HashSet::new();
                let mut xinput_count: usize = 0;
                let mut guide_trigger_pad: Option<String> = None;

                // 1. Win32 XInput (Xbox 360/One/Series, ViGEmBus, Moonlight, UU远程 XInput)
                if let Some(ref drv) = xinput {
                    for slot in 0..4u32 {
                        let mut raw = XInputState::default();
                        let status = unsafe { (drv.get_state)(slot, &mut raw) };
                        if status == 0 {
                            xinput_count += 1;
                            let vid_pid = xinput_vid_cache.get(&slot).copied().or_else(|| {
                                drv.get_caps_ex.and_then(|caps_fn| {
                                    let mut caps = XInputCapabilitiesEx::default();
                                    let rc = unsafe { caps_fn(1, slot, 0, &mut caps) };
                                    if rc == 0 && (caps.vendor_id != 0 || caps.product_id != 0) {
                                        let pair = (caps.vendor_id, caps.product_id);
                                        xinput_vid_cache.insert(slot, pair);
                                        Some(pair)
                                    } else {
                                        None
                                    }
                                })
                            });
                            if let Some(pair) = vid_pid {
                                xinput_vid_pids.insert(pair);
                            }
                            let now = std::time::Instant::now();
                            let battery_level = match xinput_battery_cache.get(&slot) {
                                Some((ts, cached)) if now.duration_since(*ts).as_secs() < 10 => {
                                    *cached
                                }
                                _ => {
                                    let fresh = drv.get_battery.and_then(|bat_fn| {
                                        let mut info = XInputBatteryInformation::default();
                                        let rc = unsafe { bat_fn(slot, 0, &mut info) };
                                        if rc == 0 {
                                            map_xinput_battery(
                                                info.battery_type,
                                                info.battery_level,
                                            )
                                        } else {
                                            None
                                        }
                                    });
                                    xinput_battery_cache.insert(slot, (now, fresh));
                                    fresh
                                }
                            };
                            let mut snap = xinput_to_snapshot_with_ids(
                                slot,
                                &raw.gamepad,
                                active_input,
                                vid_pid,
                            );
                            snap.battery_level = battery_level;
                            if (raw.gamepad.w_buttons & XINPUT_GAMEPAD_GUIDE) != 0
                                && guide_trigger_pad.is_none()
                            {
                                guide_trigger_pad = Some(snap.id.clone());
                            }
                            pads.push(snap);
                        } else {
                            xinput_vid_cache.remove(&slot);
                            xinput_battery_cache.remove(&slot);
                        }
                    }
                }

                // Track VID/PIDs already covered by XInput or WGI so WinMM doesn't duplicate them.
                let mut covered_vid_pids: HashSet<(u16, u16)> = xinput_vid_pids.clone();
                let mut wgi_gamepad_total: usize = 0;

                // 2. WinRT Windows.Gaming.Input.Gamepad & RawGameController
                if wgi_ok {
                    if let Ok(raw_list) = RawGameController::RawGameControllers() {
                        let count = raw_list.Size().unwrap_or(0);
                        let mut skipped_xinput_budget = xinput_count;
                        for idx in 0..count {
                            let Ok(raw) = raw_list.GetAt(idx) else {
                                continue;
                            };
                            let vid = raw.HardwareVendorId().unwrap_or(0);
                            let pid = raw.HardwareProductId().unwrap_or(0);
                            let name = raw.DisplayName().map(|s| s.to_string()).unwrap_or_default();

                            // If XInput already reported this exact VID:PID, skip WGI duplicate.
                            if (vid != 0 || pid != 0) && xinput_vid_pids.contains(&(vid, pid)) {
                                skipped_xinput_budget = skipped_xinput_budget.saturating_sub(1);
                                continue;
                            }

                            if let Ok(gp) = Gamepad::FromGameController(&raw) {
                                // When XInputGetCapabilitiesEx couldn't report VID/PID (e.g.
                                // xinput9_1_0.dll or virtual XInput drivers), skip matching
                                // Microsoft/Xbox WGI Gamepads up to xinput_count to avoid doubles.
                                let looks_like_xinput = vid == VENDOR_MICROSOFT
                                    || name.to_ascii_lowercase().contains("xbox")
                                    || name.to_ascii_lowercase().contains("xinput");
                                if xinput_vid_pids.is_empty()
                                    && skipped_xinput_budget > 0
                                    && looks_like_xinput
                                {
                                    skipped_xinput_budget -= 1;
                                    if vid != 0 || pid != 0 {
                                        covered_vid_pids.insert((vid, pid));
                                    }
                                    continue;
                                }
                                if let Ok(reading) = gp.GetCurrentReading() {
                                    if vid != 0 || pid != 0 {
                                        covered_vid_pids.insert((vid, pid));
                                    }
                                    pads.push(wgi_gamepad_to_snapshot(
                                        wgi_gamepad_total,
                                        &name,
                                        vid,
                                        pid,
                                        reading.Buttons.0,
                                        reading.LeftTrigger,
                                        reading.RightTrigger,
                                        reading.LeftThumbstickX,
                                        reading.LeftThumbstickY,
                                        reading.RightThumbstickX,
                                        reading.RightThumbstickY,
                                        active_input,
                                    ));
                                    wgi_gamepad_total += 1;
                                }
                            } else {
                                // Non-Gamepad HID controller (DualSense, DualShock 4, Switch Pro,
                                // UUYCInput Virtual HID, 8BitDo, Flydigi, DirectInput HID).
                                let btn_count =
                                    raw.ButtonCount().unwrap_or(0).clamp(0, 64) as usize;
                                let sw_count = raw.SwitchCount().unwrap_or(0).clamp(0, 8) as usize;
                                let ax_count = raw.AxisCount().unwrap_or(0).clamp(0, 16) as usize;
                                // Ignore non-controller HID noise (devices with < 4 buttons and < 2 axes).
                                if btn_count < 4 && ax_count < 2 {
                                    continue;
                                }
                                let mut btns = vec![false; btn_count];
                                let mut switches = vec![
                                    windows::Gaming::Input::GameControllerSwitchPosition::Center;
                                    sw_count
                                ];
                                let mut axes = vec![0.5f64; ax_count];
                                if raw
                                    .GetCurrentReading(&mut btns, &mut switches, &mut axes)
                                    .is_ok()
                                {
                                    if vid != 0 || pid != 0 {
                                        covered_vid_pids.insert((vid, pid));
                                    }
                                    let hat = switches
                                        .first()
                                        .map(|s| HatDirection::from_wgi_switch(s.0))
                                        .unwrap_or(HatDirection::Center);
                                    let snap = raw_hid_to_snapshot(
                                        idx as usize,
                                        &name,
                                        "wgi-raw",
                                        NATIVE_WGI_RAW_INDEX_BASE,
                                        vid,
                                        pid,
                                        &btns,
                                        hat,
                                        &axes,
                                        active_input,
                                    );
                                    if (vid == VENDOR_SONY || vid == VENDOR_NINTENDO)
                                        && btns.get(12).copied().unwrap_or(false)
                                        && guide_trigger_pad.is_none()
                                    {
                                        guide_trigger_pad = Some(snap.id.clone());
                                    }
                                    pads.push(snap);
                                }
                            }
                        }
                    }
                }

                // 3. WinMM joyGetPosEx fallback (legacy DirectInput / virtual HID joysticks)
                if winmm_ok {
                    let max_scan = winmm_devs.min(16);
                    for joy_id in 0..max_scan {
                        let mut info = JOYINFOEX {
                            dwSize: size_of::<JOYINFOEX>() as u32,
                            dwFlags: (JOY_RETURNX
                                | JOY_RETURNY
                                | JOY_RETURNZ
                                | JOY_RETURNR
                                | JOY_RETURNPOV
                                | JOY_RETURNBUTTONS) as u32,
                            ..Default::default()
                        };
                        let rc = unsafe { joyGetPosEx(joy_id, &mut info) };
                        if rc != 0 {
                            continue;
                        }
                        let mut caps = JOYCAPSW::default();
                        let caps_ok = unsafe {
                            joyGetDevCapsW(joy_id as usize, &mut caps, size_of::<JOYCAPSW>() as u32)
                        } == 0;
                        let (
                            vid,
                            pid,
                            name,
                            x_min,
                            x_max,
                            y_min,
                            y_max,
                            z_min,
                            z_max,
                            r_min,
                            r_max,
                        ) = if caps_ok {
                            let name_buf = caps.szPname;
                            let nul = name_buf
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(name_buf.len());
                            (
                                caps.wMid,
                                caps.wPid,
                                String::from_utf16_lossy(&name_buf[..nul]),
                                caps.wXmin,
                                caps.wXmax,
                                caps.wYmin,
                                caps.wYmax,
                                caps.wZmin,
                                caps.wZmax,
                                caps.wRmin,
                                caps.wRmax,
                            )
                        } else {
                            (
                                0,
                                0,
                                format!("WinMM Controller #{}", joy_id + 1),
                                0,
                                65535,
                                0,
                                65535,
                                0,
                                65535,
                                0,
                                65535,
                            )
                        };

                        // Skip devices already reported by XInput or WGI.
                        if (vid != 0 || pid != 0) && covered_vid_pids.contains(&(vid, pid)) {
                            continue;
                        }
                        if !pads.is_empty() && vid == VENDOR_MICROSOFT {
                            continue;
                        }

                        let mut btns = [false; 17];
                        for (bit_idx, slot_btn) in btns.iter_mut().enumerate() {
                            *slot_btn = (info.dwButtons & (1u32 << bit_idx)) != 0;
                        }
                        let hat = HatDirection::from_winmm_pov(info.dwPOV);
                        // Convert WinMM normalized [-1, 1] axes back to [0, 1] unit range for shared mapper.
                        let unit = |v: u32, lo: u32, hi: u32| -> f64 {
                            let n = normalize_winmm_axis(v, lo, hi);
                            ((n as f64) + 1.0) * 0.5
                        };
                        let axes = [
                            unit(info.dwXpos, x_min, x_max),
                            unit(info.dwYpos, y_min, y_max),
                            unit(info.dwZpos, z_min, z_max),
                            unit(info.dwRpos, r_min, r_max),
                        ];
                        pads.push(raw_hid_to_snapshot(
                            joy_id as usize,
                            &name,
                            "winmm",
                            NATIVE_WINMM_INDEX_BASE,
                            vid,
                            pid,
                            &btns,
                            hat,
                            &axes,
                            active_input,
                        ));
                    }
                }

                // Global Guide / Home button rising edge (works even while backgrounded/in-game).
                let guide_now = guide_trigger_pad.is_some();
                if guide_now && !prev_guide_pressed {
                    let now = std::time::Instant::now();
                    let debounced = last_guide_emit
                        .is_some_and(|last| now.duration_since(last) < Duration::from_millis(450));
                    if !debounced {
                        last_guide_emit = Some(now);
                        let brought_to_front = !is_foreground;
                        if brought_to_front {
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.show();
                                let _ = win.unminimize();
                                let _ = win.set_focus();
                                focus_webview_page(&win);
                            }
                        }
                        let payload = WindowsGamepadGuideEvent {
                            brought_to_front,
                            pad_id: guide_trigger_pad.unwrap_or_default(),
                        };
                        tracing::info!(
                            brought_to_front,
                            pad_id = %payload.pad_id,
                            "Native Guide/Home button pressed"
                        );
                        let _ = app.emit(WINDOWS_GAMEPAD_GUIDE_EVENT, &payload);
                    }
                }
                prev_guide_pressed = guide_now;

                // Log controller connect/disconnect and first live input for diagnostics.
                let current_ids: HashSet<String> = pads.iter().map(|p| p.id.clone()).collect();
                for pad in &pads {
                    if !known_pad_ids.contains(&pad.id) {
                        tracing::info!(
                            backend = pad.backend,
                            index = pad.index,
                            id = %pad.id,
                            vendor_id = ?pad.vendor_id,
                            product_id = ?pad.product_id,
                            "Native Windows gamepad connected"
                        );
                    }
                    if active_input
                        && snapshot_has_activity(pad)
                        && logged_activity_ids.insert(pad.id.clone())
                    {
                        tracing::info!(
                            backend = pad.backend,
                            id = %pad.id,
                            "Native Windows gamepad received live input"
                        );
                    }
                }
                for gone in known_pad_ids.difference(&current_ids) {
                    tracing::info!(id = %gone, "Native Windows gamepad disconnected");
                    logged_activity_ids.remove(gone);
                }
                known_pad_ids = current_ids;

                let has_pads = !pads.is_empty();
                let frame = WindowsGamepadFrame {
                    available: !backends.is_empty(),
                    foreground: active_input,
                    allow_background_input: allow_bg,
                    backends: backends.clone(),
                    pads,
                };

                if last_emitted.as_ref() != Some(&frame) {
                    state.update(frame.clone());
                    let _ = app.emit(WINDOWS_GAMEPAD_STATE_EVENT, &frame);
                    last_emitted = Some(frame);
                }

                let sleep_ms = if active_input && has_pads {
                    12
                } else if has_pads {
                    80
                } else {
                    200
                };
                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_standard_xinput_buttons_triggers_guide_and_inverted_y_axes() {
        let raw = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_A
                | XINPUT_GAMEPAD_DPAD_UP
                | XINPUT_GAMEPAD_RIGHT_SHOULDER
                | XINPUT_GAMEPAD_START
                | XINPUT_GAMEPAD_GUIDE,
            b_left_trigger: 10,
            b_right_trigger: 255,
            s_thumb_lx: 32767,
            s_thumb_ly: 32767, // XInput UP -> W3C -1.0
            s_thumb_rx: 2000,  // inside deadzone -> 0.0
            s_thumb_ry: -32768,
        };
        let pad = xinput_to_snapshot_with_ids(0, &raw, true, Some((0x045E, 0x028E)));
        assert_eq!(pad.index, NATIVE_XINPUT_INDEX_BASE);
        assert_eq!(pad.mapping, "standard");
        assert_eq!(pad.backend, "xinput");
        assert_eq!(pad.vendor_id, Some(0x045E));
        assert_eq!(pad.product_id, Some(0x028E));
        assert!(pad.id.contains("Vendor: 045e Product: 028e"));
        assert!(pad.connected);
        assert_eq!(pad.buttons.len(), 17);
        assert!(pad.buttons[0].pressed); // A
        assert!(!pad.buttons[1].pressed); // B
        assert!(pad.buttons[5].pressed); // RB
        assert!(!pad.buttons[6].pressed); // LT inside deadzone
        assert!(pad.buttons[7].pressed); // RT full
        assert_eq!(pad.buttons[7].value, 1.0);
        assert!(pad.buttons[9].pressed); // START
        assert!(pad.buttons[12].pressed); // DPAD_UP
        assert!(pad.buttons[16].pressed); // GUIDE
        assert_eq!(pad.axes, [1.0, -1.0, 0.0, 1.0]);
    }

    #[test]
    fn suppresses_all_inputs_when_app_is_in_background() {
        let raw = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_A | XINPUT_GAMEPAD_DPAD_DOWN,
            b_left_trigger: 255,
            b_right_trigger: 255,
            s_thumb_lx: -32768,
            s_thumb_ly: 32767,
            s_thumb_rx: 32767,
            s_thumb_ry: -32768,
        };
        let pad = xinput_to_snapshot(2, &raw, false);
        assert_eq!(pad.index, NATIVE_XINPUT_INDEX_BASE + 2);
        assert!(pad.connected);
        assert!(pad.buttons.iter().all(|b| !b.pressed && b.value == 0.0));
        assert_eq!(pad.axes, [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn maps_wgi_gamepad_buttons_and_inverts_y_axes() {
        // A=4, DPadRight=512, Menu=1, LeftShoulder=1024
        let pad = wgi_gamepad_to_snapshot(
            1,
            "Bluetooth Wireless Gamepad",
            0x045E,
            0x0B13,
            4 | 512 | 1 | 1024,
            0.05,
            0.9,
            -0.8,
            0.9,
            0.05,
            -0.75,
            true,
        );
        assert_eq!(pad.index, NATIVE_WGI_GAMEPAD_INDEX_BASE + 1);
        assert_eq!(pad.backend, "wgi-gamepad");
        assert!(pad.buttons[0].pressed); // A
        assert!(pad.buttons[4].pressed); // LB
        assert!(!pad.buttons[6].pressed); // LT below deadzone
        assert!(pad.buttons[7].pressed); // RT
        assert!(pad.buttons[9].pressed); // Menu / Start
        assert!(pad.buttons[15].pressed); // DPadRight
        assert_eq!(pad.axes, [-0.8, -0.9, 0.0, 0.75]);
    }

    #[test]
    fn maps_sony_dualsense_raw_hid_buttons_hat_and_axes() {
        let mut btns = vec![false; 14];
        btns[1] = true; // Cross -> W3C A (index 0)
        btns[0] = true; // Square -> W3C X (index 2)
        btns[9] = true; // Options -> W3C Start (index 9)
        btns[12] = true; // PS -> Guide (index 16)
        let axes = [0.0, 0.5, 1.0, 0.0, 0.85, 0.0];
        let pad = raw_hid_to_snapshot(
            0,
            "DualSense Wireless Controller",
            "wgi-raw",
            NATIVE_WGI_RAW_INDEX_BASE,
            VENDOR_SONY,
            0x0CE6,
            &btns,
            HatDirection::UpRight,
            &axes,
            true,
        );
        assert_eq!(pad.backend, "wgi-raw");
        assert!(pad.id.contains("054c"));
        assert!(pad.buttons[0].pressed); // Cross -> A
        assert!(!pad.buttons[1].pressed); // Circle -> B
        assert!(pad.buttons[2].pressed); // Square -> X
        assert!(pad.buttons[7].pressed); // R2 via axes[4]
        assert!(pad.buttons[9].pressed); // Options -> Start
        assert!(pad.buttons[12].pressed); // HAT Up
        assert!(pad.buttons[15].pressed); // HAT Right
        assert!(pad.buttons[16].pressed); // PS Guide
        assert_eq!(pad.axes, [-1.0, 0.0, 1.0, -1.0]);
    }

    #[test]
    fn maps_nintendo_and_generic_hid_hat_and_winmm_pov() {
        let mut btns = vec![false; 13];
        btns[1] = true; // Nintendo A (East) -> W3C index 1 (layout layer swaps for Nintendo)
        let pad = raw_hid_to_snapshot(
            0,
            "Pro Controller",
            "wgi-raw",
            NATIVE_WGI_RAW_INDEX_BASE,
            VENDOR_NINTENDO,
            0x2009,
            &btns,
            HatDirection::from_winmm_pov(18_000), // South / Down
            &[0.5, 1.0, 0.5, 0.5],
            true,
        );
        assert!(pad.id.contains("057e"));
        assert!(pad.buttons[1].pressed);
        assert!(pad.buttons[13].pressed); // DPad Down
        assert!(!pad.buttons[12].pressed);
        assert_eq!(pad.axes[1], 1.0);
        assert_eq!(HatDirection::from_winmm_pov(65_535), HatDirection::Center);
        assert_eq!(HatDirection::from_winmm_pov(27_000), HatDirection::Left);
        assert_eq!(HatDirection::from_winmm_pov(4_500), HatDirection::UpRight);
    }

    #[test]
    fn background_input_only_forwards_when_enabled_visible_and_no_game_running() {
        assert!(should_forward_input(true, false, true, 1));
        assert!(!should_forward_input(false, false, true, 0));
        assert!(should_forward_input(false, true, true, 0));
        assert!(!should_forward_input(false, true, false, 0));
        assert!(!should_forward_input(false, true, true, 1));
    }

    #[test]
    fn maps_xinput_battery_and_clamps_rumble_params() {
        assert_eq!(map_xinput_battery(1, 0), Some("wired"));
        assert_eq!(map_xinput_battery(2, 0), Some("empty"));
        assert_eq!(map_xinput_battery(2, 1), Some("low"));
        assert_eq!(map_xinput_battery(3, 2), Some("medium"));
        assert_eq!(map_xinput_battery(3, 3), Some("full"));
        assert_eq!(map_xinput_battery(0, 3), None);
        assert_eq!(map_xinput_battery(0xFF, 2), None);

        assert_eq!(clamp_rumble_params(0.0, 50), (0.0, 0));
        assert_eq!(clamp_rumble_params(f32::NAN, 50), (0.0, 0));
        assert_eq!(clamp_rumble_params(2.5, 9999), (1.0, 500));
        assert_eq!(clamp_rumble_params(0.01, 5), (0.05, 12));
    }
}
