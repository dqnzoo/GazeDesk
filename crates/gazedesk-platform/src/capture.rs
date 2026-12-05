use base64::Engine;
use gazedesk_core::traits::PlatformError;
use gazedesk_core::types::MagnifierFrame;

#[must_use]
pub fn capture_region_stub(
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
) -> MagnifierFrame {
    let encoded = base64::engine::general_purpose::STANDARD.encode([]);
    MagnifierFrame {
        origin_x,
        origin_y,
        width,
        height,
        scale: 2.0,
        rgba_base64: encoded,
    }
}

pub fn capture_screen_region(
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
    scale: f32,
    exclude_hwnd: Option<isize>,
) -> Result<MagnifierFrame, PlatformError> {
    if width == 0 || height == 0 {
        return Err(PlatformError::InvalidAction(
            "magnifier capture dimensions must be non-zero".to_owned(),
        ));
    }
    let width = width.min(2048);
    let height = height.min(2048);

    #[cfg(windows)]
    {
        if let Some(hwnd) = exclude_hwnd {
            let _ = crate::window_styles::set_exclude_from_capture(hwnd, true);
        }
        win_impl::capture_win(origin_x, origin_y, width, height, scale)
    }

    #[cfg(not(windows))]
    {
        let _ = exclude_hwnd;
        let pixel_bytes = vec![0u8; (width as usize) * (height as usize) * 4];
        let rgba_base64 = base64::engine::general_purpose::STANDARD.encode(&pixel_bytes);
        Ok(MagnifierFrame {
            origin_x,
            origin_y,
            width,
            height,
            scale,
            rgba_base64,
        })
    }
}

#[cfg(windows)]
mod win_impl {
    use core::ffi::c_void;
    use core::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP,
        HDC, HGDIOBJ, SRCCOPY,
    };

    use super::*;

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: Releases screen DC acquired via GetDC(None).
                unsafe {
                    let _ = ReleaseDC(None, self.0);
                }
            }
        }
    }

    struct MemDcGuard(HDC);
    impl Drop for MemDcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: Deletes compatible memory DC created via CreateCompatibleDC.
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: Deletes DIB bitmap created via CreateDIBSection.
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(self.0 .0));
                }
            }
        }
    }

    pub fn capture_win(
        origin_x: i32,
        origin_y: i32,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<MagnifierFrame, PlatformError> {
        // SAFETY: Acquires virtual desktop screen DC.
        let screen_dc = unsafe { GetDC(None) };
        if screen_dc.is_invalid() {
            return Err(PlatformError::Unavailable("GetDC(None) failed".to_owned()));
        }
        let _screen_guard = DcGuard(screen_dc);

        // SAFETY: Creates memory DC compatible with screen DC.
        let mem_dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
        if mem_dc.is_invalid() {
            return Err(PlatformError::Unavailable(
                "CreateCompatibleDC failed".to_owned(),
            ));
        }
        let _mem_guard = MemDcGuard(mem_dc);

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // Top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut c_void = core::ptr::null_mut();
        // SAFETY: Allocates top-down 32-bit DIB section owned by `hbitmap`.
        let hbitmap = unsafe {
            CreateDIBSection(
                Some(screen_dc),
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                None,
                0,
            )
        }
        .map_err(|e| PlatformError::Unavailable(format!("CreateDIBSection failed: {e}")))?;
        let _bmp_guard = BitmapGuard(hbitmap);

        if bits_ptr.is_null() {
            return Err(PlatformError::Unavailable(
                "CreateDIBSection returned null pixel buffer".to_owned(),
            ));
        }

        // SAFETY: Selects DIB into memory DC and restores old GDI object before drop.
        let old_obj = unsafe { SelectObject(mem_dc, HGDIOBJ(hbitmap.0)) };
        let mut blt_res = unsafe {
            BitBlt(
                mem_dc,
                0,
                0,
                width as i32,
                height as i32,
                Some(screen_dc),
                origin_x,
                origin_y,
                SRCCOPY | CAPTUREBLT,
            )
        };
        if blt_res.is_err() {
            // Fallback without CAPTUREBLT if desktop composition restricts layered capture.
            blt_res = unsafe {
                BitBlt(
                    mem_dc,
                    0,
                    0,
                    width as i32,
                    height as i32,
                    Some(screen_dc),
                    origin_x,
                    origin_y,
                    SRCCOPY,
                )
            };
        }
        unsafe {
            let _ = SelectObject(mem_dc, old_obj);
        }
        blt_res.map_err(|e| PlatformError::Unavailable(format!("BitBlt failed: {e}")))?;

        let byte_len = (width as usize) * (height as usize) * 4;
        // SAFETY: `bits_ptr` points to `width * height * 4` bytes of valid DIB memory while `hbitmap` is alive.
        let bgra = unsafe { core::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len) };
        let mut rgba = Vec::with_capacity(byte_len);
        for px in bgra.chunks_exact(4) {
            rgba.push(px[2]); // R
            rgba.push(px[1]); // G
            rgba.push(px[0]); // B
            rgba.push(255); // Opaque A
        }

        let rgba_base64 = base64::engine::general_purpose::STANDARD.encode(&rgba);
        Ok(MagnifierFrame {
            origin_x,
            origin_y,
            width,
            height,
            scale,
            rgba_base64,
        })
    }
}
