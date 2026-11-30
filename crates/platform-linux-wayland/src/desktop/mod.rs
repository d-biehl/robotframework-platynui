//! Wayland desktop information provider.
//!
//! Reads monitor data collected during initialization (via `wl_output` +
//! `xdg-output-manager`) and returns a [`DesktopInfo`] with real bounds.
//!
//! Wayland desktop coordinates are the compositor's logical layout, the space
//! in which it places its outputs and windows, and which toolkits, compositor
//! IPC, EIS and the layer shell use as well. A monitor's bounds are therefore
//! its logical position and size from `xdg_output`, and its scale factor says
//! how many physical pixels one logical pixel has.
//!
//! Submodules:
//! - [`display_config`] — compositor-specific D-Bus enrichment (Mutter, `KWin`)
//! - [`output_info`] — per-output data model

pub mod display_config;
pub mod output_info;

pub use output_info::OutputInfo;

use std::env;
use std::sync::Mutex;

use platynui_core::platform::{DesktopInfo, DesktopInfoProvider, MonitorInfo, PlatformError};
use platynui_core::types::Rect;
use platynui_core::ui::{DESKTOP_RUNTIME_ID, RuntimeId, TechnologyId};

use crate::connection;

// ---------------------------------------------------------------------------
//  Global output state
// ---------------------------------------------------------------------------

static OUTPUTS: Mutex<Option<Vec<OutputInfo>>> = Mutex::new(None);

/// Store the collected output information for later retrieval.
///
/// # Panics
///
/// Panics if the internal mutex is poisoned.
pub fn set_outputs(outputs: Vec<OutputInfo>) {
    let mut guard = OUTPUTS.lock().expect("desktop output mutex poisoned");
    *guard = Some(outputs);
}

/// Retrieve the stored output information.
///
/// # Panics
///
/// Panics if called before [`set_outputs`] or if the mutex is poisoned.
pub fn outputs() -> Vec<OutputInfo> {
    let guard = OUTPUTS.lock().expect("desktop output mutex poisoned");
    guard.as_ref().expect("Desktop outputs not initialized — call set_outputs() first").clone()
}

/// The bounding box of all outputs in the compositor's logical layout, or
/// `None` before the outputs are known or when there are none.
///
/// # Panics
///
/// Panics if the internal mutex is poisoned.
pub(crate) fn logical_layout() -> Option<Rect> {
    let guard = OUTPUTS.lock().expect("desktop output mutex poisoned");
    let monitors = monitor_infos(guard.as_ref()?);
    (!monitors.is_empty()).then(|| union_bounds(&monitors))
}

/// Clear output state during shutdown.
///
/// # Panics
///
/// Panics if the internal mutex is poisoned.
pub fn clear_outputs() {
    let mut guard = OUTPUTS.lock().expect("desktop output mutex poisoned");
    *guard = None;
}

pub struct WaylandDesktopInfo;

impl DesktopInfoProvider for WaylandDesktopInfo {
    fn desktop_info(&self) -> Result<DesktopInfo, PlatformError> {
        let monitors = monitor_infos(&outputs());
        let bounds = union_bounds(&monitors);
        let compositor = connection::compositor();

        Ok(DesktopInfo {
            runtime_id: RuntimeId::from(DESKTOP_RUNTIME_ID),
            name: format!("Wayland Desktop ({compositor})"),
            technology: TechnologyId::from("Wayland"),
            bounds,
            os_name: env::consts::OS.to_string(),
            os_version: linux_os_version(),
            monitors,
        })
    }
}

/// The monitors of `outputs`, in the compositor's logical layout.
fn monitor_infos(outputs: &[OutputInfo]) -> Vec<MonitorInfo> {
    outputs
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let bounds = Rect::new(
                f64::from(o.effective_x()),
                f64::from(o.effective_y()),
                f64::from(o.effective_width()),
                f64::from(o.effective_height()),
            );
            MonitorInfo {
                id: o.name.clone().unwrap_or_else(|| format!("wl-output-{i}")),
                name: o.description.clone(),
                bounds,
                // Wayland has no "primary" concept; the compositor-specific
                // D-Bus query (Mutter, KWin) sets it where there is one.
                is_primary: o.is_primary,
                scale_factor: Some(o.effective_scale()),
            }
        })
        .collect()
}

fn linux_os_version() -> String {
    rustix::system::uname().release().to_string_lossy().into_owned()
}

/// Compute the union bounding rectangle across all monitors.
fn union_bounds(monitors: &[MonitorInfo]) -> Rect {
    let Some(first) = monitors.first() else {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    };

    let mut union = first.bounds;
    for m in &monitors[1..] {
        let x0 = union.x().min(m.bounds.x());
        let y0 = union.y().min(m.bounds.y());
        let x1 = (union.x() + union.width()).max(m.bounds.x() + m.bounds.width());
        let y1 = (union.y() + union.height()).max(m.bounds.y() + m.bounds.height());
        union = Rect::new(x0, y0, x1 - x0, y1 - y0);
    }
    union
}

#[cfg(test)]
mod tests {
    use super::*;
    use wayland_client::protocol::wl_output::Transform;

    /// An output as `wl_output` and `xdg_output` describe it: its current
    /// mode, transform and integer scale, and its logical geometry.
    fn output(name: &str, mode: (i32, i32), transform: Transform, logical: Option<(i32, i32, i32, i32)>) -> OutputInfo {
        OutputInfo {
            name: Some(name.into()),
            width: mode.0,
            height: mode.1,
            scale: 2,
            transform: Some(transform),
            logical_x: logical.map(|l| l.0),
            logical_y: logical.map(|l| l.1),
            logical_width: logical.map(|l| l.2),
            logical_height: logical.map(|l| l.3),
            ..OutputInfo::default()
        }
    }

    fn bounds(monitors: &[MonitorInfo]) -> Vec<(String, Rect)> {
        monitors.iter().map(|monitor| (monitor.id.clone(), monitor.bounds)).collect()
    }

    // ── Spec: *Wayland desktop coordinates are the compositor's logical
    //    layout* ──────────────────────────────────────────────────────────

    #[test]
    fn outputs_offset_without_a_flush_neighbour_keep_their_logical_place() {
        let outputs = [
            output("DP-11", (3840, 2160), Transform::_270, Some((0, 0, 1728, 3072))),
            output("HDMI-A-1", (3840, 2160), Transform::Normal, Some((1728, 465, 3072, 1728))),
            output("DP-9", (3840, 2160), Transform::Normal, Some((4800, 465, 3072, 1728))),
        ];
        let monitors = monitor_infos(&outputs);
        assert_eq!(
            bounds(&monitors),
            [
                ("DP-11".to_owned(), Rect::new(0.0, 0.0, 1728.0, 3072.0)),
                ("HDMI-A-1".to_owned(), Rect::new(1728.0, 465.0, 3072.0, 1728.0)),
                ("DP-9".to_owned(), Rect::new(4800.0, 465.0, 3072.0, 1728.0)),
            ]
        );
        assert_eq!(union_bounds(&monitors), Rect::new(0.0, 0.0, 7872.0, 3072.0));
        for monitor in &monitors {
            assert_eq!(monitor.scale_factor, Some(1.25), "{}", monitor.id);
        }
    }

    #[test]
    fn a_layout_left_of_the_origin_keeps_its_negative_positions() {
        let outputs = [
            output("left", (1920, 1080), Transform::Normal, Some((-1920, 0, 1920, 1080))),
            output("right", (1920, 1080), Transform::Normal, Some((0, 0, 1920, 1080))),
        ];
        let monitors = monitor_infos(&outputs);
        assert_eq!(monitors[0].bounds, Rect::new(-1920.0, 0.0, 1920.0, 1080.0));
        assert_eq!(union_bounds(&monitors), Rect::new(-1920.0, 0.0, 3840.0, 1080.0));
    }

    #[test]
    fn without_xdg_output_a_monitor_is_placed_by_wl_output() {
        let mut only = output("HDMI-A-2", (3840, 2160), Transform::Normal, None);
        only.x = 1920;
        let monitors = monitor_infos(&[only]);
        assert_eq!(monitors[0].bounds, Rect::new(1920.0, 0.0, 1920.0, 1080.0), "mode divided by the integer scale");
        assert_eq!(monitors[0].scale_factor, Some(2.0));
    }
}
