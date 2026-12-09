//! The window-state attributes of a top-level window — `IsActive`,
//! `IsMinimized`, `IsMaximized` and `IsTopmost` — as the window manager reports
//! them (spec `diagnostic-logging`, *An AT-SPI window-state read that falls back
//! to False is traceable*).
//!
//! When the window manager cannot find the window or cannot answer for it, the
//! attributes read `False`, as `window-state` requires. Windows the window
//! manager cannot find are normal in some sessions and the value read does not
//! change, so the fallback is recorded at debug only, naming the window and the
//! error. A window manager that reports window management as an unavailable
//! capability gives that answer on every read, so such a read is not recorded.

use platynui_core::platform::{PlatformError, WindowId, WindowManager, WindowState};
use platynui_core::ui::UiNode;
use tracing::debug;

/// The top-level window whose state is read, as the records name it.
pub(crate) struct Subject<'a> {
    /// The application's bus name.
    pub(crate) bus_name: &'a str,
    /// The window's object path on the bus.
    pub(crate) path: &'a str,
    /// The window's description (`dev-docs/logging.md` §13). Called only
    /// when a record is written.
    pub(crate) describe: &'a dyn Fn() -> String,
}

/// Whether the window manager has no window management at all, and says so on
/// every call.
fn unavailable(error: &PlatformError) -> bool {
    matches!(error, PlatformError::CapabilityUnavailable { .. })
}

/// `node`'s window, or `None` when the window manager cannot find it.
fn window_of(window_manager: &dyn WindowManager, node: &dyn UiNode, subject: &Subject<'_>) -> Option<WindowId> {
    match window_manager.resolve_window(node) {
        Ok(window) => Some(window),
        Err(error) if unavailable(&error) => None,
        Err(error) => {
            debug!(
                window = %(subject.describe)(),
                bus_name = %subject.bus_name,
                path = %subject.path,
                error = %error,
                "window manager cannot find this top-level window; IsActive, IsMinimized, IsMaximized and \
                 IsTopmost read False"
            );
            None
        }
    }
}

/// Whether `node`'s window is the active one. `false` when the window manager
/// cannot find the window or cannot say.
pub(crate) fn is_active(window_manager: &dyn WindowManager, node: &dyn UiNode, subject: &Subject<'_>) -> bool {
    let Some(window) = window_of(window_manager, node, subject) else {
        return false;
    };
    match window_manager.is_active(window) {
        Ok(active) => active,
        Err(error) if unavailable(&error) => false,
        Err(error) => {
            debug!(
                window = %(subject.describe)(),
                window_id = %window,
                error = %error,
                "window manager cannot say whether this window is active; IsActive reads False"
            );
            false
        }
    }
}

/// The state of `node`'s window. `None` when the window manager cannot find
/// the window or cannot report its state; the attributes then read `False`.
pub(crate) fn state(
    window_manager: &dyn WindowManager,
    node: &dyn UiNode,
    subject: &Subject<'_>,
) -> Option<WindowState> {
    let window = window_of(window_manager, node, subject)?;
    match window_manager.state(window) {
        Ok(state) => Some(state),
        Err(error) if unavailable(&error) => None,
        Err(error) => {
            debug!(
                window = %(subject.describe)(),
                window_id = %window,
                error = %error,
                "window state unavailable"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_log::{at_level, logged, warnings};
    use crate::test_support::StubNode;
    use platynui_core::platform::{WindowGeometry, WindowVisualState};
    use platynui_core::types::{Point, Size};

    // Spec: *An AT-SPI window-state read that falls back to False is traceable* and
    // *A window manager without window management adds no window-state record*.

    /// What the stub answers.
    #[derive(Clone, Copy)]
    enum Answer {
        Everything,
        LookupFails,
        LookupUnavailable,
        ActivityFails,
    }

    struct StubWindowManager(Answer);

    impl StubWindowManager {
        fn failed() -> PlatformError {
            PlatformError::OperationFailed {
                operation: "resolve X11 window by PID",
                details: Some("no window found for PID 4711".into()),
            }
        }
    }

    impl WindowManager for StubWindowManager {
        fn name(&self) -> &'static str {
            "stub"
        }
        fn resolve_window(&self, _node: &dyn UiNode) -> Result<WindowId, PlatformError> {
            match self.0 {
                Answer::LookupFails => Err(Self::failed()),
                Answer::LookupUnavailable => {
                    Err(PlatformError::CapabilityUnavailable { capability: "Wayland window manager", details: None })
                }
                Answer::Everything | Answer::ActivityFails => Ok(WindowId::new(0x2a)),
            }
        }
        fn geometry(&self, _id: WindowId) -> Result<WindowGeometry, PlatformError> {
            unreachable!()
        }
        fn is_active(&self, _id: WindowId) -> Result<bool, PlatformError> {
            match self.0 {
                Answer::ActivityFails => Err(PlatformError::OperationFailed {
                    operation: "read _NET_ACTIVE_WINDOW",
                    details: Some("connection lost".into()),
                }),
                _ => Ok(true),
            }
        }
        fn state(&self, _id: WindowId) -> Result<WindowState, PlatformError> {
            Ok(WindowState { visual: WindowVisualState::Maximized, topmost: true })
        }
        fn activate(&self, _id: WindowId) -> Result<(), PlatformError> {
            unreachable!()
        }
        fn close(&self, _id: WindowId) -> Result<(), PlatformError> {
            unreachable!()
        }
        fn minimize(&self, _id: WindowId) -> Result<(), PlatformError> {
            unreachable!()
        }
        fn maximize(&self, _id: WindowId) -> Result<(), PlatformError> {
            unreachable!()
        }
        fn restore(&self, _id: WindowId) -> Result<(), PlatformError> {
            unreachable!()
        }
        fn move_to(&self, _id: WindowId, _position: Point) -> Result<(), PlatformError> {
            unreachable!()
        }
        fn resize(&self, _id: WindowId, _size: Size) -> Result<(), PlatformError> {
            unreachable!()
        }
    }

    fn describe() -> String {
        "Frame \"Sidecar App\"".to_owned()
    }

    fn subject() -> Subject<'static> {
        Subject { bus_name: ":1.7", path: "/org/a11y/atspi/accessible/1", describe: &describe }
    }

    /// The four attributes as the provider reads them.
    fn read_all(answer: Answer) -> [bool; 4] {
        let window_manager = StubWindowManager(answer);
        let state = state(&window_manager, &StubNode, &subject());
        [
            is_active(&window_manager, &StubNode, &subject()),
            state.is_some_and(|state| state.is_minimized()),
            state.is_some_and(|state| state.is_maximized()),
            state.is_some_and(|state| state.topmost),
        ]
    }

    #[test]
    fn a_false_from_a_window_that_cannot_be_found_can_be_told_apart() {
        let (active, log) = logged(|| is_active(&StubWindowManager(Answer::LookupFails), &StubNode, &subject()));

        assert!(!active);
        assert!(warnings(&log).is_empty(), "{log}");
        let debug = at_level(&log, "DEBUG");
        assert_eq!(debug.len(), 1, "{log}");
        for expected in [
            "window=Frame \"Sidecar App\"",
            "bus_name=:1.7",
            "path=/org/a11y/atspi/accessible/1",
            "no window found for PID 4711",
            "IsActive, IsMinimized, IsMaximized and IsTopmost read False",
        ] {
            assert!(debug[0].contains(expected), "the record names `{expected}`: {}", debug[0]);
        }
    }

    #[test]
    fn a_window_whose_activity_cannot_be_read() {
        let (active, log) = logged(|| is_active(&StubWindowManager(Answer::ActivityFails), &StubNode, &subject()));

        assert!(!active);
        assert!(warnings(&log).is_empty(), "{log}");
        let debug = at_level(&log, "DEBUG");
        assert_eq!(debug.len(), 1, "{log}");
        for expected in ["window=Frame \"Sidecar App\"", "window_id=", "connection lost", "IsActive reads False"] {
            assert!(debug[0].contains(expected), "the record names `{expected}`: {}", debug[0]);
        }
    }

    #[test]
    fn a_window_manager_without_window_management_adds_no_record() {
        let (values, log) = logged(|| read_all(Answer::LookupUnavailable));

        assert_eq!(values, [false; 4]);
        assert!(log.is_empty(), "{log}");
    }

    #[test]
    fn a_window_the_window_manager_answers_for_adds_no_record() {
        let (values, log) = logged(|| read_all(Answer::Everything));

        assert_eq!(values, [true, false, true, true]);
        assert!(log.is_empty(), "{log}");
    }
}
