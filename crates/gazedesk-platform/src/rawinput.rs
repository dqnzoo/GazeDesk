use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Instant;

use gazedesk_core::config::{SwitchInputSpec, SwitchInputType, SwitchInputs};
use gazedesk_core::traits::SwitchSource;
use gazedesk_core::types::{SwitchCapturedEvent, SwitchEvent, SwitchId};
use std::sync::RwLock;

#[derive(Debug)]
pub struct WinSwitchSource {
    rx: mpsc::Receiver<SwitchEvent>,
    capture_rx: mpsc::Receiver<SwitchCapturedEvent>,
    capture_active: Arc<AtomicBool>,
    inputs: Arc<RwLock<SwitchInputs>>,
    connected_devices: Arc<RwLock<Vec<String>>>,
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

pub type WinRawInputSwitches = WinSwitchSource;

impl Default for WinSwitchSource {
    fn default() -> Self {
        Self::new()
    }
}

impl WinSwitchSource {
    #[must_use]
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            win_impl::start_raw_input()
        }
        #[cfg(not(windows))]
        {
            let (_tx, rx) = mpsc::sync_channel(32);
            let (_ctx, capture_rx) = mpsc::sync_channel(16);
            Self {
                rx,
                capture_rx,
                capture_active: Arc::new(AtomicBool::new(false)),
                inputs: Arc::new(RwLock::new(SwitchInputs::default())),
                connected_devices: Arc::new(RwLock::new(Vec::new())),
                stop_flag: Arc::new(AtomicBool::new(false)),
                join: None,
            }
        }
    }

    pub fn update_inputs(&self, inputs: SwitchInputs) {
        if let Ok(mut guard) = self.inputs.write() {
            *guard = inputs;
        }
    }

    pub fn set_capture_active(&self, active: bool) {
        self.capture_active.store(active, Ordering::SeqCst);
        if !active {
            while self.capture_rx.try_recv().is_ok() {}
        }
    }

    pub fn poll_captured(&self) -> Option<SwitchCapturedEvent> {
        let mut latest = None;
        while let Ok(ev) = self.capture_rx.try_recv() {
            latest = Some(ev);
        }
        latest
    }

    #[must_use]
    pub fn capture_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.capture_active)
    }
}

impl SwitchSource for WinSwitchSource {
    fn poll_events(&mut self) -> Vec<SwitchEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }

    fn is_connected(&self, id: SwitchId) -> bool {
        let Ok(inputs) = self.inputs.read() else {
            return true;
        };
        let spec: Option<&SwitchInputSpec> = match id {
            SwitchId::A => Some(&inputs.a),
            SwitchId::B => inputs.b.as_ref(),
        };
        let Some(spec) = spec else {
            return false;
        };
        if spec.device.eq_ignore_ascii_case("any") || spec.device.is_empty() {
            return true;
        }
        self.connected_devices
            .read()
            .map(|devs| devs.iter().any(|d| d == &spec.device))
            .unwrap_or(true)
    }
}

impl Drop for WinSwitchSource {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        if self.thread_id != 0 {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            // SAFETY: Wakes the Raw Input thread's GetMessageW loop for clean shutdown.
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
    use core::mem::size_of;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_0, VK_9, VK_A, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11,
        VK_F12, VK_F13, VK_F14, VK_F15, VK_F16, VK_F17, VK_F18, VK_F19, VK_F2, VK_F20, VK_F21,
        VK_F22, VK_F23, VK_F24, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME,
        VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_NEXT, VK_PRIOR, VK_RCONTROL,
        VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_SPACE, VK_TAB, VK_UP, VK_Z,
    };
    use windows::Win32::UI::Input::{
        GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices,
        HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_INPUTSINK,
        RIDI_DEVICENAME, RID_INPUT, RIM_TYPEHID, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetMessageW, RegisterClassExW,
        HWND_MESSAGE, MSG, RI_KEY_BREAK, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP,
        RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP, RI_MOUSE_LEFT_BUTTON_DOWN,
        RI_MOUSE_LEFT_BUTTON_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP,
        RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP, WINDOW_EX_STYLE, WINDOW_STYLE,
        WM_INPUT, WNDCLASSEXW,
    };

    use super::*;
    use crate::injector::GAZEDESK_EXTRA_INFO;

    struct RawInputThreadCtx {
        origin: Instant,
        tx: mpsc::SyncSender<SwitchEvent>,
        capture_tx: mpsc::SyncSender<SwitchCapturedEvent>,
        capture_active: Arc<AtomicBool>,
        inputs: Arc<RwLock<SwitchInputs>>,
        device_names: HashMap<isize, String>,
        switch_down: [bool; 2],
    }

    thread_local! {
        static RAW_CTX: RefCell<Option<RawInputThreadCtx>> = const { RefCell::new(None) };
    }

    fn vk_to_name(vk: u16) -> String {
        use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
        let k = VIRTUAL_KEY(vk);
        match k {
            VK_F1 => "F1",
            VK_F2 => "F2",
            VK_F3 => "F3",
            VK_F4 => "F4",
            VK_F5 => "F5",
            VK_F6 => "F6",
            VK_F7 => "F7",
            VK_F8 => "F8",
            VK_F9 => "F9",
            VK_F10 => "F10",
            VK_F11 => "F11",
            VK_F12 => "F12",
            VK_F13 => "F13",
            VK_F14 => "F14",
            VK_F15 => "F15",
            VK_F16 => "F16",
            VK_F17 => "F17",
            VK_F18 => "F18",
            VK_F19 => "F19",
            VK_F20 => "F20",
            VK_F21 => "F21",
            VK_F22 => "F22",
            VK_F23 => "F23",
            VK_F24 => "F24",
            VK_SPACE => "Space",
            VK_RETURN => "Enter",
            VK_TAB => "Tab",
            VK_BACK => "Backspace",
            VK_ESCAPE => "Escape",
            VK_INSERT => "Insert",
            VK_DELETE => "Delete",
            VK_HOME => "Home",
            VK_END => "End",
            VK_PRIOR => "PageUp",
            VK_NEXT => "PageDown",
            VK_LEFT => "Left",
            VK_RIGHT => "Right",
            VK_UP => "Up",
            VK_DOWN => "Down",
            VK_LSHIFT | VK_RSHIFT => "Shift",
            VK_LCONTROL | VK_RCONTROL => "Ctrl",
            VK_LMENU | VK_RMENU => "Alt",
            _ if (VK_A.0..=VK_Z.0).contains(&vk) => {
                let ch = (b'A' + (vk - VK_A.0) as u8) as char;
                return ch.to_string();
            }
            _ if (VK_0.0..=VK_9.0).contains(&vk) => {
                let ch = (b'0' + (vk - VK_0.0) as u8) as char;
                return ch.to_string();
            }
            _ => return format!("VK_{vk}"),
        }
        .to_owned()
    }

    fn resolve_device_id(cache: &mut HashMap<isize, String>, handle: HANDLE) -> String {
        let key = handle.0 as isize;
        if let Some(existing) = cache.get(&key) {
            return existing.clone();
        }
        let mut char_count: u32 = 0;
        // SAFETY: Queries required buffer size for RIDI_DEVICENAME.
        unsafe {
            let _ = GetRawInputDeviceInfoW(Some(handle), RIDI_DEVICENAME, None, &mut char_count);
        }
        let resolved = if char_count > 0 && char_count < 2048 {
            let mut buf = vec![0u16; char_count as usize];
            let mut size = char_count;
            // SAFETY: Buffer has `char_count` u16 elements.
            let got = unsafe {
                GetRawInputDeviceInfoW(
                    Some(handle),
                    RIDI_DEVICENAME,
                    Some(buf.as_mut_ptr().cast()),
                    &mut size,
                )
            };
            if got != u32::MAX && got > 0 {
                let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                String::from_utf16_lossy(&buf[..nul])
            } else {
                format!("dev:0x{key:x}")
            }
        } else {
            format!("dev:0x{key:x}")
        };
        cache.insert(key, resolved.clone());
        resolved
    }

    fn enumerate_device_names() -> Vec<String> {
        let mut count: u32 = 0;
        let stride = size_of::<RAWINPUTDEVICELIST>() as u32;
        // SAFETY: Queries number of raw input devices.
        let res = unsafe { GetRawInputDeviceList(None, &mut count, stride) };
        if res == u32::MAX || count == 0 {
            return Vec::new();
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        // SAFETY: `list` has `count` slots.
        let got = unsafe { GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, stride) };
        if got == u32::MAX {
            return Vec::new();
        }
        let mut cache = HashMap::new();
        list.into_iter()
            .take(got as usize)
            .map(|entry| resolve_device_id(&mut cache, entry.hDevice))
            .collect()
    }

    fn matches_spec(
        spec: &SwitchInputSpec,
        source_type: SwitchInputType,
        key_name: &str,
        device_id: &str,
    ) -> bool {
        if spec.input_type != source_type {
            return false;
        }
        if !spec.key.eq_ignore_ascii_case(key_name) {
            return false;
        }
        spec.device.eq_ignore_ascii_case("any")
            || spec.device.is_empty()
            || spec.device == device_id
    }

    fn dispatch_matched_event(
        ctx: &mut RawInputThreadCtx,
        source_type: SwitchInputType,
        source_label: &str,
        key_name: &str,
        device_id: &str,
        down: bool,
    ) {
        if ctx.capture_active.load(Ordering::Relaxed) && down {
            let _ = ctx.capture_tx.try_send(SwitchCapturedEvent {
                source_type: source_label.to_owned(),
                key_or_button: key_name.to_owned(),
                device_id: device_id.to_owned(),
            });
            return;
        }

        let inputs_snapshot = match ctx.inputs.read() {
            Ok(g) => g.clone(),
            Err(_) => return,
        };
        let now = ctx.origin.elapsed().as_secs_f64();

        if matches_spec(&inputs_snapshot.a, source_type, key_name, device_id)
            && ctx.switch_down[0] != down
        {
            ctx.switch_down[0] = down;
            let _ = ctx.tx.try_send(SwitchEvent {
                t: now,
                id: SwitchId::A,
                down,
            });
        }
        if let Some(spec_b) = &inputs_snapshot.b {
            if matches_spec(spec_b, source_type, key_name, device_id) && ctx.switch_down[1] != down
            {
                ctx.switch_down[1] = down;
                let _ = ctx.tx.try_send(SwitchEvent {
                    t: now,
                    id: SwitchId::B,
                    down,
                });
            }
        }
    }

    unsafe extern "system" fn raw_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg != WM_INPUT {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }

        let mut size: u32 = 0;
        let header_size = size_of::<RAWINPUTHEADER>() as u32;
        let hraw = HRAWINPUT(lparam.0 as *mut core::ffi::c_void);
        // SAFETY: Query required RAWINPUT byte size.
        let r = unsafe { GetRawInputData(hraw, RID_INPUT, None, &mut size, header_size) };
        if r == u32::MAX || size == 0 || size > 4096 {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }

        let mut buf = vec![0u8; size as usize];
        // SAFETY: Buffer has exact `size` bytes requested by GetRawInputData.
        let copied = unsafe {
            GetRawInputData(
                hraw,
                RID_INPUT,
                Some(buf.as_mut_ptr().cast()),
                &mut size,
                header_size,
            )
        };
        if copied == u32::MAX || (copied as usize) < size_of::<RAWINPUTHEADER>() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }

        // SAFETY: RAWINPUT struct starts at buffer[0] and `copied >= size_of::<RAWINPUTHEADER>()`.
        let raw = unsafe { &*(buf.as_ptr().cast::<RAWINPUT>()) };
        if raw.header.hDevice.is_invalid() || raw.header.hDevice.0.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }

        RAW_CTX.with(|slot| {
            let mut guard = slot.borrow_mut();
            let Some(ctx) = guard.as_mut() else {
                return;
            };
            let device_id = resolve_device_id(&mut ctx.device_names, raw.header.hDevice);

            match raw.header.dwType {
                t if t == RIM_TYPEKEYBOARD.0 => {
                    // SAFETY: `dwType == RIM_TYPEKEYBOARD` selects `data.keyboard`.
                    let kb = unsafe { raw.data.keyboard };
                    if kb.ExtraInformation == GAZEDESK_EXTRA_INFO as u32 {
                        return;
                    }
                    let down = (u32::from(kb.Flags) & RI_KEY_BREAK) == 0;
                    let key_name = vk_to_name(kb.VKey);
                    dispatch_matched_event(
                        ctx,
                        SwitchInputType::Key,
                        "key",
                        &key_name,
                        &device_id,
                        down,
                    );
                }
                t if t == RIM_TYPEMOUSE.0 => {
                    // SAFETY: `dwType == RIM_TYPEMOUSE` selects `data.mouse`.
                    let mouse = unsafe { raw.data.mouse };
                    if mouse.ulExtraInformation == GAZEDESK_EXTRA_INFO as u32 {
                        return;
                    }
                    let flags = unsafe { u32::from(mouse.Anonymous.Anonymous.usButtonFlags) };
                    let checks = [
                        (RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP, "Left"),
                        (
                            RI_MOUSE_RIGHT_BUTTON_DOWN,
                            RI_MOUSE_RIGHT_BUTTON_UP,
                            "Right",
                        ),
                        (
                            RI_MOUSE_MIDDLE_BUTTON_DOWN,
                            RI_MOUSE_MIDDLE_BUTTON_UP,
                            "Middle",
                        ),
                        (RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, "X1"),
                        (RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP, "X2"),
                    ];
                    for (down_flag, up_flag, name) in checks {
                        if (flags & down_flag) != 0 {
                            dispatch_matched_event(
                                ctx,
                                SwitchInputType::Mouse,
                                "mouse",
                                name,
                                &device_id,
                                true,
                            );
                        }
                        if (flags & up_flag) != 0 {
                            dispatch_matched_event(
                                ctx,
                                SwitchInputType::Mouse,
                                "mouse",
                                name,
                                &device_id,
                                false,
                            );
                        }
                    }
                }
                t if t == RIM_TYPEHID.0 => {
                    // SAFETY: `dwType == RIM_TYPEHID` selects `data.hid`.
                    let hid = unsafe { &raw.data.hid };
                    let count = hid.dwCount as usize;
                    let sz = hid.dwSizeHid as usize;
                    if count > 0 && sz > 0 {
                        let data_offset = size_of::<RAWINPUTHEADER>() + 8;
                        if buf.len() > data_offset {
                            let active = buf[data_offset..].iter().any(|&b| b != 0);
                            dispatch_matched_event(
                                ctx,
                                SwitchInputType::Hid,
                                "hid",
                                "Button1",
                                &device_id,
                                active,
                            );
                        }
                    }
                }
                _ => {}
            }
        });

        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub fn start_raw_input() -> WinSwitchSource {
        let (tx, rx) = mpsc::sync_channel::<SwitchEvent>(256);
        let (capture_tx, capture_rx) = mpsc::sync_channel::<SwitchCapturedEvent>(32);
        let capture_active = Arc::new(AtomicBool::new(false));
        let capture_clone = Arc::clone(&capture_active);
        let inputs = Arc::new(RwLock::new(SwitchInputs::default()));
        let inputs_clone = Arc::clone(&inputs);
        let connected_devices = Arc::new(RwLock::new(enumerate_device_names()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let (tid_tx, tid_rx) = mpsc::sync_channel::<u32>(1);

        let join = std::thread::Builder::new()
            .name("gazedesk-rawinput".to_owned())
            .spawn(move || {
                // SAFETY: Pure thread ID query.
                let tid = unsafe { GetCurrentThreadId() };
                RAW_CTX.with(|slot| {
                    *slot.borrow_mut() = Some(RawInputThreadCtx {
                        origin: Instant::now(),
                        tx,
                        capture_tx,
                        capture_active: capture_clone,
                        inputs: inputs_clone,
                        device_names: HashMap::new(),
                        switch_down: [false, false],
                    });
                });

                let class_name: PCWSTR = w!("GazeDeskRawInputSink");
                // SAFETY: Current process HINSTANCE.
                let hmod = unsafe { GetModuleHandleW(None).unwrap_or_default() };
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(raw_wnd_proc),
                    hInstance: hmod.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                // SAFETY: Valid WNDCLASSEXW struct.
                unsafe {
                    let _ = RegisterClassExW(&wc);
                }

                // SAFETY: Creates message-only window (`HWND_MESSAGE`) for Raw Input sink.
                let hwnd = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        class_name,
                        w!("GazeDeskRawInput"),
                        WINDOW_STYLE(0),
                        0,
                        0,
                        0,
                        0,
                        Some(HWND_MESSAGE),
                        None,
                        Some(hmod.into()),
                        None,
                    )
                };

                if let Ok(hwnd) = hwnd {
                    let devices = [
                        RAWINPUTDEVICE {
                            usUsagePage: 0x01,
                            usUsage: 0x06, // Keyboard
                            dwFlags: RIDEV_INPUTSINK,
                            hwndTarget: hwnd,
                        },
                        RAWINPUTDEVICE {
                            usUsagePage: 0x01,
                            usUsage: 0x02, // Mouse
                            dwFlags: RIDEV_INPUTSINK,
                            hwndTarget: hwnd,
                        },
                        RAWINPUTDEVICE {
                            usUsagePage: 0x01,
                            usUsage: 0x05, // Gamepad
                            dwFlags: RIDEV_INPUTSINK,
                            hwndTarget: hwnd,
                        },
                        RAWINPUTDEVICE {
                            usUsagePage: 0x01,
                            usUsage: 0x04, // Joystick
                            dwFlags: RIDEV_INPUTSINK,
                            hwndTarget: hwnd,
                        },
                    ];
                    // SAFETY: Registers Raw Input devices targeting our message-only window.
                    let reg = unsafe {
                        RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32)
                    };
                    if let Err(err) = reg {
                        tracing::warn!(?err, "RegisterRawInputDevices failed");
                    }

                    let _ = tid_tx.try_send(tid);

                    let mut msg = MSG::default();
                    // SAFETY: Standard Win32 message loop for Raw Input sink.
                    while !stop_clone.load(Ordering::Relaxed)
                        && unsafe { GetMessageW(&mut msg, None, 0, 0).as_bool() }
                    {
                    }

                    // SAFETY: Destroys message-only window owned by this thread.
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                } else {
                    tracing::warn!("CreateWindowExW(HWND_MESSAGE) failed for Raw Input");
                    let _ = tid_tx.try_send(tid);
                }

                RAW_CTX.with(|slot| {
                    *slot.borrow_mut() = None;
                });
            })
            .ok();

        let thread_id = tid_rx.recv().unwrap_or(0);
        WinSwitchSource {
            rx,
            capture_rx,
            capture_active,
            inputs,
            connected_devices,
            stop_flag,
            thread_id,
            join,
        }
    }
}
