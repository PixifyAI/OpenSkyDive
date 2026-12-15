use anyhow::Result;
use osd_core::{MonitorInfo, UiElement};

#[derive(Debug, Clone)]
pub struct ForegroundContext {
    pub window_title: String,
    pub app_name: String,
    pub pid: u32,
    pub elements: Vec<UiElement>,
}

pub trait AccessibilityProvider: Send + Sync {
    /// Snapshot the foreground window and interactive UI elements within a tight latency budget.
    fn snapshot_foreground(&self, monitor: &MonitorInfo, max_elements: usize) -> Result<ForegroundContext>;

    /// Channel 3 (Co-Work): Invoke an interactive element via native accessibility pattern
    /// WITHOUT moving the physical mouse cursor.
    fn invoke_element_by_name(&self, name: &str) -> Result<bool>;

    /// Channel 3 (Co-Work): Set text value directly on an accessibility element.
    fn set_element_value_by_name(&self, name: &str, value: &str) -> Result<bool>;
}

#[cfg(windows)]
mod platform_win {
    use super::*;
    use osd_coords::physical_rect_to_norm1000;
    use windows::core::{BSTR, Interface};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::ProcessStatus::GetModuleBaseNameW;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
        IUIAutomationValuePattern, TreeScope_Descendants, UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_EditControlTypeId,
        UIA_HyperlinkControlTypeId, UIA_InvokePatternId, UIA_ListItemControlTypeId,
        UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId, UIA_TabItemControlTypeId,
        UIA_ValuePatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    pub struct WindowsUiaProvider;

    impl WindowsUiaProvider {
        pub fn new() -> Self {
            Self
        }

        fn init_automation() -> Result<IUIAutomation> {
            // SAFETY: COM initialization per calling thread (ignoring RPC_E_CHANGED_MODE if already initialized).
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                Ok(uia)
            }
        }

        fn role_label(control_type: i32) -> Option<&'static str> {
            if control_type == UIA_ButtonControlTypeId.0 {
                Some("button")
            } else if control_type == UIA_EditControlTypeId.0 {
                Some("textbox")
            } else if control_type == UIA_MenuItemControlTypeId.0 {
                Some("menuitem")
            } else if control_type == UIA_HyperlinkControlTypeId.0 {
                Some("link")
            } else if control_type == UIA_CheckBoxControlTypeId.0 {
                Some("checkbox")
            } else if control_type == UIA_ComboBoxControlTypeId.0 {
                Some("combobox")
            } else if control_type == UIA_TabItemControlTypeId.0 {
                Some("tab")
            } else if control_type == UIA_ListItemControlTypeId.0 {
                Some("listitem")
            } else if control_type == UIA_RadioButtonControlTypeId.0 {
                Some("radio")
            } else {
                None
            }
        }

        fn process_name(pid: u32) -> String {
            // SAFETY: Read-only query of process module base name.
            unsafe {
                if let Ok(handle) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) {
                    let mut buf = [0u16; 260];
                    let len = GetModuleBaseNameW(handle, None, &mut buf);
                    let _ = windows::Win32::Foundation::CloseHandle(handle);
                    if len > 0 {
                        return String::from_utf16_lossy(&buf[..len as usize]);
                    }
                }
            }
            "Unknown".into()
        }
    }

    impl AccessibilityProvider for WindowsUiaProvider {
        fn snapshot_foreground(&self, monitor: &MonitorInfo, max_elements: usize) -> Result<ForegroundContext> {
            // SAFETY: Win32 foreground window query + UIA descendant enumeration bounded by max_elements.
            unsafe {
                let hwnd = GetForegroundWindow();
                let mut title_buf = [0u16; 512];
                let tlen = GetWindowTextW(hwnd, &mut title_buf);
                let window_title = if tlen > 0 {
                    String::from_utf16_lossy(&title_buf[..tlen as usize])
                } else {
                    "Desktop".into()
                };
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let app_name = Self::process_name(pid);

                let mut elements = Vec::new();
                if let Ok(uia) = Self::init_automation() {
                    if let Ok(root) = uia.ElementFromHandle(hwnd) {
                        if let Ok(cond) = uia.CreateTrueCondition() {
                            if let Ok(arr) = root.FindAll(TreeScope_Descendants, &cond) {
                                let count = arr.Length().unwrap_or(0).min(450);
                                let mut next_id = 1usize;
                                for i in 0..count {
                                    if elements.len() >= max_elements {
                                        break;
                                    }
                                    let Ok(el) = arr.GetElement(i) else { continue };
                                    let ct = el.CurrentControlType().map(|c| c.0).unwrap_or(0);
                                    let Some(role) = Self::role_label(ct) else { continue };
                                    if el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                                        continue;
                                    }
                                    let rect = match el.CurrentBoundingRectangle() {
                                        Ok(r) if r.right > r.left && r.bottom > r.top => r,
                                        _ => continue,
                                    };
                                    let name = el
                                        .CurrentName()
                                        .map(|b| b.to_string())
                                        .unwrap_or_default()
                                        .trim()
                                        .to_string();
                                    let is_password = el
                                        .CurrentIsPassword()
                                        .map(|b| b.as_bool())
                                        .unwrap_or(false);
                                    if name.is_empty() && role != "textbox" {
                                        continue;
                                    }
                                    let enabled = el
                                        .CurrentIsEnabled()
                                        .map(|b| b.as_bool())
                                        .unwrap_or(true);
                                    let focused = el
                                        .CurrentHasKeyboardFocus()
                                        .map(|b| b.as_bool())
                                        .unwrap_or(false);
                                    let supports_invoke = el.GetCurrentPattern(UIA_InvokePatternId).is_ok();
                                    let supports_value = el.GetCurrentPattern(UIA_ValuePatternId).is_ok();
                                    let bounds = physical_rect_to_norm1000(
                                        rect.left,
                                        rect.top,
                                        rect.right,
                                        rect.bottom,
                                        monitor,
                                    );
                                    elements.push(UiElement {
                                        id: format!("e{}", next_id),
                                        role: role.into(),
                                        name: if is_password {
                                            "[REDACTED PASSWORD FIELD]".into()
                                        } else {
                                            name
                                        },
                                        bounds,
                                        enabled,
                                        focused,
                                        is_password,
                                        supports_invoke,
                                        supports_value,
                                        value_preview: None,
                                    });
                                    next_id += 1;
                                }
                            }
                        }
                    }
                }

                Ok(ForegroundContext {
                    window_title,
                    app_name,
                    pid,
                    elements,
                })
            }
        }

        fn invoke_element_by_name(&self, target_name: &str) -> Result<bool> {
            let needle = target_name.to_lowercase();
            unsafe {
                let hwnd = GetForegroundWindow();
                let uia = Self::init_automation()?;
                let root = uia.ElementFromHandle(hwnd)?;
                let cond = uia.CreateTrueCondition()?;
                let arr = root.FindAll(TreeScope_Descendants, &cond)?;
                let count = arr.Length().unwrap_or(0).min(450);
                for i in 0..count {
                    let Ok(el): Result<IUIAutomationElement, _> = arr.GetElement(i) else { continue };
                    let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                    if !name.is_empty() && name.to_lowercase() == needle {
                        if let Ok(pat_unk) = el.GetCurrentPattern(UIA_InvokePatternId) {
                            if let Ok(inv) = pat_unk.cast::<IUIAutomationInvokePattern>() {
                                inv.Invoke()?;
                                return Ok(true);
                            }
                        }
                    }
                }
            }
            Ok(false)
        }

        fn set_element_value_by_name(&self, target_name: &str, value: &str) -> Result<bool> {
            let needle = target_name.to_lowercase();
            unsafe {
                let hwnd = GetForegroundWindow();
                let uia = Self::init_automation()?;
                let root = uia.ElementFromHandle(hwnd)?;
                let cond = uia.CreateTrueCondition()?;
                let arr = root.FindAll(TreeScope_Descendants, &cond)?;
                let count = arr.Length().unwrap_or(0).min(450);
                for i in 0..count {
                    let Ok(el) = arr.GetElement(i) else { continue };
                    let name = el.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                    if !name.is_empty() && name.to_lowercase() == needle {
                        if let Ok(pat_unk) = el.GetCurrentPattern(UIA_ValuePatternId) {
                            if let Ok(vp) = pat_unk.cast::<IUIAutomationValuePattern>() {
                                let b = BSTR::from(value);
                                vp.SetValue(&b)?;
                                return Ok(true);
                            }
                        }
                    }
                }
            }
            Ok(false)
        }
    }
}

#[cfg(not(windows))]
mod platform_stub {
    use super::*;
    pub struct StubA11yProvider;
    impl StubA11yProvider {
        pub fn new() -> Self {
            Self
        }
    }
    impl AccessibilityProvider for StubA11yProvider {
        fn snapshot_foreground(&self, _monitor: &MonitorInfo, _max_elements: usize) -> Result<ForegroundContext> {
            Ok(ForegroundContext {
                window_title: "Desktop".into(),
                app_name: "OS".into(),
                pid: 0,
                elements: Vec::new(),
            })
        }
        fn invoke_element_by_name(&self, _name: &str) -> Result<bool> {
            Ok(false)
        }
        fn set_element_value_by_name(&self, _name: &str, _value: &str) -> Result<bool> {
            Ok(false)
        }
    }
}

pub fn create_a11y_provider() -> Box<dyn AccessibilityProvider> {
    #[cfg(windows)]
    {
        Box::new(platform_win::WindowsUiaProvider::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(platform_stub::StubA11yProvider::new())
    }
}
