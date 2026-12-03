//! Win32-based [`WindowManager`] for Windows.
//!
//! Uses native HWND-based window management APIs and registers as a
//! platform-level provider so any accessibility provider (or the runtime
//! itself) can resolve and manage native windows without a direct dependency on
//! `UIAutomation` patterns.
//!
//! ## Window resolution strategy
//!
//! 1. **Direct HWND** — reads `native:NativeWindowHandle` (UIA property 30005)
//!    from the node.  This is the fast path used when the node comes from the
//!    Windows UIA provider.
//! 2. **PID fallback** — if the node or an ancestor carries a positive
//!    `control:ProcessId` (e.g. via an Application node), we enumerate
//!    top-level windows with `EnumWindows` and match by PID.

// Win32 FFI module: nearly every call it makes is `unsafe` by signature.
#![allow(unsafe_code)]

use platynui_core::platform::{
    PlatformError, PopupGeometry, WindowGeometry, WindowId, WindowManager, WindowState, WindowVisualState,
};
use platynui_core::types::{Point, Rect, Size};
use platynui_core::ui::{Namespace, UiNode, UiValue};
use tracing::debug;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
    WM_CLOSE, WS_CAPTION, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::BOOL;

// ---------------------------------------------------------------------------
//  HWND ↔ WindowId conversions
// ---------------------------------------------------------------------------

fn hwnd_from_id(id: WindowId) -> HWND {
    HWND(id.raw() as *mut core::ffi::c_void)
}

fn id_from_hwnd(hwnd: HWND) -> WindowId {
    WindowId::new(hwnd.0 as usize as u64)
}

// ---------------------------------------------------------------------------
//  Window resolution helpers
// ---------------------------------------------------------------------------

/// Extract the native window handle (HWND) directly from a `UiNode`.
///
/// On Windows, UIA publishes property 30005 (`NativeWindowHandle`) which the
/// provider exposes under `native:NativeWindowHandle`.
fn extract_hwnd(node: &dyn UiNode) -> Option<HWND> {
    let attr = node.attribute(Namespace::Native, "NativeWindowHandle")?;
    // The attribute carries the handle's bit pattern as a number; casting it back
    // to the pointer-sized handle is the intended reinterpretation.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let raw = match attr.value() {
        UiValue::Integer(v) => v as usize,
        UiValue::Number(v) => v as usize,
        _ => return None,
    };
    if raw == 0 {
        return None;
    }
    Some(HWND(raw as *mut core::ffi::c_void))
}

/// Extract the process ID from a `UiNode` by walking up to the Application
/// node and reading `ProcessId`.
///
/// Application nodes are the canonical source of PID information across all
/// providers (AT-SPI, UIA, etc.).
fn extract_pid(node: &dyn UiNode) -> Option<u32> {
    pid_from_attr(node).or_else(|| {
        let mut current = node.parent()?.upgrade()?;
        loop {
            if let Some(pid) = pid_from_attr(&*current) {
                return Some(pid);
            }
            current = current.parent()?.upgrade()?;
        }
    })
}

/// Try to read `control:ProcessId` from a single node. Only a positive number
/// is a process ID: a lookup with `0` would match any window whose process
/// `GetWindowThreadProcessId` cannot name.
fn pid_from_attr(node: &dyn UiNode) -> Option<u32> {
    let attr = node.attribute(Namespace::Control, "ProcessId")?;
    let pid = match attr.value() {
        UiValue::Integer(v) => u32::try_from(v).ok(),
        UiValue::Number(v) => {
            // Saturating f64 -> u32 is intended: negative and NaN become 0 and are rejected below.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let rounded = v as u32;
            Some(rounded)
        }
        UiValue::String(s) => s.parse::<u32>().ok(),
        _ => None,
    };
    pid.filter(|pid| *pid > 0)
}

/// Find a top-level visible window belonging to the given process.
///
/// Uses `EnumWindows` to iterate all top-level windows and matches on PID.
/// When multiple windows match, the first visible one wins.
///
/// TODO(windows): Replace this PID-based fallback with real top-level window
/// resolution for a `UiNode`.
///
/// The intended behaviour is to resolve the actual top-level window that owns
/// the node, not merely any visible top-level window from the same process.
/// On Windows many controls may already expose `native:NativeWindowHandle`, so
/// the remaining fallback path should prefer walking from the node to its
/// top-level window ancestor or otherwise using UIA-backed window semantics.
/// The current PID-only heuristic is too coarse for multi-window processes and
/// can target the wrong sibling window.
fn find_hwnd_for_pid(pid: u32) -> Result<HWND, PlatformError> {
    struct EnumData {
        target_pid: u32,
        result: Option<HWND>,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let data = unsafe { &mut *(lparam.0 as *mut EnumData) };
        let mut win_pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut win_pid)) };
        if win_pid == data.target_pid && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            data.result = Some(hwnd);
            return BOOL(0); // stop enumeration
        }
        BOOL(1) // continue
    }

    let mut data = EnumData { target_pid: pid, result: None };
    // EnumWindows returns Err when the callback stops enumeration early
    // (by returning FALSE). We ignore that — the result is in `data`.
    let _ = unsafe { EnumWindows(Some(callback), LPARAM(&raw mut data as isize)) };

    data.result.ok_or_else(|| PlatformError::OperationFailed {
        operation: "resolve visible window by PID",
        details: Some(format!("no window found for PID {pid}")),
    })
}

/// Whether a window `style` is a popup's: `WS_POPUP` without a caption. Menus, drop-downs and
/// tooltips are such windows; dialogs carry a caption, ordinary top-level windows no `WS_POPUP`.
fn is_popup_style(style: u32) -> bool {
    style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0
}

/// The rectangles of the visible popup windows of process `pid`, topmost first.
fn popup_windows(pid: u32) -> Vec<Rect> {
    struct EnumData {
        target_pid: u32,
        popups: Vec<Rect>,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        // SAFETY: `lparam` carries the `EnumData` handed to `EnumWindows` below.
        let data = unsafe { &mut *(lparam.0 as *mut EnumData) };
        let mut win_pid: u32 = 0;
        // SAFETY: read-only queries on a window handle EnumWindows just returned.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut win_pid)) };
        if win_pid != data.target_pid || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        // Window styles occupy the low 32 bits.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        if is_popup_style(style) {
            let mut rect = RECT::default();
            // SAFETY: writes the window rectangle into `rect`.
            if unsafe { GetWindowRect(hwnd, &raw mut rect) }.is_ok() {
                let bounds = Rect::new(
                    f64::from(rect.left),
                    f64::from(rect.top),
                    f64::from(rect.right - rect.left),
                    f64::from(rect.bottom - rect.top),
                );
                if !bounds.is_empty() {
                    data.popups.push(bounds);
                }
            }
        }
        BOOL(1)
    }

    let mut data = EnumData { target_pid: pid, popups: Vec::new() };
    // SAFETY: the callback only writes into `data`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(callback), LPARAM(&raw mut data as isize)) };
    data.popups
}

// ---------------------------------------------------------------------------
//  WindowManager implementation
// ---------------------------------------------------------------------------

pub(crate) struct Win32WindowManager;

impl WindowManager for Win32WindowManager {
    fn name(&self) -> &'static str {
        "Win32"
    }

    fn resolve_window(&self, node: &dyn UiNode) -> Result<WindowId, PlatformError> {
        // Fast path: direct HWND from UIA native attribute.
        if let Some(hwnd) = extract_hwnd(node) {
            debug!(hwnd = hwnd.0 as usize, "resolved WindowId from NativeWindowHandle");
            return Ok(id_from_hwnd(hwnd));
        }

        // Fallback: enumerate windows by PID.
        // TODO(windows): Replace this with real top-level window resolution for
        // the UiNode. PID matching is only a coarse last resort and can select
        // the wrong window for multi-window processes.
        if let Some(pid) = extract_pid(node) {
            let hwnd = find_hwnd_for_pid(pid)?;
            debug!(pid, hwnd = hwnd.0 as usize, "resolved WindowId via PID enumeration");
            return Ok(id_from_hwnd(hwnd));
        }

        Err(PlatformError::OperationFailed {
            operation: "resolve window from node",
            details: Some("NativeWindowHandle and ProcessId are both unavailable".into()),
        })
    }

    fn geometry(&self, id: WindowId) -> Result<WindowGeometry, PlatformError> {
        let hwnd = hwnd_from_id(id);
        let mut rect = RECT::default();
        unsafe { GetWindowRect(hwnd, &raw mut rect) }
            .map_err(|e| PlatformError::OperationFailed { operation: "GetWindowRect", details: Some(e.to_string()) })?;
        Ok(WindowGeometry::from_bounds(Rect::new(
            f64::from(rect.left),
            f64::from(rect.top),
            f64::from(rect.right - rect.left),
            f64::from(rect.bottom - rect.top),
        )))
    }

    fn is_active(&self, id: WindowId) -> Result<bool, PlatformError> {
        let hwnd = hwnd_from_id(id);
        let fg = unsafe { GetForegroundWindow() };
        Ok(fg == hwnd)
    }

    fn state(&self, id: WindowId) -> Result<WindowState, PlatformError> {
        let hwnd = hwnd_from_id(id);
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return Err(PlatformError::OperationFailed {
                operation: "read window state",
                details: Some(format!("{id} is no longer a window")),
            });
        }

        // IsIconic first: a minimized window reports Minimized even when it will be
        // restored to maximized.
        let visual = if unsafe { IsIconic(hwnd) }.as_bool() {
            WindowVisualState::Minimized
        } else if unsafe { IsZoomed(hwnd) }.as_bool() {
            WindowVisualState::Maximized
        } else {
            WindowVisualState::Normal
        };
        let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let topmost = exstyle & isize::try_from(WS_EX_TOPMOST.0).unwrap_or(0) != 0;
        Ok(WindowState { visual, topmost })
    }

    fn activate(&self, id: WindowId) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);

        // Restore from minimised state before bringing to foreground.
        if unsafe { IsIconic(hwnd) }.as_bool() {
            let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
        }

        // Windows enforces a foreground lock: only the thread that owns
        // the current foreground window may call SetForegroundWindow
        // successfully.  All other callers merely flash the taskbar
        // button instead of raising the window.
        //
        // To work around this we attach our thread to the *foreground*
        // window's input queue (inheriting its foreground privilege),
        // and optionally also to the *target* window's queue.  This is
        // the standard pattern used by UI automation frameworks (FlaUI,
        // pywinauto, WinAppDriver, etc.).
        let our_tid = unsafe { GetCurrentThreadId() };

        let fg_hwnd = unsafe { GetForegroundWindow() };
        let fg_tid = unsafe { GetWindowThreadProcessId(fg_hwnd, None) };
        let attached_fg =
            fg_tid != 0 && fg_tid != our_tid && unsafe { AttachThreadInput(our_tid, fg_tid, true) }.as_bool();

        let target_tid = unsafe { GetWindowThreadProcessId(hwnd, None) };
        let attached_target = target_tid != 0
            && target_tid != our_tid
            && target_tid != fg_tid
            && unsafe { AttachThreadInput(our_tid, target_tid, true) }.as_bool();

        let _ = unsafe { BringWindowToTop(hwnd) };
        let ok = unsafe { SetForegroundWindow(hwnd) };

        if attached_target {
            let _ = unsafe { AttachThreadInput(our_tid, target_tid, false) };
        }
        if attached_fg {
            let _ = unsafe { AttachThreadInput(our_tid, fg_tid, false) };
        }

        // A refused foreground change is recorded at debug and not reported as a
        // failure: Windows may refuse it despite the attach above (foreground
        // lock), and an automatic activation before an action proceeds either way.
        if !ok.as_bool() {
            debug!(hwnd = hwnd.0 as usize, "SetForegroundWindow did not bring the window to the foreground");
        }
        Ok(())
    }

    fn close(&self, id: WindowId) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.map_err(|e| {
            PlatformError::OperationFailed { operation: "PostMessageW(WM_CLOSE)", details: Some(e.to_string()) }
        })
    }

    fn minimize(&self, id: WindowId) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);
        let _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        Ok(())
    }

    fn maximize(&self, id: WindowId) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);
        let _ = unsafe { ShowWindow(hwnd, SW_MAXIMIZE) };
        Ok(())
    }

    fn restore(&self, id: WindowId) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);

        // SW_RESTORE handles both minimised and maximised states.
        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };

        // Also bring the window to the foreground so it is visible and active.
        let _ = unsafe { SetForegroundWindow(hwnd) };
        Ok(())
    }

    // Screen coordinates fit in i32; saturation on overflow is intended.
    #[allow(clippy::cast_possible_truncation)]
    fn move_to(&self, id: WindowId, position: Point) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);
        debug!(hwnd = hwnd.0 as usize, x = position.x(), y = position.y(), "Win32 move_to");
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                position.x() as i32,
                position.y() as i32,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| PlatformError::OperationFailed { operation: "SetWindowPos move", details: Some(e.to_string()) })
    }

    // Window sizes fit in i32; saturation on overflow is intended.
    #[allow(clippy::cast_possible_truncation)]
    fn resize(&self, id: WindowId, size: Size) -> Result<(), PlatformError> {
        let hwnd = hwnd_from_id(id);
        debug!(hwnd = hwnd.0 as usize, w = size.width(), h = size.height(), "Win32 resize");
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                size.width() as i32,
                size.height() as i32,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| PlatformError::OperationFailed { operation: "SetWindowPos resize", details: Some(e.to_string()) })
    }

    /// The visible top-level windows of `pid` with the `WS_POPUP` style and without a caption,
    /// topmost first: menus, drop-downs and tooltips, not dialogs. A toolkit's accessibility tree
    /// may hang such a popup below the widget that opened it, while Windows shows it as a window
    /// of its own.
    fn popups(&self, pid: u32) -> Result<Vec<PopupGeometry>, PlatformError> {
        Ok(popup_windows(pid).into_iter().map(PopupGeometry::from_bounds).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_log::logged;

    #[test]
    fn a_refused_foreground_change_is_recorded_at_debug() {
        // The null handle is no window, so Windows refuses to bring it to the
        // foreground in every session, interactive or not.
        let (result, log) = logged(|| Win32WindowManager.activate(WindowId::new(0)));

        assert!(result.is_ok(), "{result:?}");
        let refusals: Vec<&str> = log.lines().filter(|line| line.contains("SetForegroundWindow")).collect();
        assert_eq!(refusals.len(), 1, "{log}");
        // The level leads each line, padded to five characters.
        assert!(refusals[0].trim_start().starts_with("DEBUG ") && refusals[0].contains("hwnd=0"), "{log}");
        assert!(!log.lines().any(|line| line.trim_start().starts_with("WARN ")), "{log}");
    }

    /// A node that carries nothing but `control:ProcessId`, below an optional
    /// parent.
    struct PidNode {
        pid: Option<UiValue>,
        parent: Option<std::sync::Weak<dyn UiNode>>,
        runtime_id: platynui_core::ui::RuntimeId,
    }

    fn pid_node(pid: Option<UiValue>, parent: Option<&std::sync::Arc<dyn UiNode>>) -> std::sync::Arc<dyn UiNode> {
        std::sync::Arc::new(PidNode {
            pid,
            parent: parent.map(std::sync::Arc::downgrade),
            runtime_id: platynui_core::ui::RuntimeId::from("pid-node"),
        })
    }

    struct PidAttr(UiValue);

    impl platynui_core::ui::UiAttribute for PidAttr {
        fn namespace(&self) -> Namespace {
            Namespace::Control
        }
        fn name(&self) -> &'static str {
            "ProcessId"
        }
        fn value(&self) -> UiValue {
            self.0.clone()
        }
    }

    impl UiNode for PidNode {
        fn namespace(&self) -> Namespace {
            Namespace::App
        }
        fn role(&self) -> &'static str {
            "Application"
        }
        fn name(&self) -> String {
            String::new()
        }
        fn runtime_id(&self) -> &platynui_core::ui::RuntimeId {
            &self.runtime_id
        }
        fn parent(&self) -> Option<std::sync::Weak<dyn UiNode>> {
            self.parent.clone()
        }
        fn children(&self) -> Box<dyn Iterator<Item = std::sync::Arc<dyn UiNode>> + Send + 'static> {
            Box::new(std::iter::empty())
        }
        fn attributes(
            &self,
        ) -> Box<dyn Iterator<Item = std::sync::Arc<dyn platynui_core::ui::UiAttribute>> + Send + 'static> {
            let attributes: Vec<std::sync::Arc<dyn platynui_core::ui::UiAttribute>> =
                self.pid.iter().map(|pid| std::sync::Arc::new(PidAttr(pid.clone())) as _).collect();
            Box::new(attributes.into_iter())
        }
        fn supported_patterns(&self) -> Vec<platynui_core::ui::PatternName> {
            Vec::new()
        }
        fn invalidate(&self) {}
    }

    /// Spec (`application-process-attributes`): *A window is never looked up
    /// by process ID 0*, in any form a provider may report it.
    #[test]
    fn popups_are_popup_windows_without_a_caption() {
        use windows::Win32::UI::WindowsAndMessaging::{WS_BORDER, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_SYSMENU};
        assert!(super::is_popup_style(WS_POPUP.0), "a plain popup, such as a menu");
        assert!(super::is_popup_style(WS_POPUP.0 | WS_BORDER.0), "a bordered popup, such as a drop-down list");
        assert!(!super::is_popup_style(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0), "a dialog has a caption");
        assert!(!super::is_popup_style(WS_OVERLAPPEDWINDOW.0), "an ordinary top-level window");
        assert!(!super::is_popup_style(WS_CHILD.0), "a child window");
    }

    #[test]
    fn process_id_0_counts_as_no_process_id() {
        for zero in [UiValue::Integer(0), UiValue::Number(0.0), UiValue::String("0".into())] {
            assert_eq!(pid_from_attr(pid_node(Some(zero.clone()), None).as_ref()), None, "{zero:?}");
        }
        assert_eq!(pid_from_attr(pid_node(Some(UiValue::Integer(4711)), None).as_ref()), Some(4711));
    }

    #[test]
    fn a_node_with_process_id_0_takes_the_process_id_of_its_ancestors() {
        let application = pid_node(Some(UiValue::Integer(4711)), None);
        let window = pid_node(Some(UiValue::Integer(0)), Some(&application));
        assert_eq!(extract_pid(window.as_ref()), Some(4711));
    }
}
