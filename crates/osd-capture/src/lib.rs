use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageBuffer, Rgb};
use osd_core::{MonitorInfo, NormRect};
use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

/// In-memory raw RGB frame. Intentionally does NOT derive Serialize so raw frames
/// are never accidentally persisted to disk or logged.
pub struct CapturedFrame {
    pub timestamp_ms: u64,
    pub monitor: MonitorInfo,
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGB888 buffer (RAM only).
    pub rgb: Vec<u8>,
    pub redacted_windows: Vec<String>,
}

/// Result of comparing a new frame against the previous frame.
#[derive(Debug, Clone, Copy)]
pub struct DeltaStats {
    /// Fraction of 16x16 luma tiles that changed significantly [0.0, 1.0].
    pub dirty_ratio: f32,
    pub settled: bool,
    pub should_emit: bool,
}

/// Bounded in-RAM ring buffer + tile-luma delta gate + settle detector.
pub struct PerceptionRing {
    max_frames: usize,
    frames: VecDeque<CapturedFrame>,
    prev_tiles: Option<Vec<u8>>,
    quiet_since_ms: Option<u64>,
    last_emit_ms: u64,
    pub total_captured: u64,
    pub total_emitted: u64,
}

impl PerceptionRing {
    pub fn new(max_frames: usize) -> Self {
        Self {
            max_frames: max_frames.clamp(2, 12),
            frames: VecDeque::with_capacity(12),
            prev_tiles: None,
            quiet_since_ms: None,
            last_emit_ms: 0,
            total_captured: 0,
            total_emitted: 0,
        }
    }

    /// Push a captured frame into RAM and compute delta + settle state.
    pub fn push(&mut self, frame: CapturedFrame, dirty_threshold: f32, heartbeat_ms: u64) -> DeltaStats {
        let now = frame.timestamp_ms;
        let tiles = compute_luma_tiles(&frame.rgb, frame.width, frame.height, 16, 16);
        let dirty_ratio = match &self.prev_tiles {
            Some(prev) if prev.len() == tiles.len() => {
                let changed = prev
                    .iter()
                    .zip(tiles.iter())
                    .filter(|(a, b)| a.abs_diff(**b) > 10)
                    .count();
                changed as f32 / tiles.len().max(1) as f32
            }
            _ => 1.0,
        };

        let settled = if dirty_ratio < 0.015 {
            let start = *self.quiet_since_ms.get_or_insert(now);
            now.saturating_sub(start) >= 150
        } else {
            self.quiet_since_ms = None;
            false
        };

        let should_emit = dirty_ratio >= dirty_threshold
            || now.saturating_sub(self.last_emit_ms) >= heartbeat_ms
            || self.prev_tiles.is_none();

        if should_emit {
            self.last_emit_ms = now;
            self.total_emitted += 1;
        }
        self.total_captured += 1;
        self.prev_tiles = Some(tiles);

        if self.frames.len() >= self.max_frames {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);

        DeltaStats {
            dirty_ratio,
            settled,
            should_emit,
        }
    }

    pub fn latest(&self) -> Option<&CapturedFrame> {
        self.frames.back()
    }
}

/// Fast 16x16 grid average luma signature for zero-allocation-friendly delta gating.
pub fn compute_luma_tiles(rgb: &[u8], width: u32, height: u32, cols: u32, rows: u32) -> Vec<u8> {
    if width == 0 || height == 0 || rgb.len() < (width * height * 3) as usize {
        return vec![0; (cols * rows) as usize];
    }
    let mut out = vec![0u8; (cols * rows) as usize];
    let tile_w = (width / cols).max(1);
    let tile_h = (height / rows).max(1);
    for ty in 0..rows {
        for tx in 0..cols {
            let x0 = tx * tile_w;
            let y0 = ty * tile_h;
            let mut sum: u64 = 0;
            let mut count: u64 = 0;
            // Sample every 4th pixel for speed
            let mut y = y0;
            while y < (y0 + tile_h).min(height) {
                let mut x = x0;
                while x < (x0 + tile_w).min(width) {
                    let idx = ((y * width + x) * 3) as usize;
                    let r = rgb[idx] as u64;
                    let g = rgb[idx + 1] as u64;
                    let b = rgb[idx + 2] as u64;
                    sum += (r * 77 + g * 150 + b * 29) >> 8;
                    count += 1;
                    x += 4;
                }
                y += 4;
            }
            out[(ty * cols + tx) as usize] = if count > 0 { (sum / count) as u8 } else { 0 };
        }
    }
    out
}

/// Encode a frame (downscaled to max_width x max_height) to a base64 JPEG data string.
pub fn encode_frame_jpeg_base64(
    frame: &CapturedFrame,
    max_width: u32,
    max_height: u32,
    quality: u8,
) -> Result<(String, u32, u32)> {
    let img: ImageBuffer<Rgb<u8>, _> =
        ImageBuffer::from_raw(frame.width, frame.height, frame.rgb.clone())
            .ok_or_else(|| anyhow::anyhow!("Invalid RGB buffer dimensions"))?;
    let dyn_img = DynamicImage::ImageRgb8(img);
    let resized = if frame.width > max_width || frame.height > max_height {
        dyn_img.resize(max_width, max_height, image::imageops::FilterType::Triangle)
    } else {
        dyn_img
    };
    let w = resized.width();
    let h = resized.height();
    let mut bytes = Vec::with_capacity(64 * 1024);
    let mut enc = JpegEncoder::new_with_quality(&mut bytes, quality.clamp(35, 95));
    enc.encode_image(&resized)?;
    Ok((STANDARD.encode(&bytes), w, h))
}

/// Crop a normalized [0, 1000] region from a frame and encode to high-res JPEG base64
/// for the Hands grounder or `zoom` action.
pub fn encode_crop_jpeg_base64(
    frame: &CapturedFrame,
    region: NormRect,
    max_dim: u32,
    quality: u8,
) -> Result<(String, u32, u32)> {
    let img: ImageBuffer<Rgb<u8>, _> =
        ImageBuffer::from_raw(frame.width, frame.height, frame.rgb.clone())
            .ok_or_else(|| anyhow::anyhow!("Invalid RGB buffer"))?;
    let x1 = ((region.x1.clamp(0.0, 1000.0) / 1000.0) * frame.width as f64) as u32;
    let y1 = ((region.y1.clamp(0.0, 1000.0) / 1000.0) * frame.height as f64) as u32;
    let x2 = ((region.x2.clamp(0.0, 1000.0) / 1000.0) * frame.width as f64) as u32;
    let y2 = ((region.y2.clamp(0.0, 1000.0) / 1000.0) * frame.height as f64) as u32;
    let cw = x2.saturating_sub(x1).max(32).min(frame.width.saturating_sub(x1));
    let ch = y2.saturating_sub(y1).max(32).min(frame.height.saturating_sub(y1));
    let cropped = DynamicImage::ImageRgb8(img).crop_imm(x1, y1, cw, ch);
    let final_img = if cw > max_dim || ch > max_dim {
        cropped.resize(max_dim, max_dim, image::imageops::FilterType::CatmullRom)
    } else {
        cropped
    };
    let w = final_img.width();
    let h = final_img.height();
    let mut bytes = Vec::with_capacity(48 * 1024);
    let mut enc = JpegEncoder::new_with_quality(&mut bytes, quality.clamp(50, 95));
    enc.encode_image(&final_img)?;
    Ok((STANDARD.encode(&bytes), w, h))
}

pub trait ScreenCapturer: Send + Sync {
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>>;
    fn capture_primary(&self, sensitive_apps: &[String]) -> Result<CapturedFrame>;
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Apply OS-level capture exclusion to a native window handle so OpenSkyDive's
/// overlay is NEVER visible to the model.
#[cfg(windows)]
pub fn exclude_hwnd_from_capture(hwnd_raw: isize) -> Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
    };
    // SAFETY: hwnd_raw comes from Tauri's live window handle on Windows.
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn exclude_hwnd_from_capture(_hwnd_raw: isize) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
mod platform_win {
    use super::*;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        EnumDisplayMonitors, GetDC, GetDIBits, GetMonitorInfoW, ReleaseDC, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HMONITOR, MONITORINFO,
        SRCCOPY,
    };
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetSystemMetrics, GetWindowRect, GetWindowTextW, IsWindowVisible,
        SM_CXSCREEN, SM_CYSCREEN,
    };

    pub struct WindowsCapturer;

    impl WindowsCapturer {
        pub fn new() -> Self {
            // SAFETY: Setting Per-Monitor DPI awareness v2 is safe to invoke once at startup.
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            Self
        }
    }

    unsafe extern "system" fn enum_monitor_cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<MonitorInfo>);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcMonitor;
            let idx = (list.len() + 1) as u32;
            list.push(MonitorInfo {
                id: idx,
                name: format!("Display {}", idx),
                origin_x: r.left,
                origin_y: r.top,
                width_px: (r.right - r.left).max(1) as u32,
                height_px: (r.bottom - r.top).max(1) as u32,
                scale_factor: 1.0,
                is_primary: (info.dwFlags & 1) != 0,
            });
        }
        BOOL(1)
    }

    struct MaskSearch {
        patterns: Vec<String>,
        rects: Vec<(RECT, String)>,
    }

    unsafe extern "system" fn enum_window_mask_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut MaskSearch);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            let lower = title.to_lowercase();
            if state.patterns.iter().any(|p| !p.is_empty() && lower.contains(p)) {
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok() {
                    state.rects.push((r, title));
                }
            }
        }
        BOOL(1)
    }

    impl ScreenCapturer for WindowsCapturer {
        fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
            let mut list = Vec::new();
            // SAFETY: Passing pointer to stack Vec for the synchronous EnumDisplayMonitors call.
            unsafe {
                let _ = EnumDisplayMonitors(
                    HDC::default(),
                    None,
                    Some(enum_monitor_cb),
                    LPARAM(&mut list as *mut Vec<MonitorInfo> as isize),
                );
            }
            if list.is_empty() {
                let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as u32;
                let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as u32;
                list.push(MonitorInfo {
                    id: 1,
                    name: "Primary".into(),
                    origin_x: 0,
                    origin_y: 0,
                    width_px: w,
                    height_px: h,
                    scale_factor: 1.0,
                    is_primary: true,
                });
            }
            Ok(list)
        }

        fn capture_primary(&self, sensitive_apps: &[String]) -> Result<CapturedFrame> {
            let monitors = self.list_monitors()?;
            let mon = monitors
                .into_iter()
                .find(|m| m.is_primary)
                .unwrap_or(MonitorInfo {
                    id: 1,
                    name: "Primary".into(),
                    origin_x: 0,
                    origin_y: 0,
                    width_px: 1920,
                    height_px: 1080,
                    scale_factor: 1.0,
                    is_primary: true,
                });

            let w = mon.width_px as i32;
            let h = mon.height_px as i32;

            // SAFETY: Standard Win32 GDI desktop BitBlt into a memory DIB section, cleaned up before return.
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            unsafe {
                let screen_dc = GetDC(HWND::default());
                if screen_dc.is_invalid() {
                    anyhow::bail!("GetDC failed");
                }
                let mem_dc = CreateCompatibleDC(screen_dc);
                let bmp = CreateCompatibleBitmap(screen_dc, w, h);
                let old = SelectObject(mem_dc, bmp);

                let _ = BitBlt(mem_dc, 0, 0, w, h, screen_dc, mon.origin_x, mon.origin_y, SRCCOPY);

                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h, // top-down DIB
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };

                GetDIBits(
                    mem_dc,
                    bmp,
                    0,
                    h as u32,
                    Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );

                SelectObject(mem_dc, old);
                let _ = DeleteObject(bmp);
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(HWND::default(), screen_dc);
            }

            // Convert BGRA -> RGB
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for chunk in bgra.chunks_exact(4) {
                rgb.push(chunk[2]);
                rgb.push(chunk[1]);
                rgb.push(chunk[0]);
            }

            // Redact sensitive windows directly in RAM before any model sees the frame
            let mut redacted_windows = Vec::new();
            if !sensitive_apps.is_empty() {
                let mut search = MaskSearch {
                    patterns: sensitive_apps.iter().map(|s| s.to_lowercase()).collect(),
                    rects: Vec::new(),
                };
                unsafe {
                    let _ = EnumWindows(
                        Some(enum_window_mask_cb),
                        LPARAM(&mut search as *mut MaskSearch as isize),
                    );
                }
                for (r, title) in search.rects {
                    let x0 = (r.left - mon.origin_x).clamp(0, w) as u32;
                    let y0 = (r.top - mon.origin_y).clamp(0, h) as u32;
                    let x1 = (r.right - mon.origin_x).clamp(0, w) as u32;
                    let y1 = (r.bottom - mon.origin_y).clamp(0, h) as u32;
                    if x1 > x0 && y1 > y0 {
                        for y in y0..y1 {
                            let row_start = ((y * mon.width_px + x0) * 3) as usize;
                            let row_end = ((y * mon.width_px + x1) * 3) as usize;
                            if row_end <= rgb.len() {
                                rgb[row_start..row_end].fill(0);
                            }
                        }
                        redacted_windows.push(title);
                    }
                }
            }

            Ok(CapturedFrame {
                timestamp_ms: now_ms(),
                monitor: mon.clone(),
                width: mon.width_px,
                height: mon.height_px,
                rgb,
                redacted_windows,
            })
        }
    }
}

#[cfg(not(windows))]
mod platform_stub {
    use super::*;
    pub struct StubCapturer;
    impl StubCapturer {
        pub fn new() -> Self {
            Self
        }
    }
    impl ScreenCapturer for StubCapturer {
        fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
            Ok(vec![MonitorInfo {
                id: 1,
                name: "Primary".into(),
                origin_x: 0,
                origin_y: 0,
                width_px: 1280,
                height_px: 720,
                scale_factor: 1.0,
                is_primary: true,
            }])
        }
        fn capture_primary(&self, _sensitive_apps: &[String]) -> Result<CapturedFrame> {
            let mon = self.list_monitors()?.remove(0);
            Ok(CapturedFrame {
                timestamp_ms: now_ms(),
                monitor: mon,
                width: 1280,
                height: 720,
                rgb: vec![18; 1280 * 720 * 3],
                redacted_windows: Vec::new(),
            })
        }
    }
}

pub fn create_capturer() -> Box<dyn ScreenCapturer> {
    #[cfg(windows)]
    {
        Box::new(platform_win::WindowsCapturer::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(platform_stub::StubCapturer::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_frame(ts: u64, val: u8) -> CapturedFrame {
        CapturedFrame {
            timestamp_ms: ts,
            monitor: MonitorInfo {
                id: 1,
                name: "Test".into(),
                origin_x: 0,
                origin_y: 0,
                width_px: 160,
                height_px: 160,
                scale_factor: 1.0,
                is_primary: true,
            },
            width: 160,
            height: 160,
            rgb: vec![val; 160 * 160 * 3],
            redacted_windows: Vec::new(),
        }
    }

    #[test]
    fn delta_gate_suppresses_identical_frames_and_detects_settle() {
        let mut ring = PerceptionRing::new(5);
        let d1 = ring.push(synthetic_frame(1000, 30), 0.05, 1500);
        assert!(d1.should_emit);
        let d2 = ring.push(synthetic_frame(1050, 30), 0.05, 1500);
        assert!(!d2.should_emit);
        assert_eq!(d2.dirty_ratio, 0.0);
        let d3 = ring.push(synthetic_frame(1250, 30), 0.05, 1500);
        assert!(d3.settled);
        let d4 = ring.push(synthetic_frame(1300, 220), 0.05, 1500);
        assert!(d4.should_emit);
        assert!(d4.dirty_ratio > 0.9);
    }
}
