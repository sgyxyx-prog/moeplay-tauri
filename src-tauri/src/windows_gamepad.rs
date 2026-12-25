//! Native Windows XInput gamepad bridge.
//!
//! Edge WebView2 on Windows frequently drops `gamepadconnected` events or returns
//! `[null, null, null, null]` from `navigator.getGamepads()` for XInput hardware,
//! Windows handheld embedded controllers, and virtual XInput gamepads (e.g.
//! Sunshine / Moonlight / ViGEmBus). Polling Win32 `XInputGetState` directly in
//! Rust and emitting W3C-standard snapshots when our window is foreground makes
//! XInput controllers work reliably without requiring a mouse click first, while
//! yielding immediately when the user switches to a running game.

use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::State;

pub const WINDOWS_GAMEPAD_STATE_EVENT: &str = "windows-gamepad-state";
/// Offset native XInput slot indices away from Web Gamepad API slots (0..3)
/// so axis hysteresis and trigger baselines never collide when both are active.
pub const NATIVE_XINPUT_INDEX_BASE: usize = 100;

const XINPUT_STICK_DEADZONE: i32 = 4096;
const XINPUT_TRIGGER_DEADZONE: u8 = 20;
const XINPUT_TRIGGER_PRESSED: u8 = 30;

// Win32 XINPUT_GAMEPAD wButtons bitmasks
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
const XINPUT_GAMEPAD_A: u16 = 0x1000;
const XINPUT_GAMEPAD_B: u16 = 0x2000;
const XINPUT_GAMEPAD_X: u16 = 0x4000;
const XINPUT_GAMEPAD_Y: u16 = 0x8000;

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
    pub buttons: Vec<NativeGamepadButton>,
    pub axes: [f32; 4],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsGamepadFrame {
    pub available: bool,
    pub foreground: bool,
    pub pads: Vec<NativeGamepadSnapshot>,
}

#[derive(Clone, Default)]
pub struct WindowsGamepadState {
    latest: Arc<Mutex<WindowsGamepadFrame>>,
}

impl WindowsGamepadState {
    pub fn snapshot(&self) -> WindowsGamepadFrame {
        self.latest
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    #[cfg(windows)]
    fn update(&self, frame: WindowsGamepadFrame) {
        if let Ok(mut guard) = self.latest.lock() {
            *guard = frame;
        }
    }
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

fn digital_button(buttons: u16, mask: u16) -> NativeGamepadButton {
    let pressed = (buttons & mask) != 0;
    NativeGamepadButton {
        pressed,
        value: if pressed { 1.0 } else { 0.0 },
    }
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
    let quantized = (oriented * 100.0).round() / 100.0;
    if quantized == 0.0 {
        0.0
    } else {
        quantized.clamp(-1.0, 1.0)
    }
}

/// Convert a Win32 `XINPUT_GAMEPAD` payload into a W3C Standard Gamepad snapshot.
/// When `foreground` is false, buttons and axes are forced neutral so connection
/// badges remain accurate while zero inputs bleed into the backgrounded app.
pub(crate) fn xinput_to_snapshot(
    slot: u32,
    raw: &XInputGamepad,
    foreground: bool,
) -> NativeGamepadSnapshot {
    let effective = if foreground {
        *raw
    } else {
        XInputGamepad::default()
    };
    let b = effective.w_buttons;
    NativeGamepadSnapshot {
        id: format!("Xbox 360 Controller (XInput Slot {})", slot + 1),
        index: NATIVE_XINPUT_INDEX_BASE + slot as usize,
        connected: true,
        mapping: "standard",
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
        ],
        axes: [
            normalize_thumb(effective.s_thumb_lx, false),
            normalize_thumb(effective.s_thumb_ly, true),
            normalize_thumb(effective.s_thumb_rx, false),
            normalize_thumb(effective.s_thumb_ry, true),
        ],
    }
}

#[tauri::command]
pub fn windows_gamepad_state(state: State<'_, WindowsGamepadState>) -> WindowsGamepadFrame {
    state.snapshot()
}

#[cfg(not(windows))]
pub fn start_gamepad_poller(_app: tauri::AppHandle) {}

#[cfg(windows)]
pub fn start_gamepad_poller(app: tauri::AppHandle) {
    use std::ffi::c_void;
    use std::time::Duration;
    use tauri::{Emitter, Manager};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
    };

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    }

    fn load_xinput_get_state() -> Option<XInputGetStateFn> {
        const DLLS: &[&str] = &["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"];
        for dll in DLLS {
            let wide: Vec<u16> = dll.encode_utf16().chain(std::iter::once(0)).collect();
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module.is_null() {
                continue;
            }
            let proc = unsafe { GetProcAddress(module, c"XInputGetState".as_ptr().cast::<u8>()) };
            if !proc.is_null() {
                let func: XInputGetStateFn = unsafe { std::mem::transmute(proc) };
                tracing::info!(dll, "Native Windows XInput bridge initialized");
                return Some(func);
            }
        }
        tracing::warn!("Native Windows XInput DLL unavailable; falling back to Web Gamepad API");
        None
    }

    fn is_app_foreground() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() || IsIconic(hwnd).as_bool() {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid == std::process::id()
        }
    }

    std::thread::Builder::new()
        .name("moeplay-xinput".to_string())
        .spawn(move || {
            let Some(xinput_get_state) = load_xinput_get_state() else {
                return;
            };
            let state = app.state::<WindowsGamepadState>().inner().clone();
            let mut last_emitted: Option<WindowsGamepadFrame> = None;

            loop {
                let foreground = is_app_foreground();
                let mut pads = Vec::new();
                for slot in 0..4u32 {
                    let mut raw = XInputState::default();
                    let status = unsafe { xinput_get_state(slot, &mut raw) };
                    if status == 0 {
                        pads.push(xinput_to_snapshot(slot, &raw.gamepad, foreground));
                    }
                }

                let has_pads = !pads.is_empty();
                let frame = WindowsGamepadFrame {
                    available: true,
                    foreground,
                    pads,
                };

                if last_emitted.as_ref() != Some(&frame) {
                    state.update(frame.clone());
                    let _ = app.emit(WINDOWS_GAMEPAD_STATE_EVENT, &frame);
                    last_emitted = Some(frame);
                }

                let sleep_ms = if foreground && has_pads { 16 } else { 200 };
                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_standard_xinput_buttons_triggers_and_inverted_y_axes() {
        let raw = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_A
                | XINPUT_GAMEPAD_DPAD_UP
                | XINPUT_GAMEPAD_RIGHT_SHOULDER
                | XINPUT_GAMEPAD_START,
            b_left_trigger: 10,
            b_right_trigger: 255,
            s_thumb_lx: 32767,
            s_thumb_ly: 32767, // XInput UP -> W3C -1.0
            s_thumb_rx: 2000,  // inside deadzone -> 0.0
            s_thumb_ry: -32768,
        };
        let pad = xinput_to_snapshot(0, &raw, true);
        assert_eq!(pad.index, NATIVE_XINPUT_INDEX_BASE);
        assert_eq!(pad.mapping, "standard");
        assert!(pad.connected);
        assert_eq!(pad.buttons.len(), 16);
        assert!(pad.buttons[0].pressed); // A
        assert!(!pad.buttons[1].pressed); // B
        assert!(pad.buttons[5].pressed); // RB
        assert!(!pad.buttons[6].pressed); // LT inside deadzone
        assert!(pad.buttons[7].pressed); // RT full
        assert_eq!(pad.buttons[7].value, 1.0);
        assert!(pad.buttons[9].pressed); // START
        assert!(pad.buttons[12].pressed); // DPAD_UP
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
}
