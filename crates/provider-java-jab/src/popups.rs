//! The popup windows of a Java process, as the platform's window manager lists
//! them, for the visible area (spec `element-visible-area`).
//!
//! The Access Bridge lists a combo box's popup list below the combo box, outside
//! it. When Swing shows that list in a heavyweight popup window, the window
//! manager knows the window; a node outside its parent inside such a window is
//! a window of its own. The list is read at most once per query and process, as
//! the AT-SPI provider reads the X11 and compositor lists.

use platynui_core::platform::WindowManager;
use platynui_core::types::Rect;
use platynui_core::ui::Evaluation;
use std::cell::RefCell;
use std::collections::HashMap;

/// The popup rectangles found per process during one query.
type PopupsByProcess = (Evaluation, HashMap<u32, Vec<Rect>>);

thread_local! {
    /// The popup rectangles per process, read once per query; replaced when
    /// the next query starts.
    static POPUPS: RefCell<Option<PopupsByProcess>> = const { RefCell::new(None) };
}

/// The rectangles of the popup windows `window_manager` lists for process
/// `pid`, shared between the nodes of the query running on this thread; read
/// anew outside a query. A window manager that lists no popups gives none.
pub(crate) fn popup_rects(window_manager: &dyn WindowManager, pid: u32) -> Vec<Rect> {
    remembered_or(pid, |pid| {
        window_manager
            .popups(pid)
            .map(|popups| popups.into_iter().map(|popup| popup.bounds).collect())
            .unwrap_or_default()
    })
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

/// Whether `inner` lies inside `outer`, edges included.
pub(crate) fn rect_contains(outer: Rect, inner: Rect) -> bool {
    inner.left() >= outer.left()
        && inner.top() >= outer.top()
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

#[cfg(test)]
mod tests {
    use super::{rect_contains, remembered_or};
    use platynui_core::types::Rect;
    use platynui_core::ui::Evaluation;
    use std::cell::Cell;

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
    fn a_read_outside_a_query_reads_anew() {
        let reads = Cell::new(0);
        read(7, &reads);
        read(7, &reads);
        assert_eq!(reads.get(), 2);
    }

    #[test]
    fn a_heavyweight_popup_contains_its_entries_but_not_the_combo_box() {
        let popup = Rect::new(500.0, 378.0, 72.0, 56.0);
        assert!(rect_contains(popup, Rect::new(501.0, 397.0, 70.0, 18.0)));
        assert!(!rect_contains(popup, Rect::new(500.0, 353.0, 72.0, 25.0)));
    }
}
