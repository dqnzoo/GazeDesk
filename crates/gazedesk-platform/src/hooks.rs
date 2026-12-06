use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use gazedesk_core::config::{SwitchInputType, SwitchesConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookEvent {
    Key {
        vk: u16,
        down: bool,
        swallowed: bool,
    },
    MouseButton {
        button: HookMouseButton,
        down: bool,
        swallowed: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookMouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

#[derive(Debug, Default)]
pub struct SwallowRules {
    pub enabled: AtomicBool,
    pub paused: AtomicBool,
    pub capture_mode: AtomicBool,
    pub vk_a: AtomicU32,
    pub vk_b: AtomicU32,
    /// Bitmask: bit 0=Left, 1=Right, 2=Middle, 3=X1, 4=X2.
    pub mouse_mask: AtomicU8,
}

impl SwallowRules {
    pub fn apply_config(&self, cfg: &SwitchesConfig) {
        self.enabled.store(cfg.swallow, Ordering::Relaxed);
        let mut vk_a = 0u32;
        let mut vk_b = 0u32;
        let mut mouse_mask = 0u8;

        for (slot, spec) in [
            (&mut vk_a, Some(&cfg.inputs.a)),
            (&mut vk_b, cfg.inputs.b.as_ref()),
        ] {
            let Some(spec) = spec else {
                continue;
            };
            match spec.input_type {
                SwitchInputType::Key => {
                    if let Some(vk) = crate::injector::virtual_key_from_name(&spec.key) {
                        *slot = u32::from(vk);
                    }
                }
                SwitchInputType::Mouse => {
                    mouse_mask |= mouse_mask_for_name(&spec.key);
                }
                SwitchInputType::Gamepad | SwitchInputType::Hid => {}
            }
        }

        self.vk_a.store(vk_a, Ordering::Relaxed);
        self.vk_b.store(vk_b, Ordering::Relaxed);
        self.mouse_mask.store(mouse_mask, Ordering::Relaxed);
    }

    #[must_use]
    pub fn should_swallow_vk(&self, vk: u32) -> bool {
        if !self.enabled.load(Ordering::Relaxed)
            || self.paused.load(Ordering::Relaxed)
            || self.capture_mode.load(Ordering::Relaxed)
        {
            return false;
        }
        // Never swallow OS control/navigation/modifier keys (`Win`, `Alt`, `Ctrl`, `Shift`, `Tab`, `Esc`, `F4`, `Del`).
        if matches!(
            vk,
            0x09 | 0x10 | 0x11 | 0x12 | 0x1B | 0x2E | 0x5B | 0x5C | 0x73 | 0xA0..=0xA5
        ) {
            return false;
        }
        vk != 0
            && (self.vk_a.load(Ordering::Relaxed) == vk || self.vk_b.load(Ordering::Relaxed) == vk)
    }

    #[must_use]
    pub fn should_swallow_mouse(&self, button: HookMouseButton) -> bool {
        if !self.enabled.load(Ordering::Relaxed)
            || self.paused.load(Ordering::Relaxed)
            || self.capture_mode.load(Ordering::Relaxed)
        {
            return false;
        }
        let bit = mouse_bit(button);
        (self.mouse_mask.load(Ordering::Relaxed) & bit) != 0
    }
}

fn mouse_bit(button: HookMouseButton) -> u8 {
    match button {
        HookMouseButton::Left => 1 << 0,
        HookMouseButton::Right => 1 << 1,
        HookMouseButton::Middle => 1 << 2,
        HookMouseButton::X1 => 1 << 3,
        HookMouseButton::X2 => 1 << 4,
    }
}

fn mouse_mask_for_name(name: &str) -> u8 {
    match name.trim().to_ascii_lowercase().as_str() {
        "left" | "lbutton" | "mouse1" => 1 << 0,
        "right" | "rbutton" | "mouse2" => 1 << 1,
        "middle" | "mbutton" | "mouse3" => 1 << 2,
        "x1" | "xbutton1" | "mouse4" => 1 << 3,
        "x2" | "xbutton2" | "mouse5" => 1 << 4,
        _ => 0,
    }
}

#[derive(Debug)]
pub struct LowLevelHooksGuard {
    rules: Arc<SwallowRules>,
    rx: mpsc::Receiver<HookEvent>,
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Default for LowLevelHooksGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl LowLevelHooksGuard {
    #[must_use]
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            win_impl::start_hooks()
        }
        #[cfg(not(windows))]
        {
            let (_tx, rx) = mpsc::sync_channel(16);
            Self {
                rules: Arc::new(SwallowRules::default()),
                rx,
                stop_flag: Arc::new(AtomicBool::new(false)),
                join: None,
            }
        }
    }

    pub fn update_swallow_config(&self, cfg: &SwitchesConfig) {
        self.rules.apply_config(cfg);
    }

    pub fn set_capture_mode(&self, active: bool) {
        self.rules.capture_mode.store(active, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.rules.paused.store(paused, Ordering::Relaxed);
    }

    pub fn poll_events(&self) -> Vec<HookEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

impl Drop for LowLevelHooksGuard {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        if self.thread_id != 0 {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            // SAFETY: Wakes the hook thread's GetMessageW loop so hooks unhook cleanly.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use core::cell::RefCell;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK,
        KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
    };

    use super::*;
    use crate::injector::GAZEDESK_EXTRA_INFO;

    struct HookThreadContext {
        rules: Arc<SwallowRules>,
        tx: mpsc::SyncSender<HookEvent>,
    }

    thread_local! {
        static HOOK_CTX: RefCell<Option<HookThreadContext>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn keyboard_hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code < 0 {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if kb.dwExtraInfo == GAZEDESK_EXTRA_INFO {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }

        let msg = wparam.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let mut swallow = false;

        if down || up {
            HOOK_CTX.with(|slot| {
                if let Some(ctx) = slot.borrow().as_ref() {
                    swallow = ctx.rules.should_swallow_vk(kb.vkCode);
                    let _ = ctx.tx.try_send(HookEvent::Key {
                        vk: kb.vkCode as u16,
                        down,
                        swallowed: swallow,
                    });
                }
            });
        }

        if swallow {
            LRESULT(1)
        } else {
            unsafe { CallNextHookEx(None, code, wparam, lparam) }
        }
    }

    unsafe extern "system" fn mouse_hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code < 0 {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        let ms = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if ms.dwExtraInfo == GAZEDESK_EXTRA_INFO {
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }

        let msg = wparam.0 as u32;
        let xbutton = ((ms.mouseData >> 16) & 0xFFFF) as u16;
        let parsed = match msg {
            WM_LBUTTONDOWN => Some((HookMouseButton::Left, true)),
            WM_LBUTTONUP => Some((HookMouseButton::Left, false)),
            WM_RBUTTONDOWN => Some((HookMouseButton::Right, true)),
            WM_RBUTTONUP => Some((HookMouseButton::Right, false)),
            WM_MBUTTONDOWN => Some((HookMouseButton::Middle, true)),
            WM_MBUTTONUP => Some((HookMouseButton::Middle, false)),
            WM_XBUTTONDOWN => Some((
                if xbutton == 2 {
                    HookMouseButton::X2
                } else {
                    HookMouseButton::X1
                },
                true,
            )),
            WM_XBUTTONUP => Some((
                if xbutton == 2 {
                    HookMouseButton::X2
                } else {
                    HookMouseButton::X1
                },
                false,
            )),
            _ => None,
        };

        let mut swallow = false;
        if let Some((button, down)) = parsed {
            HOOK_CTX.with(|slot| {
                if let Some(ctx) = slot.borrow().as_ref() {
                    swallow = ctx.rules.should_swallow_mouse(button);
                    let _ = ctx.tx.try_send(HookEvent::MouseButton {
                        button,
                        down,
                        swallowed: swallow,
                    });
                }
            });
        }

        if swallow {
            LRESULT(1)
        } else {
            unsafe { CallNextHookEx(None, code, wparam, lparam) }
        }
    }

    pub fn start_hooks() -> LowLevelHooksGuard {
        let rules = Arc::new(SwallowRules::default());
        let rules_clone = Arc::clone(&rules);
        let (tx, rx) = mpsc::sync_channel::<HookEvent>(256);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let (tid_tx, tid_rx) = mpsc::sync_channel::<u32>(1);

        let join = std::thread::Builder::new()
            .name("gazedesk-ll-hooks".to_owned())
            .spawn(move || {
                // SAFETY: Current thread ID query.
                let tid = unsafe { GetCurrentThreadId() };
                HOOK_CTX.with(|slot| {
                    *slot.borrow_mut() = Some(HookThreadContext {
                        rules: rules_clone,
                        tx,
                    });
                });

                // SAFETY: Retrieves current process HINSTANCE for global LL hooks.
                let hmod = unsafe { GetModuleHandleW(None).ok() };
                let kbd_hook: Option<HHOOK> = unsafe {
                    SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(keyboard_hook_proc),
                        hmod.map(Into::into),
                        0,
                    )
                    .ok()
                };
                let mouse_hook: Option<HHOOK> = unsafe {
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hmod.map(Into::into), 0)
                        .ok()
                };

                if kbd_hook.is_none() || mouse_hook.is_none() {
                    tracing::warn!(
                        kbd_ok = kbd_hook.is_some(),
                        mouse_ok = mouse_hook.is_some(),
                        "low-level hook installation partial or failed"
                    );
                }

                let _ = tid_tx.try_send(tid);

                let mut msg = MSG::default();
                // SAFETY: Dedicated message loop servicing WH_KEYBOARD_LL / WH_MOUSE_LL.
                while !stop_clone.load(Ordering::Relaxed)
                    && unsafe { GetMessageW(&mut msg, None, 0, 0).as_bool() }
                {}

                if let Some(h) = kbd_hook {
                    // SAFETY: Valid HHOOK created on this thread.
                    unsafe {
                        let _ = UnhookWindowsHookEx(h);
                    }
                }
                if let Some(h) = mouse_hook {
                    // SAFETY: Valid HHOOK created on this thread.
                    unsafe {
                        let _ = UnhookWindowsHookEx(h);
                    }
                }
                HOOK_CTX.with(|slot| {
                    *slot.borrow_mut() = None;
                });
            })
            .ok();

        let thread_id = tid_rx.recv().unwrap_or(0);
        LowLevelHooksGuard {
            rules,
            rx,
            stop_flag,
            thread_id,
            join,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazedesk_core::config::{SwitchInputSpec, SwitchInputs};

    #[test]
    fn swallow_rules_match_keys_and_respect_capture_mode() {
        let rules = SwallowRules::default();
        let cfg = SwitchesConfig {
            inputs: SwitchInputs {
                a: SwitchInputSpec {
                    input_type: SwitchInputType::Key,
                    key: "F13".to_owned(),
                    device: "any".to_owned(),
                },
                b: Some(SwitchInputSpec {
                    input_type: SwitchInputType::Mouse,
                    key: "X1".to_owned(),
                    device: "any".to_owned(),
                }),
            },
            swallow: true,
            ..Default::default()
        };
        rules.apply_config(&cfg);

        #[cfg(windows)]
        {
            let f13 = u32::from(crate::injector::virtual_key_from_name("F13").expect("F13 vk"));
            assert!(rules.should_swallow_vk(f13));
            assert!(!rules.should_swallow_vk(f13 + 1));
        }
        assert!(rules.should_swallow_mouse(HookMouseButton::X1));
        assert!(!rules.should_swallow_mouse(HookMouseButton::Left));

        rules.capture_mode.store(true, Ordering::Relaxed);
        assert!(!rules.should_swallow_mouse(HookMouseButton::X1));

        rules.capture_mode.store(false, Ordering::Relaxed);
        rules.paused.store(true, Ordering::Relaxed);
        assert!(!rules.should_swallow_mouse(HookMouseButton::X1));
        assert!(!rules.should_swallow_vk(0x5B)); // VK_LWIN never swallowed
        assert!(!rules.should_swallow_vk(0x73)); // VK_F4 never swallowed
    }
}
