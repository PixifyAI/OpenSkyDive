use anyhow::Result;
use osd_core::{CursorSpeed, PhysicalPoint};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreemptReason {
    PhysicalMouse,
    PhysicalKeyboard,
    DoubleEscapeKill,
}

/// Shared hardware-level preemption controller ("Human Always Wins").
/// Checked before every single injected Win32 event and between every Bezier interpolation step.
#[derive(Clone)]
pub struct PreemptController {
    agent_acting: Arc<AtomicBool>,
    preempted: Arc<AtomicBool>,
    killed: Arc<AtomicBool>,
    last_override_us: Arc<AtomicU64>,
}

impl PreemptController {
    pub fn new() -> Self {
        Self {
            agent_acting: Arc::new(AtomicBool::new(false)),
            preempted: Arc::new(AtomicBool::new(false)),
            killed: Arc::new(AtomicBool::new(false)),
            last_override_us: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn begin_agent_run(&self) {
        self.preempted.store(false, Ordering::SeqCst);
        self.killed.store(false, Ordering::SeqCst);
        self.agent_acting.store(true, Ordering::SeqCst);
    }

    pub fn end_agent_run(&self) {
        self.agent_acting.store(false, Ordering::SeqCst);
    }

    pub fn is_acting(&self) -> bool {
        self.agent_acting.load(Ordering::Acquire)
    }

    pub fn is_preempted(&self) -> bool {
        self.preempted.load(Ordering::Acquire) || self.killed.load(Ordering::Acquire)
    }

    pub fn is_killed(&self) -> bool {
        self.killed.load(Ordering::Acquire)
    }

    pub fn trigger_preempt(&self, reason: PreemptReason) {
        let start = Instant::now();
        self.preempted.store(true, Ordering::SeqCst);
        if reason == PreemptReason::DoubleEscapeKill {
            self.killed.store(true, Ordering::SeqCst);
        }
        self.agent_acting.store(false, Ordering::SeqCst);
        self.last_override_us
            .store(start.elapsed().as_micros().max(1) as u64, Ordering::Relaxed);
    }

    pub fn clear(&self) {
        self.preempted.store(false, Ordering::SeqCst);
        self.killed.store(false, Ordering::SeqCst);
    }

    pub fn last_override_ms(&self) -> Option<u64> {
        let us = self.last_override_us.load(Ordering::Relaxed);
        if us == 0 {
            None
        } else {
            Some((us / 1000).max(1))
        }
    }
}

impl Default for PreemptController {
    fn default() -> Self {
        Self::new()
    }
}

/// Callback invoked for each cursor animation step so the overlay can draw the Ghost Cursor.
pub type GhostCursorCallback = Arc<dyn Fn(PhysicalPoint, bool) + Send + Sync>;

pub trait InputDriver: Send + Sync {
    fn cursor_position(&self) -> Result<PhysicalPoint>;
    fn move_cursor(
        &self,
        to: PhysicalPoint,
        speed: CursorSpeed,
        preempt: &PreemptController,
        on_step: Option<&GhostCursorCallback>,
    ) -> Result<bool>;
    fn click(
        &self,
        at: PhysicalPoint,
        button: &str,
        count: u8,
        speed: CursorSpeed,
        preempt: &PreemptController,
        on_step: Option<&GhostCursorCallback>,
    ) -> Result<bool>;
    fn drag(
        &self,
        from: PhysicalPoint,
        to: PhysicalPoint,
        speed: CursorSpeed,
        preempt: &PreemptController,
        on_step: Option<&GhostCursorCallback>,
    ) -> Result<bool>;
    fn scroll(&self, dx: i32, dy: i32, preempt: &PreemptController) -> Result<bool>;
    fn type_text(&self, text: &str, preempt: &PreemptController) -> Result<bool>;
    fn key_combo(&self, combo: &str, preempt: &PreemptController) -> Result<bool>;
}

/// Quadratic Bezier curve interpolation with ease-in-out cubic timing.
pub fn bezier_point(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), t: f64) -> PhysicalPoint {
    let t = t.clamp(0.0, 1.0);
    // Cubic ease-in-out
    let u = if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    };
    let inv = 1.0 - u;
    let x = inv * inv * p0.0 + 2.0 * inv * u * p1.0 + u * u * p2.0;
    let y = inv * inv * p0.1 + 2.0 * inv * u * p1.1 + u * u * p2.1;
    PhysicalPoint {
        x: x.round() as i32,
        y: y.round() as i32,
    }
}

#[cfg(windows)]
mod platform_win {
    use super::*;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
        MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
        VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9,
        VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT,
        VK_SPACE, VK_TAB, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
        SetWindowsHookExW, TranslateMessage, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED,
        MSG, MSLLHOOKSTRUCT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
    };

    struct HookState {
        preempt: PreemptController,
        on_preempt: Arc<dyn Fn(PreemptReason) + Send + Sync>,
        last_mouse_x: std::sync::atomic::AtomicI32,
        last_mouse_y: std::sync::atomic::AtomicI32,
        last_esc_ms: AtomicU64,
    }

    static HOOK_STATE: OnceLock<HookState> = OnceLock::new();

    fn now_millis() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    unsafe extern "system" fn low_level_mouse_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code >= 0 {
            if let Some(state) = HOOK_STATE.get() {
                let info = &*(l_param.0 as *const MSLLHOOKSTRUCT);
                // Ignore events injected by our own SendInput calls!
                let is_injected = (info.flags & LLMHF_INJECTED) != 0;
                if !is_injected && state.preempt.is_acting() {
                    let msg = w_param.0 as u32;
                    if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN {
                        state.preempt.trigger_preempt(PreemptReason::PhysicalMouse);
                        (state.on_preempt)(PreemptReason::PhysicalMouse);
                    } else if msg == WM_MOUSEMOVE {
                        let prev_x = state.last_mouse_x.swap(info.pt.x, Ordering::Relaxed);
                        let prev_y = state.last_mouse_y.swap(info.pt.y, Ordering::Relaxed);
                        if prev_x != i32::MIN {
                            let dx = (info.pt.x - prev_x).abs();
                            let dy = (info.pt.y - prev_y).abs();
                            if dx > 4 || dy > 4 {
                                state.preempt.trigger_preempt(PreemptReason::PhysicalMouse);
                                (state.on_preempt)(PreemptReason::PhysicalMouse);
                            }
                        }
                    }
                } else if !is_injected && w_param.0 as u32 == WM_MOUSEMOVE {
                    state.last_mouse_x.store(info.pt.x, Ordering::Relaxed);
                    state.last_mouse_y.store(info.pt.y, Ordering::Relaxed);
                }
            }
        }
        CallNextHookEx(None, n_code, w_param, l_param)
    }

    unsafe extern "system" fn low_level_keyboard_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code >= 0 {
            if let Some(state) = HOOK_STATE.get() {
                let info = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
                let is_injected = (info.flags.0 & LLKHF_INJECTED.0) != 0;
                let msg = w_param.0 as u32;
                if !is_injected && (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) {
                    if info.vkCode == VK_ESCAPE.0 as u32 {
                        let now = now_millis();
                        let prev = state.last_esc_ms.swap(now, Ordering::SeqCst);
                        if now.saturating_sub(prev) <= 400 {
                            state.preempt.trigger_preempt(PreemptReason::DoubleEscapeKill);
                            (state.on_preempt)(PreemptReason::DoubleEscapeKill);
                        }
                    } else if state.preempt.is_acting() {
                        state.preempt.trigger_preempt(PreemptReason::PhysicalKeyboard);
                        (state.on_preempt)(PreemptReason::PhysicalKeyboard);
                    }
                }
            }
        }
        CallNextHookEx(None, n_code, w_param, l_param)
    }

    /// Spawn a dedicated Win32 message-loop thread for physical override + double-Esc kill switch.
    pub fn start_hardware_monitor(
        preempt: PreemptController,
        on_preempt: Arc<dyn Fn(PreemptReason) + Send + Sync>,
    ) {
        let _ = HOOK_STATE.set(HookState {
            preempt,
            on_preempt,
            last_mouse_x: std::sync::atomic::AtomicI32::new(i32::MIN),
            last_mouse_y: std::sync::atomic::AtomicI32::new(i32::MIN),
            last_esc_ms: AtomicU64::new(0),
        });

        std::thread::Builder::new()
            .name("osd-hw-hook".into())
            .spawn(|| {
                // SAFETY: Installing global LL mouse/keyboard hooks on a dedicated thread with GetMessageW pump.
                unsafe {
                    let _hm = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0);
                    let _hk = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0);
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .ok();
    }

    pub struct WindowsInputDriver;

    impl WindowsInputDriver {
        pub fn new() -> Self {
            Self
        }

        fn to_abs_virtual(pt: PhysicalPoint) -> (i32, i32) {
            unsafe {
                let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
                let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
                let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
                let nx = (((pt.x - vx) as f64) * 65535.0 / (vw - 1).max(1) as f64).round() as i32;
                let ny = (((pt.y - vy) as f64) * 65535.0 / (vh - 1).max(1) as f64).round() as i32;
                (nx.clamp(0, 65535), ny.clamp(0, 65535))
            }
        }

        fn send_mouse_abs(pt: PhysicalPoint, extra_flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS, mouse_data: u32) {
            let (nx, ny) = Self::to_abs_virtual(pt);
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: nx,
                        dy: ny,
                        mouseData: mouse_data,
                        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK | extra_flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            // SAFETY: Valid single INPUT struct passed to SendInput.
            unsafe {
                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
        }

        fn vk_from_name(name: &str) -> Option<VIRTUAL_KEY> {
            match name.to_lowercase().as_str() {
                "ctrl" | "control" => Some(VK_CONTROL),
                "alt" | "menu" => Some(VK_MENU),
                "shift" => Some(VK_SHIFT),
                "win" | "meta" | "super" | "cmd" => Some(VK_LWIN),
                "enter" | "return" => Some(VK_RETURN),
                "tab" => Some(VK_TAB),
                "esc" | "escape" => Some(VK_ESCAPE),
                "space" => Some(VK_SPACE),
                "backspace" | "back" => Some(VK_BACK),
                "delete" | "del" => Some(VK_DELETE),
                "up" => Some(VK_UP),
                "down" => Some(VK_DOWN),
                "left" => Some(VK_LEFT),
                "right" => Some(VK_RIGHT),
                "home" => Some(VK_HOME),
                "end" => Some(VK_END),
                "pageup" | "pgup" => Some(VK_PRIOR),
                "pagedown" | "pgdn" => Some(VK_NEXT),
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
                s if s.len() == 1 => {
                    let b = s.as_bytes()[0].to_ascii_uppercase();
                    if b.is_ascii_alphanumeric() {
                        Some(VIRTUAL_KEY(b as u16))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
    }

    impl InputDriver for WindowsInputDriver {
        fn cursor_position(&self) -> Result<PhysicalPoint> {
            let mut pt = POINT::default();
            unsafe {
                GetCursorPos(&mut pt)?;
            }
            Ok(PhysicalPoint { x: pt.x, y: pt.y })
        }

        fn move_cursor(
            &self,
            to: PhysicalPoint,
            speed: CursorSpeed,
            preempt: &PreemptController,
            on_step: Option<&GhostCursorCallback>,
        ) -> Result<bool> {
            if preempt.is_preempted() {
                return Ok(false);
            }
            let from = self.cursor_position().unwrap_or(to);
            let dx = (to.x - from.x) as f64;
            let dy = (to.y - from.y) as f64;
            let dist = (dx * dx + dy * dy).sqrt();
            let dur = speed.duration_ms(dist);

            if dur == 0 || dist < 4.0 {
                Self::send_mouse_abs(to, windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS(0), 0);
                if let Some(cb) = on_step {
                    cb(to, false);
                }
                return Ok(true);
            }

            // Control point slightly offset perpendicular to path for natural motion
            let mid = ((from.x + to.x) as f64 * 0.5, (from.y + to.y) as f64 * 0.5);
            let ctrl = (mid.0 - dy * 0.08, mid.1 + dx * 0.08);
            let steps = (dur / 8).clamp(4, 60);
            let sleep_dur = Duration::from_millis((dur / steps).max(4));

            for i in 1..=steps {
                if preempt.is_preempted() {
                    return Ok(false);
                }
                let p = bezier_point((from.x as f64, from.y as f64), ctrl, (to.x as f64, to.y as f64), i as f64 / steps as f64);
                Self::send_mouse_abs(p, windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS(0), 0);
                if let Some(cb) = on_step {
                    cb(p, false);
                }
                std::thread::sleep(sleep_dur);
            }
            Ok(true)
        }

        fn click(
            &self,
            at: PhysicalPoint,
            button: &str,
            count: u8,
            speed: CursorSpeed,
            preempt: &PreemptController,
            on_step: Option<&GhostCursorCallback>,
        ) -> Result<bool> {
            if !self.move_cursor(at, speed, preempt, on_step)? {
                return Ok(false);
            }
            let (down, up) = match button {
                "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
                "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
                _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            };
            for _ in 0..count.clamp(1, 3) {
                if preempt.is_preempted() {
                    return Ok(false);
                }
                if let Some(cb) = on_step {
                    cb(at, true);
                }
                Self::send_mouse_abs(at, down, 0);
                std::thread::sleep(Duration::from_millis(16));
                Self::send_mouse_abs(at, up, 0);
                if let Some(cb) = on_step {
                    cb(at, false);
                }
                if count > 1 {
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            Ok(true)
        }

        fn drag(
            &self,
            from: PhysicalPoint,
            to: PhysicalPoint,
            speed: CursorSpeed,
            preempt: &PreemptController,
            on_step: Option<&GhostCursorCallback>,
        ) -> Result<bool> {
            if !self.move_cursor(from, speed, preempt, on_step)? {
                return Ok(false);
            }
            Self::send_mouse_abs(from, MOUSEEVENTF_LEFTDOWN, 0);
            let ok = self.move_cursor(to, speed, preempt, on_step)?;
            Self::send_mouse_abs(to, MOUSEEVENTF_LEFTUP, 0);
            Ok(ok)
        }

        fn scroll(&self, dx: i32, dy: i32, preempt: &PreemptController) -> Result<bool> {
            if preempt.is_preempted() {
                return Ok(false);
            }
            if dy != 0 {
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            mouseData: dy as u32,
                            dwFlags: MOUSEEVENTF_WHEEL,
                            ..Default::default()
                        },
                    },
                };
                unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32); }
            }
            if dx != 0 {
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            mouseData: dx as u32,
                            dwFlags: MOUSEEVENTF_HWHEEL,
                            ..Default::default()
                        },
                    },
                };
                unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32); }
            }
            Ok(true)
        }

        fn type_text(&self, text: &str, preempt: &PreemptController) -> Result<bool> {
            for unit in text.encode_utf16() {
                if preempt.is_preempted() {
                    return Ok(false);
                }
                let inputs = [
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VIRTUAL_KEY(0),
                                wScan: unit,
                                dwFlags: KEYEVENTF_UNICODE,
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    },
                    INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VIRTUAL_KEY(0),
                                wScan: unit,
                                dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    },
                ];
                unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32); }
            }
            Ok(true)
        }

        fn key_combo(&self, combo: &str, preempt: &PreemptController) -> Result<bool> {
            if preempt.is_preempted() {
                return Ok(false);
            }
            let keys: Vec<VIRTUAL_KEY> = combo
                .split('+')
                .filter_map(|p| Self::vk_from_name(p.trim()))
                .collect();
            if keys.is_empty() {
                return Ok(false);
            }
            let mut inputs = Vec::with_capacity(keys.len() * 2);
            for &vk in &keys {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            ..Default::default()
                        },
                    },
                });
            }
            for &vk in keys.iter().rev() {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            dwFlags: KEYEVENTF_KEYUP,
                            ..Default::default()
                        },
                    },
                });
            }
            unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32); }
            Ok(true)
        }
    }
}

#[cfg(not(windows))]
mod platform_stub {
    use super::*;
    pub fn start_hardware_monitor(
        _preempt: PreemptController,
        _on_preempt: Arc<dyn Fn(PreemptReason) + Send + Sync>,
    ) {}
    pub struct StubInputDriver;
    impl StubInputDriver {
        pub fn new() -> Self {
            Self
        }
    }
    impl InputDriver for StubInputDriver {
        fn cursor_position(&self) -> Result<PhysicalPoint> {
            Ok(PhysicalPoint { x: 0, y: 0 })
        }
        fn move_cursor(&self, _to: PhysicalPoint, _speed: CursorSpeed, preempt: &PreemptController, _on_step: Option<&GhostCursorCallback>) -> Result<bool> {
            Ok(!preempt.is_preempted())
        }
        fn click(&self, _at: PhysicalPoint, _button: &str, _count: u8, _speed: CursorSpeed, preempt: &PreemptController, _on_step: Option<&GhostCursorCallback>) -> Result<bool> {
            Ok(!preempt.is_preempted())
        }
        fn drag(&self, _from: PhysicalPoint, _to: PhysicalPoint, _speed: CursorSpeed, preempt: &PreemptController, _on_step: Option<&GhostCursorCallback>) -> Result<bool> {
            Ok(!preempt.is_preempted())
        }
        fn scroll(&self, _dx: i32, _dy: i32, preempt: &PreemptController) -> Result<bool> {
            Ok(!preempt.is_preempted())
        }
        fn type_text(&self, _text: &str, preempt: &PreemptController) -> Result<bool> {
            Ok(!preempt.is_preempted())
        }
        fn key_combo(&self, _combo: &str, preempt: &PreemptController) -> Result<bool> {
            Ok(!preempt.is_preempted())
        }
    }
}

pub fn create_input_driver() -> Box<dyn InputDriver> {
    #[cfg(windows)]
    {
        Box::new(platform_win::WindowsInputDriver::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(platform_stub::StubInputDriver::new())
    }
}

pub fn start_hardware_monitor(
    preempt: PreemptController,
    on_preempt: Arc<dyn Fn(PreemptReason) + Send + Sync>,
) {
    #[cfg(windows)]
    platform_win::start_hardware_monitor(preempt, on_preempt);
    #[cfg(not(windows))]
    platform_stub::start_hardware_monitor(preempt, on_preempt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preempt_controller_cancels_under_10ms() {
        let p = PreemptController::new();
        p.begin_agent_run();
        assert!(p.is_acting());
        assert!(!p.is_preempted());
        p.trigger_preempt(PreemptReason::PhysicalMouse);
        assert!(p.is_preempted());
        assert!(!p.is_acting());
        assert!(p.last_override_ms().unwrap() < 10);
    }

    #[test]
    fn double_esc_sets_killed() {
        let p = PreemptController::new();
        p.begin_agent_run();
        p.trigger_preempt(PreemptReason::DoubleEscapeKill);
        assert!(p.is_killed());
        assert!(p.is_preempted());
    }
}
