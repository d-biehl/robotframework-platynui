//! AT-SPI2 `UiTree` provider for Unix desktops.
//!
//! Provides a blocking D-Bus integration to query the accessibility tree on
//! Linux/X11 systems. Structural events (`object:state-changed`,
//! `object:children-changed`) are consumed on a dedicated background connection
//! to surface transient popups — context menus and friends — that toolkits do
//! not expose to a top-down `GetChildren` walk (see `popups.rs`). Full
//! `WindowSurface` integration will follow in later phases.

pub(crate) mod clearable_cell;
pub(crate) mod error;

mod connection;
mod extents;
mod identity;
mod node;
#[cfg(test)]
mod pidns_harness;
mod popups;
#[cfg(test)]
mod test_log;
mod timeout;

use crate::clearable_cell::ClearableCell;
use crate::connection::connect_a11y_bus_with;
use crate::error::AtspiError;
use crate::extents::InjectedWindowManager;
use crate::node::AtspiNode;
use crate::popups::{PopupRegistry, PopupWatcher, popup_is_live};
use atspi_common::{ObjectRefOwned, Role};
use atspi_connection::AccessibilityConnection;
use atspi_proxies::accessible::AccessibleProxy;
use platynui_core::config::{ConfigMap, ConfigTypeMismatch, RuntimeConfig};
use platynui_core::platform::{WindowId, WindowManager};
use platynui_core::provider::{ProviderDescriptor, ProviderError, ProviderKind, UiTreeProvider, UiTreeProviderFactory};
use platynui_core::types::{Point, Rect};
use platynui_core::ui::{TechnologyId, UiNode};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tracing::{debug, info, trace, warn};
use zbus::proxy::CacheProperties;

use crate::timeout::{
    AppTimeouts, Loss, TIMEOUT_CALL, block_on_app_call, block_on_timeout_call, block_on_timeout_init,
    block_on_timeout_unlatched,
};

pub const PROVIDER_ID: &str = "atspi";
pub const PROVIDER_NAME: &str = "AT-SPI2";
pub static TECHNOLOGY: LazyLock<TechnologyId> = LazyLock::new(|| TechnologyId::from("AT-SPI2"));

const REGISTRY_BUS: &str = "org.a11y.atspi.Registry";
const ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";

static DESCRIPTOR: LazyLock<ProviderDescriptor> = LazyLock::new(|| {
    ProviderDescriptor::new(PROVIDER_ID, PROVIDER_NAME, TechnologyId::from("AT-SPI2"), ProviderKind::Native)
});

pub struct AtspiFactory;

impl UiTreeProviderFactory for AtspiFactory {
    fn descriptor(&self) -> &ProviderDescriptor {
        &DESCRIPTOR
    }

    fn create(&self, config: &RuntimeConfig) -> Result<Arc<dyn UiTreeProvider>, ProviderError> {
        Ok(Arc::new(Self::build(config)))
    }
}

/// This provider's section of the configuration, in the form diagnostics name it.
const COMPONENT: &str = "providers.atspi";
/// `providers.atspi.bus_address`: the accessibility bus to connect to.
const BUS_ADDRESS_KEY: &str = "bus_address";
/// `providers.atspi.surface_popups`: event-driven popup surfacing.
const SURFACE_POPUPS_KEY: &str = "surface_popups";

impl AtspiFactory {
    /// Build a concrete provider from `config` — split out from `create` so the
    /// config → `bus_address` wiring is unit-testable without a live bus.
    ///
    /// The section is checked first, before anything is built: an unknown key
    /// and a value of the wrong type are warned about, and the default applies.
    fn build(config: &RuntimeConfig) -> AtspiProvider {
        let settings = config.provider(PROVIDER_ID);
        let unknown = settings.map(|settings| settings.unknown_keys(&[BUS_ADDRESS_KEY, SURFACE_POPUPS_KEY]));
        for key in unknown.unwrap_or_default() {
            warn!(component = COMPONENT, key = %key, "unknown setting; it is ignored");
        }
        let bus_address = setting(settings, |settings| settings.try_str(BUS_ADDRESS_KEY)).map(str::to_owned);
        // Rollback switch for event-driven popup surfacing: `providers.atspi.
        // surface_popups = false` reverts to pure top-down traversal.
        let surface_popups = setting(settings, |settings| settings.try_bool(SURFACE_POPUPS_KEY)).unwrap_or(true);
        AtspiProvider::new(bus_address, surface_popups)
    }
}

/// One setting of this provider's section, or `None` — absent, or of the wrong
/// type, which is warned about so the default can apply.
fn setting<'a, T>(
    settings: Option<&'a ConfigMap>,
    read: impl FnOnce(&'a ConfigMap) -> Result<Option<T>, ConfigTypeMismatch>,
) -> Option<T> {
    read(settings?).unwrap_or_else(|mismatch| {
        warn!(
            component = COMPONENT,
            key = %mismatch.key,
            expected = mismatch.expected,
            found = mismatch.found,
            "setting has the wrong type; the default applies"
        );
        None
    })
}

pub struct AtspiProvider {
    descriptor: &'static ProviderDescriptor,
    conn: ClearableCell<Arc<AccessibilityConnection>>,
    is_shutdown: AtomicBool,
    /// Explicit AT-SPI bus address from `providers.atspi.bus_address`; `None`
    /// falls back to `AT_SPI_BUS_ADDRESS` / default discovery.
    bus_address: Option<String>,
    /// Per-runtime window manager injected via [`UiTreeProvider::set_window_manager`]
    /// after the runtime builds its platform bundle. Threaded into every
    /// top-level window node so window operations target this runtime's session
    /// instead of a process-global. Empty until injected (e.g. when the
    /// provider is used without a runtime).
    window_manager: ClearableCell<InjectedWindowManager>,
    /// Event-driven popup surfacing (`providers.atspi.surface_popups`, default
    /// on). Off = pure top-down traversal, the pre-event behaviour.
    surface_popups: bool,
    /// Transient popups discovered by the event worker, merged into their
    /// owner's children during enumeration.
    popups: Arc<PopupRegistry>,
    /// The background event worker feeding `popups`. Started (once) with the
    /// provider connection, stopped on `shutdown()`.
    popup_watcher: Mutex<Option<PopupWatcher>>,
    /// Whether starting the worker was already attempted; a failed start is
    /// logged once and not retried on every call.
    popup_watcher_started: AtomicBool,
    /// The applications whose calls time out, and what enumeration learned
    /// about each of them, keyed by bus name. Handed to every node like
    /// `popups`, and pruned against the registry at each enumeration.
    timeouts: Arc<AppTimeouts>,
}

impl AtspiProvider {
    fn new(bus_address: Option<String>, surface_popups: bool) -> Self {
        Self {
            descriptor: &DESCRIPTOR,
            conn: ClearableCell::new(),
            is_shutdown: AtomicBool::new(false),
            bus_address,
            window_manager: ClearableCell::new(),
            surface_popups,
            popups: Arc::new(PopupRegistry::new()),
            popup_watcher: Mutex::new(None),
            popup_watcher_started: AtomicBool::new(false),
            timeouts: Arc::new(AppTimeouts::new()),
        }
    }

    fn connection(&self) -> Result<Arc<AccessibilityConnection>, AtspiError> {
        if self.is_shutdown.load(Ordering::Acquire) {
            return Err(AtspiError::Shutdown);
        }
        let bus_address = self.bus_address.as_deref();
        let conn = self.conn.get_or_try_init(|| Ok(Arc::new(connect_a11y_bus_with(bus_address)?)))?;
        self.ensure_popup_watcher();
        Ok(conn)
    }

    /// Lazily start the popup event worker alongside the provider connection.
    /// Registering for events must happen *before* a popup opens — toolkits only
    /// create popup accessibles while an AT client is registered (the observer
    /// effect), so waiting until someone queries a popup would be too late.
    fn ensure_popup_watcher(&self) {
        if !self.surface_popups || self.popup_watcher_started.swap(true, Ordering::AcqRel) {
            return;
        }
        match PopupWatcher::spawn(self.bus_address.as_deref(), Arc::clone(&self.popups)) {
            Ok(watcher) => {
                *self.popup_watcher.lock().expect("popup watcher mutex poisoned") = Some(watcher);
                info!("AT-SPI popup event worker started");
            }
            Err(err) => {
                warn!(%err, "transient popups will not be surfaced: event worker failed to start");
            }
        }
    }

    /// The registry handed to nodes; `None` when popup surfacing is disabled,
    /// which keeps enumeration on the exact pre-event code path.
    fn popups_handle(&self) -> Option<Arc<PopupRegistry>> {
        self.surface_popups.then(|| Arc::clone(&self.popups))
    }
}

impl UiTreeProvider for AtspiProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        self.descriptor
    }

    fn set_window_manager(&self, window_manager: Arc<dyn WindowManager>) {
        // Set-once (first-writer-wins via ClearableCell); the runtime calls
        // this exactly once after building its platform bundle.
        self.window_manager.set(InjectedWindowManager::new(window_manager));
    }

    fn shutdown(&self) {
        if self.is_shutdown.swap(true, Ordering::AcqRel) {
            return; // already shut down
        }
        info!("AT-SPI provider shutting down");
        if let Some(mut watcher) = self.popup_watcher.lock().expect("popup watcher mutex poisoned").take() {
            watcher.stop();
        }
        // The watcher's worker forgot its own connection as it exited; this one
        // is the provider's, and nothing else in the process is touched.
        if let Some(conn) = self.conn.get() {
            identity::forget(conn.connection());
        }
        self.conn.clear();
    }

    fn get_nodes(
        &self,
        parent: Arc<dyn UiNode>,
    ) -> Result<Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send>, ProviderError> {
        let conn = self.connection()?;
        let proxy = block_on_timeout_init(
            "build registry AccessibleProxy",
            AccessibleProxy::builder(conn.connection())
                .cache_properties(CacheProperties::No)
                .destination(REGISTRY_BUS)
                .map_err(|err| AtspiError::dbus("registry destination", &err))?
                .path(ROOT_PATH)
                .map_err(|err| AtspiError::dbus("registry path", &err))?
                .build(),
        )
        .ok_or_else(|| AtspiError::timeout("registry proxy build"))?
        .map_err(|err| AtspiError::dbus("registry proxy", &err))?;

        let children = block_on_timeout_init("Registry Accessible.GetChildren", proxy.get_children())
            .ok_or_else(|| AtspiError::timeout("registry children"))?
            .map_err(|err| AtspiError::dbus("registry children", &err))?;

        // An application instance that left the registry ends its timeout
        // episode; unique bus names are not reused, so a restart is new.
        let registered: HashSet<&str> = children.iter().filter_map(ObjectRefOwned::name_as_str).collect();
        self.timeouts.retain(|bus_name| registered.contains(bus_name));

        let parent = Arc::clone(&parent);
        let conn = conn.clone();
        let window_manager = self.window_manager.get();
        let popups = self.popups_handle();
        let timeouts = Arc::clone(&self.timeouts);
        Ok(Box::new(children.into_iter().filter_map(move |child| {
            if AtspiNode::is_null_object(&child) {
                return None;
            }
            let app_bus = child.name_as_str().unwrap_or("<unknown>").to_string();
            let app_start = std::time::Instant::now();

            // Classify this application's D-Bus connection and skip it when it
            // is our own process.
            let peer = identity::peer_of(conn.connection(), child.name_as_str()?);
            if peer.is_own {
                debug!(app = %app_bus, pid = ?peer.number, "skipped own process");
                return None;
            }
            timeouts.learned(&app_bus, None, peer.number);

            // Build a single proxy per registered application and
            // pre-resolve the essential properties (child_count,
            // interfaces, role, name) in one batch.  This avoids
            // duplicate proxy builds and D-Bus roundtrips later when
            // the tree view queries has_children / label / role.
            let name = child.name_as_str()?;
            let proxy = block_on_timeout_unlatched(
                "build AccessibleProxy",
                TIMEOUT_CALL,
                AccessibleProxy::builder(conn.connection())
                    .cache_properties(CacheProperties::No)
                    .destination(name)
                    .ok()?
                    .path(child.path_as_str())
                    .ok()?
                    .build(),
            )?
            .ok()?;

            // Filter zombie registrations / empty toolkits. A timeout here
            // leaves the application out of this enumeration.
            let child_count = block_on_app_call(
                &timeouts,
                name,
                "Accessible.ChildCount",
                TIMEOUT_CALL,
                Loss::Application,
                proxy.child_count(),
            )?
            .ok()?;
            if child_count == 0 {
                trace!(app = %app_bus, "skipped (0 children)");
                return None;
            }

            // Pre-resolve interfaces, role, and name using the same
            // proxy so that AtspiNode caches are warm on first access.
            let interfaces = block_on_timeout_call(&timeouts, name, "Accessible.GetInterfaces", proxy.get_interfaces())
                .and_then(std::result::Result::ok);
            let role = block_on_timeout_call(&timeouts, name, "Accessible.GetRole", proxy.get_role())
                .and_then(std::result::Result::ok)
                .unwrap_or(Role::Invalid);
            let node_name = node::application_name(
                block_on_timeout_call(&timeouts, name, "Accessible.Name", proxy.name())
                    .and_then(std::result::Result::ok),
            );
            timeouts.learned(name, Some(node_name.as_str()).filter(|app_name| !app_name.is_empty()), None);

            let node = AtspiNode::new_application(
                conn.clone(),
                child,
                Some(&parent),
                window_manager.clone(),
                popups.clone(),
                Arc::clone(&timeouts),
            );
            // Seed caches directly — no additional D-Bus calls inside.
            node.seed_application(child_count, interfaces, role, node_name.clone(), peer.local_number);

            let elapsed = app_start.elapsed();
            // Milliseconds of one app resolution fit in u64 (~584 million years).
            #[allow(clippy::cast_possible_truncation)]
            let elapsed_ms = elapsed.as_millis() as u64;
            trace!(
                app = %app_bus,
                name = node_name.as_str(),
                children = child_count,
                elapsed_ms,
                "get_nodes: resolved app",
            );
            if elapsed.as_millis() > 1000 {
                debug!(bus_name = %app_bus, elapsed_ms, "application resolution was slow");
            }

            Some(node as Arc<dyn UiNode>)
        })))
    }

    fn element_at_point(&self, point: Point) -> Result<Option<Arc<dyn UiNode>>, ProviderError> {
        if self.is_shutdown.load(Ordering::Acquire) {
            return Err(ProviderError::CommunicationFailure {
                channel: "atspi",
                details: Some(AtspiError::Shutdown.to_string()),
            });
        }

        // Window-level z-order is authoritative from the platform window manager
        // (X11 EWMH stacking / the PlatynUI compositor). AT-SPI has no
        // cross-application window-stacking view, so without a window manager we
        // cannot pick the correct application and report the hit-test unsupported.
        let Some(window_manager) = self.window_manager.get() else {
            return Err(ProviderError::UnsupportedOperation {
                operation: "element_at_point",
                details: Some("no window manager for window-level hit-test".into()),
            });
        };
        let hit = window_manager.window_at_point(point).map_err(|err| ProviderError::CommunicationFailure {
            channel: "window manager",
            details: Some(err.to_string()),
        })?;
        let Some(hit) = hit else {
            return Ok(None);
        };
        // Correlating the native window to its AT-SPI application needs a PID.
        let Some(pid) = hit.pid else {
            debug!(?point, "window_at_point returned a window without a PID; cannot correlate to AT-SPI");
            return Ok(None);
        };
        // Ownership is not decided here. The window system already skipped a
        // window of the asking process — the X11 window manager and the
        // PlatynUI compositor both do, from their own view of both sides — and
        // `pid` is a number the window's client reported in *its* namespace,
        // which says nothing about ours. Comparing it with our own PID could only
        // undo that decision, and under a PID collision it did.

        let conn = self.connection()?;
        let Some(app_obj) = application_for_pid(&conn, &self.timeouts, pid) else {
            debug!(pid, ?point, "no AT-SPI application matched the window PID");
            return Ok(None);
        };

        let window_manager = Some(window_manager);
        let popups = self.popups_handle();
        let timeouts = &self.timeouts;
        let app_node: Arc<dyn UiNode> = AtspiNode::new_application(
            conn.clone(),
            app_obj.clone(),
            None,
            window_manager.clone(),
            popups.clone(),
            Arc::clone(timeouts),
        );
        // Geometric subtree search within the WM-selected application, scoped to
        // the hit window's frame when one matches (see `descend_to_point`).
        Ok(Some(descend_to_point(
            &conn,
            window_manager.as_ref(),
            popups.as_ref(),
            timeouts,
            &app_node,
            app_obj,
            point,
            hit.id,
        )))
    }
}

/// Resolve the AT-SPI application accessible whose D-Bus connection belongs to
/// `target_pid`, by enumerating the registry's application children.
///
/// `target_pid` is the number the window system reports for the window's owner,
/// and it is compared with the number the bus daemon reports for each
/// application — never with our own, and never through the connection's
/// verdict. Both are values in the application's namespace under the supported
/// topology, so the comparison stays within one namespace even where neither is
/// valid in ours; requiring a locally valid number here would stop resolving the
/// co-located application of a sidecar deployment. A side with no number never
/// matches, and `0` is no number.
fn application_for_pid(
    conn: &Arc<AccessibilityConnection>,
    timeouts: &AppTimeouts,
    target_pid: u32,
) -> Option<ObjectRefOwned> {
    if target_pid == 0 {
        return None;
    }
    let proxy = block_on_timeout_init(
        "build registry AccessibleProxy",
        AccessibleProxy::builder(conn.connection())
            .cache_properties(CacheProperties::No)
            .destination(REGISTRY_BUS)
            .ok()?
            .path(ROOT_PATH)
            .ok()?
            .build(),
    )?
    .ok()?;
    let children = block_on_timeout_init("Registry Accessible.GetChildren", proxy.get_children())?.ok()?;
    // A single process can register more than one AT-SPI application root
    // (Qt notably registers an empty/transient root alongside the real one).
    // Prefer the populated registration — the same reason `get_nodes` skips
    // 0-child apps — and only fall back to an empty match if none has children.
    let mut fallback: Option<ObjectRefOwned> = None;
    for child in children {
        if AtspiNode::is_null_object(&child) {
            continue;
        }
        let Some(bus_name) = child.name_as_str().map(str::to_owned) else {
            continue;
        };
        // The daemon's number for this application, never `0`, and absent when
        // it cannot tell — so an application it cannot see matches nothing.
        let app_pid = identity::peer_of(conn.connection(), &bus_name).number;
        if app_pid != Some(target_pid) {
            continue;
        }
        if node::accessible_children(conn.as_ref(), timeouts, &child).is_empty() {
            fallback.get_or_insert(child);
        } else {
            return Some(child);
        }
    }
    fallback
}

/// Resolve the accessible under `point` within the application by searching its
/// AT-SPI tree for the smallest-area node whose screen bounds contain the point.
///
/// Scope: when a top-level frame maps to the window `window_at_point` selected
/// (`target_window`), the search is confined to that frame — this keeps
/// multi-window apps correct (hovering a child dialog resolves the dialog, not
/// the main window). Otherwise — notably when the hit window is an
/// override-redirect popup (a menu or context menu) that has no managed frame —
/// the whole application tree is searched, because such popups are nested inside
/// the owning frame's subtree (or exposed as a separate popup frame) and are
/// drawn larger than, and outside, that frame's bounds.
///
/// The search is a geometric bounds descent, not the native
/// `Component.GetAccessibleAtPoint`: the native hit-test proved unreliable
/// across toolkits (Qt reports bad screen extents; AccessKit returns the widget
/// *beneath* an overlay), whereas resolving each node's toolkit-aware
/// `Control:Bounds` and picking the smallest containing box — a popup's before
/// anything beneath it (see `SubtreeHit::beats`) — reaches menu items
/// regardless of how the toolkit exposes the popup. It is deliberately *not*
/// pruned by parent bounds, so a menu drawn outside its owning frame is still
/// reached; a node budget guards against pathological trees.
fn descend_to_point(
    conn: &Arc<AccessibilityConnection>,
    window_manager: Option<&InjectedWindowManager>,
    popups: Option<&Arc<PopupRegistry>>,
    timeouts: &Arc<AppTimeouts>,
    app_node: &Arc<dyn UiNode>,
    app_obj: ObjectRefOwned,
    point: Point,
    target_window: WindowId,
) -> Arc<dyn UiNode> {
    let mut budget = SUBTREE_SEARCH_BUDGET;

    // Event-discovered transient popups (an open context menu) first: a shown
    // popup is drawn above every frame and holds the pointer grab, so a hit
    // inside it wins outright. The WM cannot make this call — the popup window
    // is override-redirect and not in the managed client list, so
    // `window_at_point` reports the frame *beneath* the popup and the scoped
    // frame search below would resolve the widget under the menu instead.
    if let Some(hit) = popup_at_point(conn, window_manager, popups, timeouts, app_node, &app_obj, point, &mut budget) {
        return hit;
    }

    let (root_node, root_obj) =
        match frame_for_window(conn, window_manager, popups, timeouts, app_node, &app_obj, target_window) {
            Some(frame) => frame,
            None => (Arc::clone(app_node), app_obj),
        };

    let mut best: Option<SubtreeHit> = None;
    search_subtree(conn, window_manager, popups, timeouts, &root_node, &root_obj, point, 0, &mut budget, &mut best);
    best.map_or(root_node, |hit| hit.node)
}

/// The best hit inside any transient popup grafted under the application, or
/// `None` when no shown popup (or nothing inside one) contains `point`. The
/// popup node itself is a candidate too, so a point over a menu's padding
/// resolves the menu rather than the widget beneath it.
fn popup_at_point(
    conn: &Arc<AccessibilityConnection>,
    window_manager: Option<&InjectedWindowManager>,
    popups: Option<&Arc<PopupRegistry>>,
    timeouts: &Arc<AppTimeouts>,
    app_node: &Arc<dyn UiNode>,
    app_obj: &ObjectRefOwned,
    point: Point,
    budget: &mut u32,
) -> Option<Arc<dyn UiNode>> {
    let registry = popups?;
    let mut popup_objs = Vec::new();
    registry.merge_into(app_obj, &mut popup_objs, |popup| popup_is_live(conn.as_ref(), timeouts, popup));

    let mut best: Option<SubtreeHit> = None;
    for popup_obj in popup_objs {
        let popup = AtspiNode::new(
            conn.clone(),
            popup_obj.clone(),
            Some(app_node),
            window_manager.cloned(),
            popups.cloned(),
            Arc::clone(timeouts),
        );
        popup.hold_parent(Arc::clone(app_node));
        let popup_node: Arc<dyn UiNode> = popup.clone();
        if let Some(bounds) = node_screen_bounds(&popup_node)
            && bounds.contains(point)
            && node_is_pickable(&popup_node)
        {
            let hit = SubtreeHit {
                node: Arc::clone(&popup_node),
                area: bounds.width() * bounds.height(),
                depth: 0,
                popup_depth: popup.popup_depth(),
            };
            if best.as_ref().is_none_or(|cur| hit.beats(cur)) {
                best = Some(hit);
            }
        }
        search_subtree(conn, window_manager, popups, timeouts, &popup_node, &popup_obj, point, 0, budget, &mut best);
    }
    best.map(|hit| hit.node)
}

/// Cap on nodes visited by the geometric subtree search, so a pathological or
/// very large accessibility tree cannot make an interactive hit-test hang.
const SUBTREE_SEARCH_BUDGET: u32 = 5000;

/// Best match tracked during the geometric subtree search: the built node, the
/// area of its bounds, its depth below the search root (for tie-breaking), and
/// how many popups it is drawn in.
struct SubtreeHit {
    node: Arc<dyn UiNode>,
    area: f64,
    depth: usize,
    popup_depth: u32,
}

impl SubtreeHit {
    /// Whether this hit is the better answer for the point than `other`.
    ///
    /// A hit inside a popup wins over every hit outside it, and a hit in a
    /// popup opened from another wins over one in that other: a popup is
    /// drawn above the widgets it was opened from, so the smallest box alone
    /// is not enough — a label beneath a menu item can be smaller than the
    /// item. Within one popup level the smallest area wins (the most specific
    /// box), and on a tie the deeper node (the one closest to the leaf under
    /// the cursor). A tie is an exactly equal area: both products come from
    /// the same bounds arithmetic, so no epsilon is wanted.
    #[allow(clippy::float_cmp)]
    fn beats(&self, other: &Self) -> bool {
        if self.popup_depth != other.popup_depth {
            return self.popup_depth > other.popup_depth;
        }
        self.area < other.area || (self.area == other.area && self.depth > other.depth)
    }
}

/// The application's top-level frame that maps to `target_window`, or `None`
/// when no managed frame matches (e.g. the hit window is an override-redirect
/// popup, which the window manager does not expose as a client).
fn frame_for_window(
    conn: &Arc<AccessibilityConnection>,
    window_manager: Option<&InjectedWindowManager>,
    popups: Option<&Arc<PopupRegistry>>,
    timeouts: &Arc<AppTimeouts>,
    app_node: &Arc<dyn UiNode>,
    app_obj: &ObjectRefOwned,
    target_window: WindowId,
) -> Option<(Arc<dyn UiNode>, ObjectRefOwned)> {
    let wm = window_manager?;
    for frame_obj in node::accessible_children(conn.as_ref(), timeouts, app_obj) {
        if AtspiNode::is_null_object(&frame_obj) {
            continue;
        }
        let frame_node: Arc<dyn UiNode> = {
            let node = AtspiNode::new(
                conn.clone(),
                frame_obj.clone(),
                Some(app_node),
                window_manager.cloned(),
                popups.cloned(),
                Arc::clone(timeouts),
            );
            node.hold_parent(Arc::clone(app_node));
            node
        };
        if wm.resolve_window(frame_node.as_ref()).is_ok_and(|wid| wid == target_window) {
            return Some((frame_node, frame_obj));
        }
    }
    None
}

/// Recursively search `node`'s subtree for the smallest-area accessible whose
/// screen bounds contain `point`, updating `best`. Every visited child is built
/// with its parent wired and held alive (`hold_parent`), so returning the winner
/// keeps its whole ancestor chain walkable for tree reveal. `budget` is
/// decremented per visited node and stops the search at zero.
fn search_subtree(
    conn: &Arc<AccessibilityConnection>,
    window_manager: Option<&InjectedWindowManager>,
    popups: Option<&Arc<PopupRegistry>>,
    timeouts: &Arc<AppTimeouts>,
    node: &Arc<dyn UiNode>,
    obj: &ObjectRefOwned,
    point: Point,
    depth: usize,
    budget: &mut u32,
    best: &mut Option<SubtreeHit>,
) {
    let mut child_objs = node::accessible_children(conn.as_ref(), timeouts, obj);
    // Include event-discovered transient popups grafted under this node (e.g.
    // an open context menu), so the hit-test reaches their items exactly like
    // tree enumeration does.
    if let Some(registry) = popups {
        registry.merge_into(obj, &mut child_objs, |popup| popup_is_live(conn.as_ref(), timeouts, popup));
    }
    for child_obj in child_objs {
        if *budget == 0 {
            return;
        }
        if AtspiNode::is_null_object(&child_obj) {
            continue;
        }
        *budget -= 1;
        let child = AtspiNode::new(
            conn.clone(),
            child_obj.clone(),
            Some(node),
            window_manager.cloned(),
            popups.cloned(),
            Arc::clone(timeouts),
        );
        child.hold_parent(Arc::clone(node));
        let child_node: Arc<dyn UiNode> = child.clone();
        let child_depth = depth + 1;
        if let Some(bounds) = node_screen_bounds(&child_node)
            && bounds.contains(point)
            && node_is_pickable(&child_node)
        {
            let hit = SubtreeHit {
                node: Arc::clone(&child_node),
                area: bounds.width() * bounds.height(),
                depth: child_depth,
                popup_depth: child.popup_depth(),
            };
            if best.as_ref().is_none_or(|cur| hit.beats(cur)) {
                *best = Some(hit);
            }
        }
        search_subtree(
            conn,
            window_manager,
            popups,
            timeouts,
            &child_node,
            &child_obj,
            point,
            child_depth,
            budget,
            best,
        );
    }
}

/// Screen bounds of a node via its `Control:Bounds` attribute (toolkit-aware
/// extents resolution).
fn node_screen_bounds(node: &Arc<dyn UiNode>) -> Option<Rect> {
    use platynui_core::ui::{Namespace, UiValue, attribute_names::element};
    match node.attribute(Namespace::Control, element::BOUNDS)?.value() {
        UiValue::Rect(rect) => Some(rect),
        _ => None,
    }
}

/// Whether a node may be *selected* as the hit result. A node whose bounds
/// geometrically contain the point but which is not actually shown on screen
/// (hidden widget, closed-menu item still laid out in the tree) SHALL NOT be
/// picked. Only the candidate check is gated — the search still recurses into
/// such a node, since a shown child can live under a parent the toolkit reports
/// as not visible.
///
/// Gated on `Control:IsVisible` and `Control:IsInView`. Both are excluded only
/// when *explicitly* false: a missing or non-boolean value is treated as
/// visible, so a provider that does not report the attribute does not make
/// everything unpickable. `IsInView` is false exactly when nothing of the node
/// can be seen (spec `element-visible-area`), so a tab scrolled out of its tab
/// list, whose stale bounds may still cover the point, is skipped, while a
/// partly visible node stays pickable.
fn node_is_pickable(node: &Arc<dyn UiNode>) -> bool {
    use platynui_core::ui::{Namespace, UiValue, attribute_names::element};
    let is_false =
        |name| matches!(node.attribute(Namespace::Control, name).map(|a| a.value()), Some(UiValue::Bool(false)));
    !is_false(element::IS_VISIBLE) && !is_false(element::IS_IN_VIEW)
}

pub static ATSPI_FACTORY: AtspiFactory = AtspiFactory;

// Auto-register the AT-SPI provider when linked.
platynui_core::register_provider!(&ATSPI_FACTORY);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_log::{logged, warnings};
    use platynui_core::config::{ConfigMap, RuntimeConfig};
    use platynui_core::ui::{Namespace, PatternName, RuntimeId, UiAttribute};
    use std::sync::Weak;

    /// Stands in for the runtime's desktop node. `get_nodes` needs one to be
    /// called at all; the test is about what happens before it is touched.
    struct DesktopStub(RuntimeId);

    impl UiNode for DesktopStub {
        fn namespace(&self) -> Namespace {
            Namespace::Control
        }
        fn role(&self) -> &'static str {
            "Desktop"
        }
        fn name(&self) -> String {
            String::new()
        }
        fn runtime_id(&self) -> &RuntimeId {
            &self.0
        }
        fn parent(&self) -> Option<Weak<dyn UiNode>> {
            None
        }
        fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
            Box::new(std::iter::empty())
        }
        fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
            Box::new(std::iter::empty())
        }
        fn supported_patterns(&self) -> Vec<PatternName> {
            Vec::new()
        }
        fn invalidate(&self) {}
    }

    /// Spec: *An unreachable accessibility bus is reported, not mistaken for an
    /// empty bus*. The provider must surface the failure, naming the bus, rather
    /// than enumerate nothing — which the runtime could not tell from a bus with
    /// no applications on it.
    ///
    /// Spec: *A failure returned to the caller is not reported again*. The
    /// failure is returned, so the provider logs no warning or error for it.
    #[test]
    fn an_unreachable_bus_is_an_error_naming_it_not_an_empty_tree() {
        let path = std::env::temp_dir().join(format!("platynui-no-a11y-bus-provider-{}", std::process::id()));
        let address = format!("unix:path={}", path.display());
        let providers = ConfigMap::new()
            .with("atspi", ConfigMap::new().with("bus_address", address.as_str()).with("surface_popups", false));
        let provider = AtspiFactory::build(&RuntimeConfig::new(ConfigMap::new(), providers));
        let desktop: Arc<dyn UiNode> = Arc::new(DesktopStub(RuntimeId::from("desktop")));

        let (result, log) = logged(|| provider.get_nodes(desktop));
        let Err(err) = result else {
            panic!("an unreachable bus must not enumerate as an empty tree");
        };
        assert!(err.to_string().contains(&path.display().to_string()), "the error must name the bus: {err}");
        assert!(
            warnings(&log).is_empty() && !log.contains(" ERROR "),
            "a returned failure is not logged above debug: {log}"
        );
    }

    #[test]
    fn factory_reads_configured_bus_address() {
        let providers = ConfigMap::new()
            .with("atspi", ConfigMap::new().with("bus_address", "unix:path=/run/user/1000/at-spi/bus_1"));
        let config = RuntimeConfig::new(ConfigMap::new(), providers);
        assert_eq!(AtspiFactory::build(&config).bus_address.as_deref(), Some("unix:path=/run/user/1000/at-spi/bus_1"));
    }

    #[test]
    fn factory_defaults_to_env_discovery_without_config() {
        // No providers.atspi.bus_address → None → connect_a11y_bus_with falls back to env/default.
        assert_eq!(AtspiFactory::build(&RuntimeConfig::default()).bus_address, None);
    }

    #[test]
    fn surface_popups_defaults_on_and_can_be_disabled() {
        assert!(AtspiFactory::build(&RuntimeConfig::default()).surface_popups);

        let providers = ConfigMap::new().with("atspi", ConfigMap::new().with("surface_popups", false));
        let config = RuntimeConfig::new(ConfigMap::new(), providers);
        let provider = AtspiFactory::build(&config);
        assert!(!provider.surface_popups);
        // Disabled → nodes get no registry handle → enumeration stays on the
        // exact pre-event top-down code path (the rollback guarantee).
        assert!(provider.popups_handle().is_none());
    }

    // Spec: *Configuration mistakes are reported*. The check runs before
    // anything is built, so neither test needs a bus.

    fn built_with(settings: ConfigMap) -> (AtspiProvider, String) {
        let config = RuntimeConfig::new(ConfigMap::new(), ConfigMap::new().with("atspi", settings));
        logged(|| AtspiFactory::build(&config))
    }

    #[test]
    fn a_string_where_a_flag_was_expected_is_reported_and_the_default_applies() {
        let (provider, log) = built_with(ConfigMap::new().with("surface_popups", "False"));

        let warnings = warnings(&log);
        assert_eq!(warnings.len(), 1, "{log}");
        for expected in ["providers.atspi", "surface_popups", "bool", "string", "the default applies"] {
            assert!(warnings[0].contains(expected), "the warning names `{expected}`: {}", warnings[0]);
        }
        assert!(provider.surface_popups, "the default applies");
    }

    #[test]
    fn an_unknown_setting_is_reported_once() {
        let (provider, log) = built_with(ConfigMap::new().with("bogus", 1_i64).with("bus_address", "unix:path=/x"));

        let warnings = warnings(&log);
        assert_eq!(warnings.len(), 1, "{log}");
        for expected in ["providers.atspi", "bogus", "unknown setting"] {
            assert!(warnings[0].contains(expected), "the warning names `{expected}`: {}", warnings[0]);
        }
        assert_eq!(provider.bus_address.as_deref(), Some("unix:path=/x"), "the known settings still apply");
    }

    #[test]
    fn well_formed_settings_are_not_reported() {
        let settings = ConfigMap::new().with("bus_address", "unix:path=/x").with("surface_popups", false);
        let (_, log) = built_with(settings.with("enabled", true));
        assert!(warnings(&log).is_empty(), "{log}");
    }
}
