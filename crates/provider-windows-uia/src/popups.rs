//! The windows of a process that tell the visible area where UI Automation's
//! tree does not (spec `element-visible-area`, design D2 of the change
//! `element-visible-bounds`).
//!
//! A popup window is a visible top-level window of the process with the
//! `WS_POPUP` style and without a caption: a menu, a drop-down or a tooltip,
//! not a dialog. `WinForms` lists the entries of an open `MenuStrip` menu below
//! the item that opened it, with no node of the dropdown window between, and
//! reports most of them as offscreen; the dropdown window itself is such a
//! popup. The popups are enumerated at most once per query and process.

// Win32 FFI module: every window query it makes is `unsafe` by signature.
#![allow(unsafe_code)]

use platynui_core::types::Rect;
use platynui_core::ui::Evaluation;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GWL_STYLE, GetAncestor, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, WS_CAPTION, WS_POPUP,
};

/// The popup windows found per process during one query.
type PopupsByProcess = (Evaluation, HashMap<u32, Vec<Rect>>);

thread_local! {
    /// The popup windows per process, enumerated once per query; replaced when
    /// the next query starts.
    static POPUPS: RefCell<Option<PopupsByProcess>> = const { RefCell::new(None) };
}

/// The rectangles of the visible popup windows of process `pid`, shared
/// between the nodes of the query running on this thread; enumerated anew
/// outside a query.
pub fn popup_rects(pid: u32) -> Vec<Rect> {
    remembered_or(pid, enumerate)
}

/// The popup rectangles of process `pid` that the running query has read
/// already, or `read(pid)`, remembered for the rest of the query.
fn remembered_or(pid: u32, read: impl FnOnce(u32) -> Vec<Rect>) -> Vec<Rect> {
    let Some(query) = Evaluation::current() else {
        return read(pid);
    };
    let remembered = POPUPS.with(|memo| {
        memo.borrow()
            .as_ref()
            .filter(|(seen, _)| *seen == query)
            .and_then(|(_, by_process)| by_process.get(&pid).cloned())
    });
    if let Some(rects) = remembered {
        return rects;
    }
    let rects = read(pid);
    POPUPS.with(|memo| {
        let mut memo = memo.borrow_mut();
        let by_process = match memo.as_mut() {
            Some((seen, by_process)) if *seen == query => by_process,
            _ => &mut memo.insert((query, HashMap::new())).1,
        };
        by_process.insert(pid, rects.clone());
    });
    rects
}

/// Whether `hwnd` is a top-level window, its own root.
pub fn is_top_level(hwnd: HWND) -> bool {
    // SAFETY: `GetAncestor` only reads the window hierarchy; a stale handle yields null.
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    !hwnd.0.is_null() && root == hwnd
}

/// Whether `inner` lies inside `outer`, edges included.
pub fn rect_contains(outer: Rect, inner: Rect) -> bool {
    inner.left() >= outer.left()
        && inner.top() >= outer.top()
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

fn enumerate(pid: u32) -> Vec<Rect> {
    let mut hwnds: Vec<HWND> = Vec::new();
    // SAFETY: `collect_hwnd` only pushes into the `Vec` pointed to by `lparam`.
    unsafe {
        let _ = EnumWindows(Some(crate::provider::collect_hwnd), LPARAM(std::ptr::addr_of_mut!(hwnds) as isize));
    }
    hwnds
        .into_iter()
        .filter(|hwnd| belongs_to(*hwnd, pid) && is_popup(*hwnd))
        .filter_map(window_rect)
        .filter(|rect| !rect.is_empty())
        .collect()
}

fn belongs_to(hwnd: HWND, pid: u32) -> bool {
    let mut owner = 0u32;
    // SAFETY: writes the owning process id into `owner`; a stale handle leaves it 0.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut owner)) };
    owner == pid
}

/// A visible window with the `WS_POPUP` style and without a caption.
fn is_popup(hwnd: HWND) -> bool {
    // SAFETY: read-only queries on a window handle EnumWindows just returned.
    let (visible, style) =
        unsafe { (IsWindowVisible(hwnd).as_bool(), GetWindowLongW(hwnd, GWL_STYLE).cast_unsigned()) };
    visible && style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0
}

fn window_rect(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: writes the window rectangle into `rect`.
    unsafe { GetWindowRect(hwnd, &raw mut rect) }.ok()?;
    Some(Rect::new(
        f64::from(rect.left),
        f64::from(rect.top),
        f64::from(rect.right - rect.left),
        f64::from(rect.bottom - rect.top),
    ))
}

#[cfg(test)]
mod tests {
    use super::{rect_contains, remembered_or};
    use platynui_core::types::Rect;
    use platynui_core::ui::Evaluation;
    use std::cell::Cell;

    /// Reads the popups of `pid` through `remembered_or` and counts the reads.
    fn read(pid: u32, reads: &Cell<u32>) -> Vec<Rect> {
        remembered_or(pid, |pid| {
            reads.set(reads.get() + 1);
            vec![Rect::new(f64::from(pid), 0.0, 10.0, 10.0)]
        })
    }

    #[test]
    fn one_query_reads_the_popups_of_a_process_once() {
        let reads = Cell::new(0);
        let query = Evaluation::new();
        let _running = query.enter();
        assert_eq!(read(7, &reads), read(7, &reads));
        assert_eq!(reads.get(), 1);
        read(8, &reads);
        assert_eq!(reads.get(), 2, "another process is read on its own");
    }

    #[test]
    fn the_next_query_and_a_read_outside_a_query_read_anew() {
        let reads = Cell::new(0);
        {
            let first = Evaluation::new();
            let _running = first.enter();
            read(7, &reads);
        }
        {
            let second = Evaluation::new();
            let _running = second.enter();
            read(7, &reads);
        }
        assert_eq!(reads.get(), 2);
        read(7, &reads);
        read(7, &reads);
        assert_eq!(reads.get(), 4, "outside a query every read enumerates");
    }

    #[test]
    fn a_rectangle_lies_inside_itself_and_inside_a_larger_one() {
        let popup = Rect::new(222.0, 260.0, 149.0, 92.0);
        assert!(rect_contains(popup, popup));
        assert!(rect_contains(popup, Rect::new(222.0, 284.0, 148.0, 22.0)));
    }

    #[test]
    fn a_rectangle_reaching_past_an_edge_does_not_lie_inside() {
        let popup = Rect::new(222.0, 260.0, 149.0, 92.0);
        assert!(!rect_contains(popup, Rect::new(222.0, 239.0, 71.0, 20.0)));
        assert!(!rect_contains(popup, Rect::new(300.0, 330.0, 148.0, 22.0)));
    }
}
