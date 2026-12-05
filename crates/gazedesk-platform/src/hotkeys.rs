use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

#[derive(Debug)]
pub struct PanicHotkeyGuard {
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Default for PanicHotkeyGuard {
    fn default() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            #[cfg(windows)]
            thread_id: 0,
            join: None,
        }
    }
}

impl PanicHotkeyGuard {
    #[must_use]
    pub fn start<F>(hotkey: &str, on_panic_hotkey: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        #[cfg(windows)]
        {
            win_impl::start_win(hotkey, on_panic_hotkey)
        }
        #[cfg(not(windows))]
        {
            let _ = (hotkey, on_panic_hotkey);
            Self::default()
        }
    }
}

impl Drop for PanicHotkeyGuard {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        if self.thread_id != 0 {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            // SAFETY: Posting WM_QUIT to our own hotkey thread ID wakes GetMessageW cleanly.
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
    use std::sync::mpsc;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        MOD_SHIFT, MOD_WIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    use super::*;
    use crate::injector::virtual_key_from_name;

    const PANIC_HOTKEY_ID: i32 = 0x475A;

    fn parse_hotkey(spec: &str) -> (HOT_KEY_MODIFIERS, u32) {
        let mut mods = MOD_NOREPEAT;
        let mut vk: Option<u32> = None;
        for part in spec.split('+') {
            let token = part.trim();
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods |= MOD_CONTROL,
                "alt" | "menu" => mods |= MOD_ALT,
                "shift" => mods |= MOD_SHIFT,
                "win" | "meta" | "super" => mods |= MOD_WIN,
                _ => {
                    if let Some(code) = virtual_key_from_name(token) {
                        vk = Some(u32::from(code));
                    }
                }
            }
        }
        let final_vk = vk.unwrap_or(u32::from(b'G'));
        if (mods & (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN)) == HOT_KEY_MODIFIERS(0) {
            mods |= MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        }
        (mods, final_vk)
    }

    pub fn start_win<F>(hotkey: &str, on_panic_hotkey: F) -> PanicHotkeyGuard
    where
        F: Fn() + Send + 'static,
    {
        let (mods, vk) = parse_hotkey(hotkey);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let (tx, rx) = mpsc::sync_channel::<u32>(1);

        let join = std::thread::Builder::new()
            .name("gazedesk-panic-hotkey".to_owned())
            .spawn(move || {
                // SAFETY: Pure OS thread ID query.
                let tid = unsafe { GetCurrentThreadId() };
                // SAFETY: Registers global hotkey on this dedicated message-loop thread.
                let reg_res =
                    unsafe { RegisterHotKey(Some(HWND::default()), PANIC_HOTKEY_ID, mods, vk) };
                if let Err(err) = reg_res {
                    tracing::warn!(?err, "RegisterHotKey failed for panic hotkey");
                } else {
                    tracing::info!(vk, "panic hotkey registered");
                }
                let _ = tx.try_send(tid);

                let mut msg = MSG::default();
                // SAFETY: Standard Win32 GetMessageW loop on thread's own queue.
                while !stop_clone.load(Ordering::Relaxed)
                    && unsafe { GetMessageW(&mut msg, None, 0, 0).as_bool() }
                {
                    if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == PANIC_HOTKEY_ID {
                        tracing::warn!("panic hotkey triggered");
                        on_panic_hotkey();
                    }
                }

                // SAFETY: Balanced unregister on the same thread that registered the hotkey.
                unsafe {
                    let _ = UnregisterHotKey(Some(HWND::default()), PANIC_HOTKEY_ID);
                }
            })
            .ok();

        let thread_id = rx.recv().unwrap_or(0);
        PanicHotkeyGuard {
            stop_flag,
            thread_id,
            join,
        }
    }
}
