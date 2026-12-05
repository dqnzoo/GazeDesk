use std::collections::HashSet;

use gazedesk_core::traits::{InputInjector, PlatformError, ScreenInfo};
use gazedesk_core::types::{Action, MouseButton, RectI32};

use crate::screens::WinScreenInfo;

pub const GAZEDESK_EXTRA_INFO: usize = 0x4741_5A45_4445_534Bu64 as usize;

#[must_use]
pub fn clamp_to_virtual_desktop(x: i32, y: i32, desktop: RectI32) -> (i32, i32) {
    let min_x = desktop.x;
    let max_x = desktop.x.saturating_add(desktop.width.max(1) - 1);
    let min_y = desktop.y;
    let max_y = desktop.y.saturating_add(desktop.height.max(1) - 1);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

#[must_use]
pub fn map_virtual_desktop_to_abs(x: i32, y: i32, desktop: RectI32) -> (i32, i32) {
    let (cx, cy) = clamp_to_virtual_desktop(x, y, desktop);
    let span_x = i64::from((desktop.width - 1).max(1));
    let span_y = i64::from((desktop.height - 1).max(1));
    let dx = i64::from(cx) - i64::from(desktop.x);
    let dy = i64::from(cy) - i64::from(desktop.y);
    let ax = ((dx * 65535 + span_x / 2) / span_x).clamp(0, 65535) as i32;
    let ay = ((dy * 65535 + span_y / 2) / span_y).clamp(0, 65535) as i32;
    (ax, ay)
}

#[derive(Debug, Default)]
pub struct WinInputInjector {
    last_injected_pos: Option<(i32, i32)>,
    held_buttons: HashSet<MouseButton>,
    held_vks: HashSet<u16>,
    screens: WinScreenInfo,
}

impl WinInputInjector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Drop for WinInputInjector {
    fn drop(&mut self) {
        let _ = self.execute(&Action::ReleaseAll);
    }
}

#[cfg(windows)]
mod win_impl {
    use core::mem::size_of;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetDoubleClickTime, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
        INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
        MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_0, VK_1, VK_2, VK_3, VK_4, VK_5, VK_6, VK_7, VK_8, VK_9,
        VK_A, VK_ADD, VK_B, VK_BACK, VK_C, VK_CAPITAL, VK_CONTROL, VK_D, VK_DECIMAL, VK_DELETE,
        VK_DIVIDE, VK_DOWN, VK_E, VK_END, VK_ESCAPE, VK_F, VK_F1, VK_F10, VK_F11, VK_F12, VK_F13,
        VK_F14, VK_F15, VK_F16, VK_F17, VK_F18, VK_F19, VK_F2, VK_F20, VK_F21, VK_F22, VK_F23,
        VK_F24, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_G, VK_H, VK_HOME, VK_I,
        VK_INSERT, VK_J, VK_K, VK_L, VK_LBUTTON, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT,
        VK_LWIN, VK_M, VK_MBUTTON, VK_MENU, VK_MULTIPLY, VK_N, VK_NEXT, VK_NUMLOCK, VK_O, VK_OEM_1,
        VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS,
        VK_OEM_PERIOD, VK_OEM_PLUS, VK_P, VK_PAUSE, VK_PRIOR, VK_Q, VK_R, VK_RBUTTON, VK_RCONTROL,
        VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_S, VK_SCROLL, VK_SHIFT, VK_SNAPSHOT,
        VK_SPACE, VK_SUBTRACT, VK_T, VK_TAB, VK_U, VK_UP, VK_V, VK_W, VK_X, VK_Y, VK_Z,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, WHEEL_DELTA};

    use super::*;

    fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: mouse_data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: GAZEDESK_EXTRA_INFO,
                },
            },
        }
    }

    fn key_vk_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if is_extended_vk(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: GAZEDESK_EXTRA_INFO,
                },
            },
        }
    }

    fn key_unicode_input(code_unit: u16, up: bool) -> INPUT {
        let mut flags = KEYEVENTF_UNICODE;
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: code_unit,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: GAZEDESK_EXTRA_INFO,
                },
            },
        }
    }

    fn is_extended_vk(vk: VIRTUAL_KEY) -> bool {
        matches!(
            vk,
            VK_INSERT
                | VK_DELETE
                | VK_HOME
                | VK_END
                | VK_PRIOR
                | VK_NEXT
                | VK_LEFT
                | VK_RIGHT
                | VK_UP
                | VK_DOWN
                | VK_LWIN
                | VK_RWIN
                | VK_RCONTROL
                | VK_RMENU
                | VK_DIVIDE
                | VK_NUMLOCK
                | VK_SNAPSHOT
        )
    }

    fn send_inputs(inputs: &[INPUT]) -> Result<(), PlatformError> {
        if inputs.is_empty() {
            return Ok(());
        }
        // SAFETY: `inputs` is a valid contiguous slice of initialized `INPUT` structs.
        let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
        if sent == inputs.len() as u32 {
            Ok(())
        } else {
            Err(PlatformError::InjectionFailed(format!(
                "SendInput sent {sent} of {} events",
                inputs.len()
            )))
        }
    }

    pub fn name_to_vk(token: &str) -> Option<VIRTUAL_KEY> {
        let t = token.trim();
        if t.len() == 1 {
            let ch = t.chars().next()?;
            return match ch.to_ascii_uppercase() {
                'A' => Some(VK_A),
                'B' => Some(VK_B),
                'C' => Some(VK_C),
                'D' => Some(VK_D),
                'E' => Some(VK_E),
                'F' => Some(VK_F),
                'G' => Some(VK_G),
                'H' => Some(VK_H),
                'I' => Some(VK_I),
                'J' => Some(VK_J),
                'K' => Some(VK_K),
                'L' => Some(VK_L),
                'M' => Some(VK_M),
                'N' => Some(VK_N),
                'O' => Some(VK_O),
                'P' => Some(VK_P),
                'Q' => Some(VK_Q),
                'R' => Some(VK_R),
                'S' => Some(VK_S),
                'T' => Some(VK_T),
                'U' => Some(VK_U),
                'V' => Some(VK_V),
                'W' => Some(VK_W),
                'X' => Some(VK_X),
                'Y' => Some(VK_Y),
                'Z' => Some(VK_Z),
                '0' => Some(VK_0),
                '1' => Some(VK_1),
                '2' => Some(VK_2),
                '3' => Some(VK_3),
                '4' => Some(VK_4),
                '5' => Some(VK_5),
                '6' => Some(VK_6),
                '7' => Some(VK_7),
                '8' => Some(VK_8),
                '9' => Some(VK_9),
                ',' => Some(VK_OEM_COMMA),
                '.' => Some(VK_OEM_PERIOD),
                '-' => Some(VK_OEM_MINUS),
                '=' => Some(VK_OEM_PLUS),
                ';' => Some(VK_OEM_1),
                '/' => Some(VK_OEM_2),
                '`' => Some(VK_OEM_3),
                '[' => Some(VK_OEM_4),
                '\\' => Some(VK_OEM_5),
                ']' => Some(VK_OEM_6),
                '\'' => Some(VK_OEM_7),
                _ => None,
            };
        }

        match t.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Some(VK_CONTROL),
            "lctrl" | "lcontrol" => Some(VK_LCONTROL),
            "rctrl" | "rcontrol" => Some(VK_RCONTROL),
            "alt" | "menu" => Some(VK_MENU),
            "lalt" | "lmenu" => Some(VK_LMENU),
            "ralt" | "rmenu" => Some(VK_RMENU),
            "shift" => Some(VK_SHIFT),
            "lshift" => Some(VK_LSHIFT),
            "rshift" => Some(VK_RSHIFT),
            "win" | "meta" | "super" | "lwin" => Some(VK_LWIN),
            "rwin" => Some(VK_RWIN),
            "enter" | "return" => Some(VK_RETURN),
            "tab" => Some(VK_TAB),
            "space" => Some(VK_SPACE),
            "backspace" | "back" => Some(VK_BACK),
            "esc" | "escape" => Some(VK_ESCAPE),
            "delete" | "del" => Some(VK_DELETE),
            "insert" | "ins" => Some(VK_INSERT),
            "home" => Some(VK_HOME),
            "end" => Some(VK_END),
            "pageup" | "pgup" | "prior" => Some(VK_PRIOR),
            "pagedown" | "pgdn" | "next" => Some(VK_NEXT),
            "left" | "arrowleft" => Some(VK_LEFT),
            "right" | "arrowright" => Some(VK_RIGHT),
            "up" | "arrowup" => Some(VK_UP),
            "down" | "arrowdown" => Some(VK_DOWN),
            "capslock" => Some(VK_CAPITAL),
            "numlock" => Some(VK_NUMLOCK),
            "scrolllock" => Some(VK_SCROLL),
            "printscreen" | "prtsc" => Some(VK_SNAPSHOT),
            "pause" => Some(VK_PAUSE),
            "plus" | "add" => Some(VK_ADD),
            "minus" | "subtract" => Some(VK_SUBTRACT),
            "multiply" => Some(VK_MULTIPLY),
            "divide" => Some(VK_DIVIDE),
            "decimal" => Some(VK_DECIMAL),
            "f1" => Some(VK_F1),
            "f2" => Some(VK_F2),
            "f3" => Some(VK_F3),
            "f4" => Some(VK_F4),
            "f5" => Some(VK_F5),
            "f6" => Some(VK_F6),
            "f7" => Some(VK_F7),
            "f8" => Some(VK_F8),
            "f9" => Some(VK_F9),
            "f10" => Some(VK_F10),
            "f11" => Some(VK_F11),
            "f12" => Some(VK_F12),
            "f13" => Some(VK_F13),
            "f14" => Some(VK_F14),
            "f15" => Some(VK_F15),
            "f16" => Some(VK_F16),
            "f17" => Some(VK_F17),
            "f18" => Some(VK_F18),
            "f19" => Some(VK_F19),
            "f20" => Some(VK_F20),
            "f21" => Some(VK_F21),
            "f22" => Some(VK_F22),
            "f23" => Some(VK_F23),
            "f24" => Some(VK_F24),
            _ => None,
        }
    }

    fn button_down_flag(button: MouseButton) -> MOUSE_EVENT_FLAGS {
        match button {
            MouseButton::Left => MOUSEEVENTF_LEFTDOWN,
            MouseButton::Right => MOUSEEVENTF_RIGHTDOWN,
            MouseButton::Middle => MOUSEEVENTF_MIDDLEDOWN,
        }
    }

    fn button_up_flag(button: MouseButton) -> MOUSE_EVENT_FLAGS {
        match button {
            MouseButton::Left => MOUSEEVENTF_LEFTUP,
            MouseButton::Right => MOUSEEVENTF_RIGHTUP,
            MouseButton::Middle => MOUSEEVENTF_MIDDLEUP,
        }
    }

    fn is_vk_currently_down(vk: VIRTUAL_KEY) -> bool {
        // SAFETY: Read-only keyboard/mouse async state query.
        (unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000) != 0
    }

    pub fn execute_win(
        injector: &mut WinInputInjector,
        action: &Action,
    ) -> Result<(), PlatformError> {
        match action {
            Action::Move { x, y } => {
                let desktop = injector.screens.virtual_desktop();
                let clamped = clamp_to_virtual_desktop(*x, *y, desktop);
                let (ax, ay) = map_virtual_desktop_to_abs(clamped.0, clamped.1, desktop);
                let input = mouse_input(
                    ax,
                    ay,
                    0,
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                );
                send_inputs(&[input])?;
                injector.last_injected_pos = Some(clamped);
                Ok(())
            }
            Action::MouseDown { button } => {
                let input = mouse_input(0, 0, 0, button_down_flag(*button));
                send_inputs(&[input])?;
                injector.held_buttons.insert(*button);
                Ok(())
            }
            Action::MouseUp { button } => {
                let input = mouse_input(0, 0, 0, button_up_flag(*button));
                send_inputs(&[input])?;
                injector.held_buttons.remove(button);
                Ok(())
            }
            Action::Click { button } => {
                let inputs = [
                    mouse_input(0, 0, 0, button_down_flag(*button)),
                    mouse_input(0, 0, 0, button_up_flag(*button)),
                ];
                send_inputs(&inputs)
            }
            Action::DoubleClick => {
                let inputs = [
                    mouse_input(0, 0, 0, MOUSEEVENTF_LEFTDOWN),
                    mouse_input(0, 0, 0, MOUSEEVENTF_LEFTUP),
                    mouse_input(0, 0, 0, MOUSEEVENTF_LEFTDOWN),
                    mouse_input(0, 0, 0, MOUSEEVENTF_LEFTUP),
                ];
                send_inputs(&inputs)
            }
            Action::Scroll { notches } => {
                let delta = notches.saturating_mul(WHEEL_DELTA as i32) as u32;
                let input = mouse_input(0, 0, delta, MOUSEEVENTF_WHEEL);
                send_inputs(&[input])
            }
            Action::Key { combo } => {
                if let Some(text) = combo.strip_prefix("text:") {
                    return send_unicode_string(text);
                }
                if combo.contains('+') && combo.len() > 1 {
                    let parts: Vec<&str> = combo.split('+').collect();
                    let mut vks = Vec::with_capacity(parts.len());
                    for part in parts {
                        if let Some(vk) = name_to_vk(part) {
                            vks.push(vk);
                        } else {
                            return Err(PlatformError::InvalidAction(format!(
                                "unknown key token '{part}' in combo '{combo}'"
                            )));
                        }
                    }
                    let mut inputs = Vec::with_capacity(vks.len() * 2);
                    for &vk in &vks {
                        injector.held_vks.insert(vk.0);
                        inputs.push(key_vk_input(vk, false));
                    }
                    for &vk in vks.iter().rev() {
                        inputs.push(key_vk_input(vk, true));
                    }
                    let res = send_inputs(&inputs);
                    for &vk in &vks {
                        injector.held_vks.remove(&vk.0);
                    }
                    return res;
                }

                // Named multi-char VK (Enter, Tab, Space, F13, etc.) vs direct character typing.
                if combo.chars().count() > 1 {
                    if let Some(vk) = name_to_vk(combo) {
                        let inputs = [key_vk_input(vk, false), key_vk_input(vk, true)];
                        return send_inputs(&inputs);
                    }
                }
                send_unicode_string(combo)
            }
            Action::ReleaseAll => {
                let mut inputs = Vec::new();
                for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
                    let async_vk = match button {
                        MouseButton::Left => VK_LBUTTON,
                        MouseButton::Right => VK_RBUTTON,
                        MouseButton::Middle => VK_MBUTTON,
                    };
                    if injector.held_buttons.contains(&button) || is_vk_currently_down(async_vk) {
                        inputs.push(mouse_input(0, 0, 0, button_up_flag(button)));
                    }
                }
                injector.held_buttons.clear();

                let mut released_vks = HashSet::new();
                for vk_raw in injector.held_vks.drain() {
                    if released_vks.insert(vk_raw) {
                        inputs.push(key_vk_input(VIRTUAL_KEY(vk_raw), true));
                    }
                }
                for mod_vk in [
                    VK_CONTROL,
                    VK_LCONTROL,
                    VK_RCONTROL,
                    VK_MENU,
                    VK_LMENU,
                    VK_RMENU,
                    VK_SHIFT,
                    VK_LSHIFT,
                    VK_RSHIFT,
                    VK_LWIN,
                    VK_RWIN,
                ] {
                    if is_vk_currently_down(mod_vk) && released_vks.insert(mod_vk.0) {
                        inputs.push(key_vk_input(mod_vk, true));
                    }
                }

                send_inputs(&inputs)
            }
        }
    }

    fn send_unicode_string(text: &str) -> Result<(), PlatformError> {
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
            inputs.push(key_unicode_input(unit, false));
            inputs.push(key_unicode_input(unit, true));
        }
        send_inputs(&inputs)
    }

    pub fn cursor_pos_win() -> Result<(i32, i32), PlatformError> {
        let mut pt = POINT::default();
        // SAFETY: Valid POINT pointer passed to GetCursorPos.
        unsafe {
            GetCursorPos(&mut pt)
                .map_err(|e| PlatformError::Unavailable(format!("GetCursorPos failed: {e}")))?;
        }
        Ok((pt.x, pt.y))
    }

    pub fn double_click_time_win() -> u32 {
        // SAFETY: Thread-safe read of OS double-click interval.
        let ms = unsafe { GetDoubleClickTime() };
        if ms > 0 {
            ms
        } else {
            500
        }
    }
}

impl InputInjector for WinInputInjector {
    fn execute(&mut self, action: &Action) -> Result<(), PlatformError> {
        #[cfg(windows)]
        {
            win_impl::execute_win(self, action)
        }
        #[cfg(not(windows))]
        {
            match action {
                Action::Move { x, y } => {
                    self.last_injected_pos = Some((*x, *y));
                }
                Action::MouseDown { button } => {
                    self.held_buttons.insert(*button);
                }
                Action::MouseUp { button } => {
                    self.held_buttons.remove(button);
                }
                Action::ReleaseAll => {
                    self.held_buttons.clear();
                    self.held_vks.clear();
                }
                _ => {}
            }
            Ok(())
        }
    }

    fn cursor_pos(&self) -> Result<(i32, i32), PlatformError> {
        #[cfg(windows)]
        {
            win_impl::cursor_pos_win()
        }
        #[cfg(not(windows))]
        {
            Ok(self.last_injected_pos.unwrap_or((0, 0)))
        }
    }

    fn physical_mouse_moved(&self, tolerance_px: i32) -> Result<bool, PlatformError> {
        let Some((lx, ly)) = self.last_injected_pos else {
            return Ok(false);
        };
        let (cx, cy) = self.cursor_pos()?;
        let tol = tolerance_px.max(0);
        Ok((cx - lx).abs() > tol || (cy - ly).abs() > tol)
    }

    fn double_click_time_ms(&self) -> u32 {
        #[cfg(windows)]
        {
            win_impl::double_click_time_win()
        }
        #[cfg(not(windows))]
        {
            500
        }
    }
}

#[cfg(windows)]
#[must_use]
pub fn virtual_key_from_name(name: &str) -> Option<u16> {
    win_impl::name_to_vk(name).map(|vk| vk.0)
}

#[cfg(not(windows))]
#[must_use]
pub fn virtual_key_from_name(_name: &str) -> Option<u16> {
    None
}
