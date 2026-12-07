use crate::identity::PeerIdentity;
use atspi_common::{
    Action as AtspiAction, CoordType, Interface, InterfaceSet, Layer, ObjectRefOwned, Role, State, StateSet,
};
use atspi_connection::AccessibilityConnection;
use atspi_proxies::accessible::AccessibleProxy;
use atspi_proxies::action::ActionProxy;
use atspi_proxies::application::ApplicationProxy;
use atspi_proxies::component::ComponentProxy;
use atspi_proxies::document::DocumentProxy;
use atspi_proxies::hyperlink::HyperlinkProxy;
use atspi_proxies::hypertext::HypertextProxy;
use atspi_proxies::image::ImageProxy;
use atspi_proxies::selection::SelectionProxy;
use atspi_proxies::table::TableProxy;
use atspi_proxies::table_cell::TableCellProxy;
use atspi_proxies::text::TextProxy;
use atspi_proxies::value::ValueProxy;
use platynui_core::platform::{PopupGeometry, WindowGeometry, WindowId, WindowManager, WindowState};
use platynui_core::types::{Point, Rect, Size};
use platynui_core::ui::attribute_names::{
    activation_target, application, common, element, focusable, maximizable, minimizable, text_content,
    window_state as window_state_attr,
};
use platynui_core::ui::visible_area::empty_rect;
use platynui_core::ui::{
    ActivatableAction, CloseableAction, Evaluation, FocusableAction, MaximizableAction, MinimizableAction,
    MovableAction, Namespace, PatternError, PatternName, ResizableAction, ResponsiveAction, RestorableAction,
    RuntimeId, UiAttribute, UiNode, UiNodeExt, UiPattern, UiValue, VisibleArea, fallback_activation_point,
    pattern_names, supported_patterns_value, visible_part,
};
use platynui_process::{ProcessAttribute, ProcessIdentity};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};
use tracing::{debug, trace};
use zbus::proxy::CacheProperties;

use crate::clearable_cell::ClearableCell;
use crate::error::AtspiError;
use crate::extents::{
    self, ExtentSources, InjectedWindowManager, Reference, Substitutions, TopLevelKey, WindowManagerFailure,
};
use crate::popups::{PopupRegistry, popup_is_live};
use crate::timeout::{AppTimeouts, TIMEOUT_CALL, block_on_timeout_call, block_on_timeout_unlatched};
use crate::window_state;

const NULL_PATH: &str = "/org/a11y/atspi/accessible/null";
const ALT_NULL_PATH: &str = "/org/a11y/atspi/null";
const ATSPI_ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";
const TECHNOLOGY: &str = "AT-SPI2";

/// Cached toolkit names keyed by D-Bus bus name (one lookup per application).
static TOOLKIT_NAME_CACHE: LazyLock<Mutex<HashMap<String, Option<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Where a node sits relative to the application level of the AT-SPI tree
/// (spec `atspi-application-level`).
///
/// The application level is the set of applications the registry lists: the
/// root objects applications registered through `Socket.Embed`. It is decided
/// where a node is built, never from what its object reports — AT-SPI requires
/// the Application interface on an application's root, but not only there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// One of the registry's applications.
    Application,
    /// Any node below an application.
    BelowApplication,
}

pub struct AtspiNode {
    conn: Arc<AccessibilityConnection>,
    /// Whether this node is one of the registry's applications; fixed by the
    /// constructor that built it.
    level: Level,
    /// Per-runtime window manager threaded in from the provider (which received
    /// it via `set_window_manager`). `None` when the provider was created
    /// without a runtime-injected window manager (e.g. some tests); window
    /// operations then report [`AtspiError::NoWindowManager`] instead of
    /// panicking. Propagated unchanged to every descendant node, exactly like
    /// `conn`.
    window_manager: Option<InjectedWindowManager>,
    obj: ObjectRefOwned,
    parent: Mutex<Option<Weak<dyn UiNode>>>,
    /// Whether the parent is at the application level — the only nodes in the
    /// `app` namespace. Resolved at construction time, when the parent `Arc` is
    /// guaranteed alive, and cached, so the check needs no parent lookup later.
    parent_is_application: bool,
    /// Strong reference to the parent, so that a node keeps its chain of
    /// ancestors for as long as it lives (the rule of [`UiNode::parent`]). Set
    /// for every node a child listing produces, grafted popups included, and
    /// for the chain of a hit-test result. Application nodes listed for the
    /// desktop leave it `None`: they reach the runtime's desktop only through
    /// the `parent` `Weak`.
    parent_keepalive: Mutex<Option<Arc<dyn UiNode>>>,
    self_weak: OnceLock<Weak<dyn UiNode>>,
    runtime_id: OnceLock<RuntimeId>,
    role: OnceLock<String>,
    namespace: OnceLock<Namespace>,
    state: ClearableCell<Option<StateSet>>,
    pub(crate) interfaces: ClearableCell<Option<InterfaceSet>>,
    /// Cached name resolved from the accessibility bus (see [`name_from`]).
    pub(crate) cached_name: ClearableCell<String>,
    /// Cached child count (from AT-SPI `ChildCount` property).
    pub(crate) cached_child_count: ClearableCell<Option<i32>>,
    /// Whether the node reports the AT-SPI popup layer (see
    /// [`AtspiNode::is_on_popup_layer`]).
    on_popup_layer: ClearableCell<bool>,
    /// Whether the node, directly under its application, matches a popup the
    /// platform lists for its process (see
    /// [`AtspiNode::is_listed_popup_under_application`]).
    listed_popup_under_application: ClearableCell<bool>,
    /// Registry of event-discovered transient popups (see `popups.rs`),
    /// consulted during [`UiNode::children`] to graft popups under their owner.
    /// `None` when popup surfacing is disabled; propagated to every descendant
    /// node, exactly like `conn` and `window_manager`.
    popups: Option<Arc<PopupRegistry>>,
    /// The provider's per-application timeout latch: every read of this node
    /// that times out counts against its application's bus name. Propagated
    /// to every descendant node, exactly like `popups`.
    timeouts: Arc<AppTimeouts>,
    /// The process an application node was created for, recorded once: by the
    /// desktop enumeration, which knows the local number, or on the first
    /// definitive local number otherwise. Its `app:*` attributes are read
    /// through it, so a node held across a pid reuse reads nothing. Never
    /// cleared by `invalidate`.
    process_identity: Arc<OnceLock<Option<ProcessIdentity>>>,
}

impl AtspiNode {
    /// A node below the application level.
    pub fn new(
        conn: Arc<AccessibilityConnection>,
        obj: ObjectRefOwned,
        parent: Option<&Arc<dyn UiNode>>,
        window_manager: Option<InjectedWindowManager>,
        popups: Option<Arc<PopupRegistry>>,
        timeouts: Arc<AppTimeouts>,
    ) -> Arc<Self> {
        Self::build(Level::BelowApplication, conn, obj, parent, window_manager, popups, timeouts)
    }

    /// A node for one of the registry's applications: `obj` is a child of the
    /// registry root.
    pub(crate) fn new_application(
        conn: Arc<AccessibilityConnection>,
        obj: ObjectRefOwned,
        parent: Option<&Arc<dyn UiNode>>,
        window_manager: Option<InjectedWindowManager>,
        popups: Option<Arc<PopupRegistry>>,
        timeouts: Arc<AppTimeouts>,
    ) -> Arc<Self> {
        Self::build(Level::Application, conn, obj, parent, window_manager, popups, timeouts)
    }

    fn build(
        level: Level,
        conn: Arc<AccessibilityConnection>,
        obj: ObjectRefOwned,
        parent: Option<&Arc<dyn UiNode>>,
        window_manager: Option<InjectedWindowManager>,
        popups: Option<Arc<PopupRegistry>>,
        timeouts: Arc<AppTimeouts>,
    ) -> Arc<Self> {
        let parent_is_application = parent.is_some_and(|p| p.namespace() == Namespace::App);
        let node = Arc::new(Self {
            conn,
            level,
            window_manager,
            popups,
            timeouts,
            obj,
            parent: Mutex::new(parent.map(Arc::downgrade)),
            parent_is_application,
            parent_keepalive: Mutex::new(None),
            self_weak: OnceLock::new(),
            runtime_id: OnceLock::new(),
            role: OnceLock::new(),
            namespace: OnceLock::new(),
            state: ClearableCell::new(),
            interfaces: ClearableCell::new(),
            cached_name: ClearableCell::new(),
            cached_child_count: ClearableCell::new(),
            on_popup_layer: ClearableCell::new(),
            listed_popup_under_application: ClearableCell::new(),
            process_identity: Arc::new(OnceLock::new()),
        });
        let arc: Arc<dyn UiNode> = node.clone();
        let _ = node.self_weak.set(Arc::downgrade(&arc));
        node
    }

    /// Seeds an application node's caches from what the desktop enumeration
    /// has already read, and records the process its locally valid number
    /// stands for now, as the one the node was created for.
    pub(crate) fn seed_application(
        &self,
        child_count: i32,
        interfaces: Option<InterfaceSet>,
        role: Role,
        name: String,
        local_number: Option<u32>,
    ) {
        self.cached_child_count.set(Some(child_count));
        self.interfaces.set(interfaces);
        self.set_role(role);
        self.cached_name.set(name);
        let _ = recorded_identity(&self.process_identity, local_number);
    }

    /// Keep `parent` alive for the lifetime of this node, so that its ancestor
    /// chain stays walkable — `parent()`'s `Weak` only upgrades while the
    /// parent `Arc` lives. Chained from the deepest node up, it roots the whole
    /// chain in that node.
    pub(crate) fn hold_parent(&self, parent: Arc<dyn UiNode>) {
        *self.parent_keepalive.lock().expect("parent_keepalive mutex poisoned") = Some(parent);
    }

    pub fn is_null_object(obj: &ObjectRefOwned) -> bool {
        let path = obj.path_as_str();
        path == NULL_PATH || path == ALT_NULL_PATH
    }

    fn accessible(&self) -> Option<AccessibleProxy<'_>> {
        accessible_proxy(self.conn.as_ref(), &self.obj)
    }

    /// A read of this node, whose timeout counts against its application.
    fn call<F: std::future::Future>(&self, call: &'static str, future: F) -> Option<F::Output> {
        block_on_timeout_call(&self.timeouts, bus_name(&self.obj), call, future)
    }

    fn resolve_role(&self) {
        if self.role.get().is_some() {
            return;
        }
        // A role that cannot be read is `Invalid`, which keeps the node at its level.
        let role = self
            .accessible()
            .and_then(|proxy| self.call("Accessible.GetRole", proxy.get_role()).and_then(std::result::Result::ok))
            .unwrap_or(Role::Invalid);
        self.set_role(role);
    }

    /// Record the namespace and role name of this node, whose object reports
    /// `role` (see [`classify`]).
    pub(crate) fn set_role(&self, role: Role) {
        let (namespace, role_name) = classify(self.level, role);
        let _ = self.namespace.set(namespace);
        let _ = self.role.set(role_name);
    }

    fn resolve_state(&self) -> Option<StateSet> {
        self.state.get_or_init(|| {
            self.accessible()
                .and_then(|proxy| self.call("Accessible.GetState", proxy.get_state()).and_then(std::result::Result::ok))
        })
    }

    fn resolve_interfaces(&self) -> Option<InterfaceSet> {
        self.interfaces.get_or_init(|| {
            self.accessible().and_then(|proxy| {
                self.call("Accessible.GetInterfaces", proxy.get_interfaces()).and_then(std::result::Result::ok)
            })
        })
    }

    fn resolve_name(&self) -> String {
        self.cached_name.get_or_init(|| resolve_name(self.conn.as_ref(), &self.timeouts, &self.obj))
    }

    fn supports_component(&self) -> bool {
        self.resolve_interfaces().is_some_and(|ifaces| ifaces.contains(Interface::Component))
    }

    /// Returns `true` if this node is a real platform top-level window — i.e.
    /// a direct child of an application-level node, excluding transient popups.
    ///
    /// The role alone is **not** sufficient: Qt MDI subwindows (and similar
    /// embedded surfaces in other toolkits) expose the same `Frame`/`Window`/
    /// `Dialog` role as real top-levels, but live deeper in the AT-SPI tree.
    /// Treating them as top-levels would expose useless window patterns
    /// (`Activatable`, `Closeable`, …) and break coordinate resolution, since
    /// AT-SPI's `CoordType::Window` is relative to the toolkit's real
    /// top-level window — not to any embedded `Frame`/`Window`/`Dialog`.
    ///
    /// The parent check is cached at construction time (see [`Self::new`]), so
    /// asking costs no parent lookup, and a node below the top level no D-Bus
    /// read at all. A node under its application reads its role and, once,
    /// whether the platform lists it as a popup.
    ///
    /// Transient popups (a context menu's `PopupMenu`, `Menu`, `ToolTip`, or a
    /// node the platform lists as a popup, see [`Self::is_transient_popup`])
    /// hang directly under the application exactly like real top-levels do —
    /// Qt attaches them there (surfaced via popups.rs), GTK 3 lists its
    /// context-menu window there — but they are override-redirect windows the
    /// window manager does not manage. Treating
    /// them as window surfaces mis-resolves them to the app's *managed* window:
    /// their bounds (and, via the parent chain, every menu item's bounds) get
    /// computed from that other window's origin, and window patterns would let
    /// auto-activation re-stack a window mid-interaction. They must resolve
    /// their geometry via AT-SPI extents instead.
    fn is_window_surface(&self) -> bool {
        self.parent_is_application && !self.is_transient_popup()
    }

    /// Returns `true` if this node is a transient popup hanging directly under
    /// an application-level node: a popup-class accessible (the shape
    /// popups.rs surfaces for Qt-style event-driven popups), or a node whose
    /// size matches a popup the platform lists for its process, whatever its
    /// role (GTK 3 exposes an open context menu as a `Window` there). These are
    /// exactly the nodes whose bounds come from the platform's popup list
    /// instead of the window manager's window geometry.
    fn is_transient_popup(&self) -> bool {
        self.parent_is_application
            && (matches!(self.role(), "PopupMenu" | "Menu" | "ToolTip") || self.is_listed_popup_under_application())
    }

    /// Whether this node, directly under its application, matches a popup the
    /// platform lists for its process, by its own size (spec
    /// `atspi-element-geometry`, *A popup is placed where the platform shows
    /// it*). Read once and kept until the node is invalidated. The popup list
    /// is read at most once per query and process, through geometry sources
    /// that do not depend on this node's classification, which this decides.
    fn is_listed_popup_under_application(&self) -> bool {
        self.listed_popup_under_application.get_or_init(|| {
            let sources = LazyNodeData::new(
                self.conn.clone(),
                self.obj.clone(),
                self.self_weak.get().cloned(),
                false,
                false,
                self.window_manager.clone(),
                Arc::clone(&self.timeouts),
            );
            listed_popups(&sources).is_some_and(|popups| extents::matches_listed_popup(&sources, &popups))
        })
    }

    /// Whether this node reports the AT-SPI popup layer, as GTK 4's popovers
    /// do: a popup that stays in the tree under the widget that opened it. Read
    /// once and kept until the node is invalidated.
    fn is_on_popup_layer(&self) -> bool {
        self.on_popup_layer.get_or_init(|| {
            self.supports_component()
                && component_proxy(&self.conn, &self.obj)
                    .and_then(|proxy| self.call("Component.GetLayer", proxy.get_layer()))
                    .and_then(std::result::Result::ok)
                    .is_some_and(|layer| layer == Layer::Popup)
        })
    }

    /// Whether the platform shows this node as a window of its own (spec
    /// `element-visible-area`), never decided by its role: a top-level window
    /// or grafted popup of its application, a node on the AT-SPI popup layer
    /// (GTK 3 and GTK 4 report it for their menus and drop-downs), or a node
    /// whose bounds equal a popup the platform lists for its process (Qt
    /// reports no popup layer and hangs its menus below the item that opened
    /// them; the window system lists them all the same).
    fn is_platform_window(&self) -> bool {
        self.parent_is_application || self.is_on_popup_layer() || self.matches_listed_popup()
    }

    /// Whether this node's bounds equal a popup the platform lists for its
    /// process, within a pixel per edge. Only a node that lies outside its
    /// parent can be a popup hung below the widget that opened it, so the list
    /// is read only for such a node, and at most once per query and process.
    fn matches_listed_popup(&self) -> bool {
        let sources = self.extent_sources();
        let Some(bounds) = sources.resolve_extents().filter(|bounds| !bounds.is_empty()) else {
            return false;
        };
        let parent_bounds = self.parent().and_then(|parent| parent.upgrade()).and_then(|parent| {
            match parent.attribute(Namespace::Control, element::BOUNDS).map(|attr| attr.value()) {
                Some(UiValue::Rect(rect)) => Some(rect),
                _ => None,
            }
        });
        if parent_bounds.is_some_and(|parent| rect_contains(parent, bounds)) {
            return false;
        }
        listed_popups(&sources).is_some_and(|popups| popups.iter().any(|popup| same_rect(popup.bounds, bounds)))
    }

    /// The geometry sources of this node, as its attributes read them.
    fn extent_sources(&self) -> LazyNodeData {
        LazyNodeData::new(
            self.conn.clone(),
            self.obj.clone(),
            self.self_weak.get().cloned(),
            self.is_window_surface(),
            self.is_transient_popup(),
            self.window_manager.clone(),
            Arc::clone(&self.timeouts),
        )
    }

    /// What this node's descendants are placed from (see [`extents`]).
    pub(crate) fn placement_reference(&self) -> Option<Reference> {
        extents::resolve_reference(&self.extent_sources())
    }

    /// How many popups this node is drawn in. The hit-test prefers a hit in a
    /// deeper popup over one beneath it.
    pub(crate) fn popup_depth(&self) -> u32 {
        self.placement_reference().map_or(0, |reference| reference.popup_depth)
    }

    /// What the bus daemon told us about the process owning this node's bus
    /// name. Asked through the connection's identity state, which remembers
    /// only definitive answers — so a lookup that timed out is asked again
    /// rather than frozen for the node's lifetime.
    fn resolve_peer(&self) -> PeerIdentity {
        match self.obj.name_as_str() {
            Some(bus_name) => crate::identity::peer_of(self.conn.connection(), bus_name),
            None => PeerIdentity::unknown(),
        }
    }

    /// What this node reports about its process (see [`process_attributes_at`]).
    fn process_attributes(&self) -> ProcessAttributes {
        process_attributes_at(self.level, || self.resolve_peer())
    }

    fn focusable(&self) -> bool {
        let interfaces = self.resolve_interfaces();
        let state = self.resolve_state();
        let supports_component = interfaces.is_some_and(|ifaces| ifaces.contains(Interface::Component));
        let focusable = state.is_some_and(|s| s.contains(State::Focusable) || s.contains(State::Focused));
        supports_component && focusable
    }
}

impl UiNode for AtspiNode {
    fn is_own_window(&self) -> bool {
        self.is_platform_window()
    }

    fn namespace(&self) -> Namespace {
        self.resolve_role();
        *self.namespace.get().unwrap_or(&Namespace::Control)
    }

    fn role(&self) -> &str {
        self.resolve_role();
        self.role.get().map_or("Unknown", String::as_str)
    }

    fn name(&self) -> String {
        self.resolve_name()
    }

    fn runtime_id(&self) -> &RuntimeId {
        self.runtime_id.get_or_init(|| RuntimeId::from(object_runtime_id(&self.obj)))
    }

    fn id(&self) -> Option<String> {
        id_at(self.level, || resolve_id(self.conn.as_ref(), &self.timeouts, &self.obj))
    }

    fn description(&self) -> Option<String> {
        resolve_description(self.conn.as_ref(), &self.timeouts, &self.obj)
    }

    fn parent(&self) -> Option<Weak<dyn UiNode>> {
        self.parent.lock().ok()?.clone()
    }

    fn has_children(&self) -> bool {
        let count = self.cached_child_count.get_or_init(|| {
            self.accessible().and_then(|proxy| {
                self.call("Accessible.ChildCount", proxy.child_count()).and_then(std::result::Result::ok)
            })
        });
        count.is_some_and(|c| c > 0)
    }

    fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
        let parent_path = self.obj.path_as_str().to_string();
        let parent_bus = self.obj.name_as_str().unwrap_or("<unknown>").to_string();
        let children_start = std::time::Instant::now();

        let Some(mut children) = self.accessible().and_then(|proxy| {
            self.call("Accessible.GetChildren", proxy.get_children()).and_then(std::result::Result::ok)
        }) else {
            // A node that vanished between enumeration and this call is normal in a
            // live tree; a call that timed out is on its application's timeout latch.
            debug!(bus = %parent_bus, path = %parent_path, "children: get_children failed or timed out");
            return Box::new(std::iter::empty());
        };

        // Graft event-discovered transient popups owned by this node (e.g. an
        // open context menu the toolkit does not list in GetChildren) — see
        // popups.rs. A no-op unless a popup is currently recorded for this node.
        if let Some(popups) = &self.popups {
            let conn = self.conn.clone();
            popups.merge_into(&self.obj, &mut children, |popup| popup_is_live(conn.as_ref(), &self.timeouts, popup));
        }

        let child_count = children.len();
        let get_children_elapsed = children_start.elapsed();
        // Milliseconds of one child-list fetch fit in u64 (~584 million years).
        #[allow(clippy::cast_possible_truncation)]
        let elapsed_ms = get_children_elapsed.as_millis() as u64;
        trace!(
            bus = %parent_bus,
            path = %parent_path,
            count = child_count,
            elapsed_ms,
            "children: fetched child list",
        );
        self.timeouts.measured(&parent_bus, "Accessible.GetChildren", get_children_elapsed);

        let parent = self.self_weak.get().and_then(std::sync::Weak::upgrade);
        let conn = self.conn.clone();
        let window_manager = self.window_manager.clone();
        let popups = self.popups.clone();
        let timeouts = Arc::clone(&self.timeouts);
        Box::new(children.into_iter().filter_map(move |child| {
            if AtspiNode::is_null_object(&child) {
                return None;
            }
            let node = AtspiNode::new(
                conn.clone(),
                child,
                parent.as_ref(),
                window_manager.clone(),
                popups.clone(),
                Arc::clone(&timeouts),
            );
            if let Some(parent) = &parent {
                node.hold_parent(Arc::clone(parent));
            }
            Some(node as Arc<dyn UiNode>)
        }))
    }

    fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
        let rid_str = self.runtime_id().as_str().to_string();
        Box::new(AttrsIter::new(self, rid_str))
    }

    /// A named lookup reads only what it names. The `app:*` block and the `Id`
    /// decide presence by reading (see [`app_attribute`] and [`id_at`]), so
    /// going through the iterator would read them for every name listed after
    /// them — or not present at all — only to throw them away. Both are
    /// answered here, and the iterator skips them for every other name.
    fn attribute(&self, namespace: Namespace, name: &str) -> Option<Arc<dyn UiAttribute>> {
        if let Some(kind) = AppAttr::named(namespace, name) {
            // The process table is read only under a locally valid number.
            let number = self.process_attributes().process_table?;
            return app_attribute(kind, &recorded_identity(&self.process_identity, Some(number))?);
        }
        if namespace == Namespace::Control && name == common::ID {
            return self.id().map(|id| Arc::new(IdAttr { namespace, id }) as Arc<dyn UiAttribute>);
        }
        let mut attrs = AttrsIter::new(self, self.runtime_id().as_str().to_string());
        attrs.process.process_table = None;
        attrs.id_level = None;
        attrs.find(|attribute| attribute.namespace() == namespace && attribute.name() == name)
    }

    fn supported_patterns(&self) -> Vec<PatternName> {
        let mut patterns = Vec::new();
        if self.focusable() {
            patterns.push(PatternName::from(pattern_names::FOCUSABLE));
        }
        if self.is_window_surface() {
            patterns.push(PatternName::from(pattern_names::ACTIVATABLE));
            patterns.push(PatternName::from(pattern_names::MINIMIZABLE));
            patterns.push(PatternName::from(pattern_names::MAXIMIZABLE));
            patterns.push(PatternName::from(pattern_names::RESTORABLE));
            patterns.push(PatternName::from(pattern_names::CLOSEABLE));
            patterns.push(PatternName::from(pattern_names::MOVABLE));
            patterns.push(PatternName::from(pattern_names::RESIZABLE));
            patterns.push(PatternName::from(pattern_names::RESPONSIVE));
        }
        patterns
    }

    fn pattern_by_name(&self, pattern: &PatternName) -> Option<Arc<dyn UiPattern>> {
        let id = pattern.as_str();
        if id == pattern_names::FOCUSABLE {
            if !self.focusable() {
                return None;
            }
            let conn = self.conn.clone();
            let obj = self.obj.clone();
            let action = FocusableAction::new(move || grab_focus(conn.as_ref(), &obj).map_err(Into::into));
            Some(Arc::new(action) as Arc<dyn UiPattern>)
        } else if matches!(
            id,
            x if x == pattern_names::ACTIVATABLE
                || x == pattern_names::MINIMIZABLE
                || x == pattern_names::MAXIMIZABLE
                || x == pattern_names::RESTORABLE
                || x == pattern_names::CLOSEABLE
                || x == pattern_names::MOVABLE
                || x == pattern_names::RESIZABLE
                || x == pattern_names::RESPONSIVE
        ) {
            if !self.is_window_surface() {
                return None;
            }
            let weak = self.self_weak.get().cloned()?;
            let core = Arc::new(AtspiWindowSurface {
                node: weak,
                conn: self.conn.clone(),
                obj: self.obj.clone(),
                window_manager: self.window_manager.clone(),
                timeouts: Arc::clone(&self.timeouts),
            });
            Some(make_window_pattern(id, &core))
        } else {
            None
        }
    }

    fn is_valid(&self) -> bool {
        // Cheap liveness probe: if we can still read the role, the D-Bus peer
        // is alive.  Returns `false` for zombie nodes (e.g. crashed apps).
        self.accessible()
            .and_then(|proxy| self.call("Accessible.GetRole", proxy.get_role()))
            .and_then(std::result::Result::ok)
            .is_some()
    }

    fn invalidate(&self) {
        self.state.clear();
        self.interfaces.clear();
        self.cached_name.clear();
        self.cached_child_count.clear();
        self.on_popup_layer.clear();
        self.listed_popup_under_application.clear();
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

macro_rules! make_proxy {
    ($fn_name:ident, $proxy:ident) => {
        pub(crate) fn $fn_name<'a>(conn: &'a AccessibilityConnection, obj: &'a ObjectRefOwned) -> Option<$proxy<'a>> {
            let name = obj.name_as_str()?;
            let builder = $proxy::builder(conn.connection())
                .cache_properties(CacheProperties::No)
                .destination(name)
                .ok()?
                .path(obj.path_as_str())
                .ok()?;
            block_on_timeout_unlatched(concat!("build ", stringify!($proxy)), TIMEOUT_CALL, builder.build())
                .and_then(|r| r.ok())
        }
    };
}

make_proxy!(accessible_proxy, AccessibleProxy);
make_proxy!(component_proxy, ComponentProxy);
make_proxy!(action_proxy, ActionProxy);
make_proxy!(application_proxy, ApplicationProxy);
make_proxy!(document_proxy, DocumentProxy);
make_proxy!(hyperlink_proxy, HyperlinkProxy);
make_proxy!(hypertext_proxy, HypertextProxy);
make_proxy!(image_proxy, ImageProxy);
make_proxy!(selection_proxy, SelectionProxy);
make_proxy!(table_proxy, TableProxy);
make_proxy!(table_cell_proxy, TableCellProxy);
make_proxy!(text_proxy, TextProxy);
make_proxy!(value_proxy, ValueProxy);

/// The bus name of the application `obj` belongs to, which keys its timeouts.
pub(crate) fn bus_name(obj: &ObjectRefOwned) -> &str {
    obj.name_as_str().unwrap_or_default()
}

/// Child object references of an accessible.
pub(crate) fn accessible_children(
    conn: &AccessibilityConnection,
    timeouts: &AppTimeouts,
    obj: &ObjectRefOwned,
) -> Vec<ObjectRefOwned> {
    let Some(proxy) = accessible_proxy(conn, obj) else {
        return Vec::new();
    };
    block_on_timeout_call(timeouts, bus_name(obj), "Accessible.GetChildren", proxy.get_children())
        .and_then(std::result::Result::ok)
        .unwrap_or_default()
}

/// Resolve the toolkit identifier for the application owning the given
/// accessible object by querying `Application.ToolkitName` and
/// `Application.Version` on the AT-SPI root node of that bus name.
///
/// The returned string combines the toolkit name with its major version
/// (e.g. `"gtk4"`, `"qt6"`).  If the version is unavailable, only the
/// lowercase toolkit name is returned (e.g. `"gtk"`).
///
/// Successful results are cached per D-Bus bus name so the calls happen
/// at most once per application.  Failures are **not** cached so that
/// transient D-Bus timeouts can recover on the next attempt.
fn resolve_toolkit_name(
    conn: &AccessibilityConnection,
    timeouts: &AppTimeouts,
    obj: &ObjectRefOwned,
) -> Option<String> {
    let bus_name = obj.name_as_str()?;

    // Fast path: return cached successful result without holding the lock
    // during D-Bus calls.
    {
        let cache = TOOLKIT_NAME_CACHE.lock().expect("toolkit name cache mutex poisoned");
        if let Some(cached) = cache.get(bus_name) {
            return cached.clone();
        }
    }

    // Slow path: D-Bus calls outside the lock.
    let result = (|| {
        let proxy = ApplicationProxy::builder(conn.connection())
            .cache_properties(CacheProperties::No)
            .destination(bus_name)
            .ok()?
            .path(ATSPI_ROOT_PATH)
            .ok()?;
        let proxy = block_on_timeout_unlatched("build ApplicationProxy", TIMEOUT_CALL, proxy.build())
            .and_then(std::result::Result::ok)?;
        let name = block_on_timeout_call(timeouts, bus_name, "Application.ToolkitName", proxy.toolkit_name())
            .and_then(std::result::Result::ok)?
            .to_lowercase();
        // Append the major version number if available (e.g. "gtk" + "4" → "gtk4").
        let version = block_on_timeout_call(timeouts, bus_name, "Application.Version", proxy.version())
            .and_then(std::result::Result::ok);
        match version.as_deref().and_then(|v| v.split('.').next()) {
            Some(major) if !major.is_empty() => Some(format!("{name}{major}")),
            _ => Some(name),
        }
    })();

    // Only cache successful results so transient failures can be retried.
    if let Some(ref toolkit) = result {
        trace!(bus_name, toolkit, "resolved toolkit name");
        TOOLKIT_NAME_CACHE
            .lock()
            .expect("toolkit name cache mutex poisoned")
            .insert(bus_name.to_string(), Some(toolkit.clone()));
    } else {
        trace!(bus_name, "failed to resolve toolkit name");
    }

    result
}

fn grab_focus(conn: &AccessibilityConnection, obj: &ObjectRefOwned) -> Result<(), AtspiError> {
    let proxy = component_proxy(conn, obj).ok_or(AtspiError::InterfaceMissing("Component"))?;
    // The timeout is returned to the caller, so it is recorded at debug only
    // and does not count against the application.
    let ok = block_on_timeout_unlatched("Component.GrabFocus", TIMEOUT_CALL, proxy.grab_focus())
        .ok_or(AtspiError::timeout("grab_focus"))?
        .map_err(|e| AtspiError::dbus("grab_focus", &e))?;
    if ok { Ok(()) } else { Err(AtspiError::FocusFailed) }
}

/// Shared resolver for AT-SPI window-surface sub-patterns.
///
/// Holds a single [`Weak`] reference to the owning [`UiNode`] and delegates
/// all operations to the per-runtime window manager injected into that node.
/// Wrapped by [`make_window_pattern`] into the eight orthogonal sub-pattern
/// actions.
struct AtspiWindowSurface {
    node: Weak<dyn UiNode>,
    conn: Arc<AccessibilityConnection>,
    obj: ObjectRefOwned,
    /// Per-runtime window manager cloned from the owning node; `None` yields
    /// [`AtspiError::NoWindowManager`] from [`AtspiWindowSurface::resolve`].
    window_manager: Option<InjectedWindowManager>,
    /// The owning node's per-application timeout latch.
    timeouts: Arc<AppTimeouts>,
}

impl AtspiWindowSurface {
    /// Upgrade the weak node reference and resolve the window manager + window ID.
    fn resolve(&self) -> Result<(InjectedWindowManager, WindowId), AtspiError> {
        let node = self.node.upgrade().ok_or(AtspiError::NodeDropped)?;
        let wm = self.window_manager.clone().ok_or(AtspiError::NoWindowManager)?;
        let wid = wm.resolve_window(node.as_ref()).map_err(|e| AtspiError::dbus("resolve_window", &e))?;
        Ok((wm, wid))
    }

    fn resolve_state(&self) -> Option<StateSet> {
        accessible_proxy(self.conn.as_ref(), &self.obj).and_then(|proxy| {
            block_on_timeout_call(&self.timeouts, bus_name(&self.obj), "Accessible.GetState", proxy.get_state())
                .and_then(std::result::Result::ok)
        })
    }

    fn activate(&self) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.activate(wid)?;
        Ok(())
    }

    fn minimize(&self) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.minimize(wid)?;
        Ok(())
    }

    fn maximize(&self) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.maximize(wid)?;
        Ok(())
    }

    fn restore(&self) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.restore(wid)?;
        Ok(())
    }

    fn close(&self) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.close(wid)?;
        Ok(())
    }

    fn move_to(&self, position: Point) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.move_to(wid, position)?;
        Ok(())
    }

    fn resize(&self, size: Size) -> Result<(), PatternError> {
        let (wm, wid) = self.resolve()?;
        wm.resize(wid, size)?;
        Ok(())
    }

    fn accepts_user_input(&self) -> bool {
        // If the AT-SPI peer responds to a state query, its event loop is running
        // and it can accept user input \u2014 analogous to WaitForInputIdle on Windows.
        self.resolve_state().is_some()
    }
}

fn make_window_pattern(id: &str, core: &Arc<AtspiWindowSurface>) -> Arc<dyn UiPattern> {
    match id {
        x if x == pattern_names::ACTIVATABLE => {
            let core = Arc::clone(core);
            Arc::new(ActivatableAction::new(move || core.activate()))
        }
        x if x == pattern_names::MINIMIZABLE => {
            let core = Arc::clone(core);
            Arc::new(MinimizableAction::new(move || core.minimize()))
        }
        x if x == pattern_names::MAXIMIZABLE => {
            let core = Arc::clone(core);
            Arc::new(MaximizableAction::new(move || core.maximize()))
        }
        x if x == pattern_names::RESTORABLE => {
            let core = Arc::clone(core);
            Arc::new(RestorableAction::new(move || core.restore()))
        }
        x if x == pattern_names::CLOSEABLE => {
            let core = Arc::clone(core);
            Arc::new(CloseableAction::new(move || core.close()))
        }
        x if x == pattern_names::MOVABLE => {
            let core = Arc::clone(core);
            Arc::new(MovableAction::new(move |point| core.move_to(point)))
        }
        x if x == pattern_names::RESIZABLE => {
            let core = Arc::clone(core);
            Arc::new(ResizableAction::new(move |size| core.resize(size)))
        }
        x if x == pattern_names::RESPONSIVE => {
            let core = Arc::clone(core);
            Arc::new(ResponsiveAction::new(move || Ok(Some(core.accepts_user_input()))))
        }
        _ => unreachable!("make_window_pattern called with non-window pattern id"),
    }
}

fn object_runtime_id(obj: &ObjectRefOwned) -> String {
    let name = obj.name_as_str().unwrap_or_default();
    format!("atspi://{}{}", name, obj.path_as_str())
}

// Every string below is taken as the bus returned it (spec `attribute-values`).
// D-Bus has no null string, so a property nobody set arrives as `""`: where an
// attribute is absent when empty, only `""` means none, and whitespace is a
// value like any other.

/// Object attributes that carry an element's identifier when its
/// `Accessible.AccessibleId` is empty, asked in this order.
const ID_ATTRIBUTES: [&str; 3] = ["accessible-id", "accessible_id", "id"];

/// The `Name` decision over the `Accessible.Name` read (`None` when it failed):
/// the name as reported, and `""` when it cannot be read (spec
/// `name-attribute`). Nothing stands in for an empty name — in particular no
/// object attribute, which stays readable in `native:Accessible.Attributes`.
fn name_from(accessible_name: Option<String>) -> String {
    accessible_name.unwrap_or_default()
}

/// The `Id` decision over what the bus returned: `accessible_id` is the
/// `Accessible.AccessibleId` read (`None` when it failed), and `attributes`
/// reads the object attributes, only when the identifier is needed from them.
///
/// The identifier as reported, or, when it is empty or unreadable, the first
/// identifying object attribute that is not empty (spec `id-attribute`).
fn id_from(
    accessible_id: Option<String>,
    attributes: impl FnOnce() -> Option<Vec<(String, String)>>,
) -> Option<String> {
    match accessible_id {
        Some(id) if !id.is_empty() => Some(id),
        _ => attributes().and_then(|attrs| pick_attr_value(&attrs, &ID_ATTRIBUTES)),
    }
}

/// The `Description` decision over the `Accessible.Description` read (`None`
/// when it failed): the description as reported, and none when it is empty
/// (spec `description-attribute`).
fn description_from(description: Option<String>) -> Option<String> {
    description.filter(|description| !description.is_empty())
}

/// The name an application node is seeded with during desktop enumeration
/// (see [`AtspiNode::seed_application`]), from its root's `Accessible.Name`
/// read (`None` when it failed): the name as reported, `""` when unreadable.
pub(crate) fn application_name(read: Option<String>) -> String {
    read.unwrap_or_default()
}

/// A native string property from its read (`None` when it failed): the string
/// as reported, `""` included, and null only when the read failed.
fn native_string(read: Option<String>) -> UiValue {
    read.map_or(UiValue::Null, UiValue::from)
}

/// The value of the first of `keys` (compared ignoring ASCII case) whose
/// object attribute is present and not empty, unmodified.
fn pick_attr_value(attrs: &[(String, String)], keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let (_, value) = attrs.iter().find(|(name, _)| name.eq_ignore_ascii_case(key))?;
        (!value.is_empty()).then(|| value.clone())
    })
}

fn resolve_attributes(
    conn: &AccessibilityConnection,
    timeouts: &AppTimeouts,
    obj: &ObjectRefOwned,
) -> Option<Vec<(String, String)>> {
    let proxy = accessible_proxy(conn, obj)?;
    let mut pairs: Vec<(String, String)> =
        block_on_timeout_call(timeouts, bus_name(obj), "Accessible.GetAttributes", proxy.get_attributes())
            .and_then(std::result::Result::ok)?
            .into_iter()
            .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    Some(pairs)
}

/// Resolve the element's name: its `Accessible.Name` as reported, with no
/// fallback (see [`name_from`]).
fn resolve_name(conn: &AccessibilityConnection, timeouts: &AppTimeouts, obj: &ObjectRefOwned) -> String {
    name_from(
        accessible_proxy(conn, obj)
            .and_then(|p| block_on_timeout_call(timeouts, bus_name(obj), "Accessible.Name", p.name()))
            .and_then(std::result::Result::ok),
    )
}

/// Resolve the accessible description (`Accessible.Description`), the strict
/// source for `control:Description`, as reported; `None` when it is empty (see
/// [`description_from`]), so the attribute is emitted only with a value.
/// Deliberately does NOT fall back to `HelpText`.
fn resolve_description(conn: &AccessibilityConnection, timeouts: &AppTimeouts, obj: &ObjectRefOwned) -> Option<String> {
    description_from(
        accessible_proxy(conn, obj)
            .and_then(|p| block_on_timeout_call(timeouts, bus_name(obj), "Accessible.Description", p.description()))
            .and_then(std::result::Result::ok),
    )
}

/// Resolve the element's identifier (`Accessible.AccessibleId`) as reported,
/// falling back to the identifying object attributes only when it is empty (see
/// [`id_from`]).
fn resolve_id(conn: &AccessibilityConnection, timeouts: &AppTimeouts, obj: &ObjectRefOwned) -> Option<String> {
    let id = accessible_proxy(conn, obj)
        .and_then(|p| block_on_timeout_call(timeouts, bus_name(obj), "Accessible.AccessibleId", p.accessible_id()))
        .and_then(std::result::Result::ok);
    id_from(id, || resolve_attributes(conn, timeouts, obj))
}

/// Object attributes as an object, every key and value as reported.
fn attributes_object(attrs: &[(String, String)]) -> UiValue {
    UiValue::Object(attrs.iter().map(|(name, value)| (name.clone(), UiValue::from(value.as_str()))).collect())
}

/// A string map as an object, every key and value as reported.
fn string_map_object(map: &std::collections::HashMap<String, String>) -> UiValue {
    UiValue::Object(map.iter().map(|(name, value)| (name.clone(), UiValue::from(value.as_str()))).collect())
}

fn interface_set_value(interfaces: InterfaceSet) -> UiValue {
    UiValue::from(interfaces.iter().map(|iface| format!("{iface:?}")).collect::<Vec<_>>())
}

fn state_set_value(state: StateSet) -> UiValue {
    UiValue::from(state.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>())
}

fn actions_value(actions: Vec<AtspiAction>, names: &[Option<String>]) -> UiValue {
    let values = actions
        .into_iter()
        .enumerate()
        .map(|(i, action)| {
            let mut map = BTreeMap::new();
            // Machine-readable (non-localized) name via `GetName`, as reported;
            // absent only when that read failed.
            if let Some(Some(name)) = names.get(i) {
                map.insert("Name".to_string(), UiValue::from(name.clone()));
            }
            map.insert("LocalizedName".to_string(), UiValue::from(action.name));
            map.insert("Description".to_string(), UiValue::from(action.description));
            map.insert("KeyBinding".to_string(), UiValue::from(action.keybinding));
            UiValue::Object(map)
        })
        .collect::<Vec<_>>();
    UiValue::Array(values)
}

fn row_column_value(row: i32, column: i32) -> UiValue {
    let mut map = BTreeMap::new();
    map.insert("Row".to_string(), UiValue::from(i64::from(row)));
    map.insert("Column".to_string(), UiValue::from(i64::from(column)));
    UiValue::Object(map)
}

// A role table: one arm per AT-SPI role, kept even where several roles map to
// the same PlatynUI role (menu items, `Invalid`/`Unknown`).
#[allow(clippy::match_same_arms, clippy::too_many_lines)]
fn map_role(role: Role) -> (Namespace, String) {
    use Role::{
        AcceleratorLabel, Alert, Animation, Application, Arrow, Article, Audio, Autocomplete, BlockQuote, Button,
        CHART, Calendar, Canvas, Caption, CheckBox, CheckMenuItem, ColorChooser, ColumnHeader, ComboBox, Comment,
        ContentDeletion, ContentInsertion, DateEditor, Definition, DescriptionList, DescriptionTerm, DescriptionValue,
        DesktopFrame, DesktopIcon, Dial, Dialog, DirectoryPane, DocumentEmail, DocumentFrame, DocumentPresentation,
        DocumentSpreadsheet, DocumentText, DocumentWeb, DrawingArea, Editbar, Embedded, Entry, Extended, FileChooser,
        Filler, FocusTraversable, FontChooser, Footer, Footnote, Form, Frame, GlassPane, Grouping, HTMLContainer,
        Header, Heading, Icon, Image, ImageMap, InfoBar, InputMethodWindow, InternalFrame, Invalid, Label, Landmark,
        LayeredPane, LevelBar, Link, List, ListBox, ListItem, Log, Mark, Marquee, Math, MathFraction, MathRoot, Menu,
        MenuBar, MenuItem, Notification, OptionPane, Page, PageTab, PageTabList, Panel, Paragraph, PasswordText,
        PopupMenu, ProgressBar, PushButtonMenu, RadioButton, RadioMenuItem, Rating, RedundantObject, RootPane,
        RowHeader, Ruler, ScrollBar, ScrollPane, Section, Separator, Slider, SpinButton, SplitPane, Static, StatusBar,
        Subscript, Suggestion, Superscript, Table, TableCell, TableColumnHeader, TableRow, TableRowHeader,
        TearoffMenuItem, Terminal, Text, Timer, TitleBar, ToggleButton, ToolBar, ToolTip, Tree, TreeItem, TreeTable,
        Unknown, Video, Viewport, Window,
    };
    let (namespace, name): (Namespace, &str) = match role {
        Invalid => (Namespace::Control, "Unknown"),
        AcceleratorLabel => (Namespace::Control, "AcceleratorLabel"),
        Alert => (Namespace::Control, "Alert"),
        Animation => (Namespace::Control, "Animation"),
        Arrow => (Namespace::Control, "Arrow"),
        Calendar => (Namespace::Control, "Calendar"),
        Canvas => (Namespace::Control, "Canvas"),
        CheckBox => (Namespace::Control, "CheckBox"),
        CheckMenuItem => (Namespace::Control, "MenuItem"),
        ColorChooser => (Namespace::Control, "ColorChooser"),
        ColumnHeader => (Namespace::Item, "ColumnHeader"),
        ComboBox => (Namespace::Control, "ComboBox"),
        DateEditor => (Namespace::Control, "DateEditor"),
        DesktopIcon => (Namespace::Control, "DesktopIcon"),
        DesktopFrame => (Namespace::Control, "DesktopFrame"),
        Dial => (Namespace::Control, "Dial"),
        Dialog => (Namespace::Control, "Dialog"),
        DirectoryPane => (Namespace::Control, "DirectoryPane"),
        DrawingArea => (Namespace::Control, "DrawingArea"),
        FileChooser => (Namespace::Control, "FileChooser"),
        Filler => (Namespace::Control, "Filler"),
        FocusTraversable => (Namespace::Control, "FocusTraversable"),
        FontChooser => (Namespace::Control, "FontChooser"),
        Frame => (Namespace::Control, "Frame"),
        GlassPane => (Namespace::Control, "GlassPane"),
        HTMLContainer => (Namespace::Control, "HtmlContainer"),
        Icon => (Namespace::Control, "Icon"),
        Image => (Namespace::Control, "Image"),
        InternalFrame => (Namespace::Control, "InternalFrame"),
        Label => (Namespace::Control, "Label"),
        LayeredPane => (Namespace::Control, "LayeredPane"),
        List => (Namespace::Control, "List"),
        ListItem => (Namespace::Item, "ListItem"),
        Menu => (Namespace::Control, "Menu"),
        MenuBar => (Namespace::Control, "MenuBar"),
        MenuItem => (Namespace::Control, "MenuItem"),
        OptionPane => (Namespace::Control, "OptionPane"),
        PageTab => (Namespace::Item, "TabItem"),
        PageTabList => (Namespace::Control, "Tab"),
        Panel => (Namespace::Control, "Panel"),
        PasswordText => (Namespace::Control, "PasswordText"),
        PopupMenu => (Namespace::Control, "PopupMenu"),
        ProgressBar => (Namespace::Control, "ProgressBar"),
        Button => (Namespace::Control, "Button"),
        RadioButton => (Namespace::Control, "RadioButton"),
        RadioMenuItem => (Namespace::Control, "MenuItem"),
        RootPane => (Namespace::Control, "RootPane"),
        RowHeader => (Namespace::Item, "RowHeader"),
        ScrollBar => (Namespace::Control, "ScrollBar"),
        ScrollPane => (Namespace::Control, "ScrollPane"),
        Separator => (Namespace::Control, "Separator"),
        Slider => (Namespace::Control, "Slider"),
        SpinButton => (Namespace::Control, "SpinButton"),
        SplitPane => (Namespace::Control, "SplitPane"),
        StatusBar => (Namespace::Control, "StatusBar"),
        Table => (Namespace::Control, "Table"),
        TableCell => (Namespace::Item, "TableCell"),
        TableColumnHeader => (Namespace::Item, "TableColumnHeader"),
        TableRowHeader => (Namespace::Item, "TableRowHeader"),
        TearoffMenuItem => (Namespace::Control, "TearoffMenuItem"),
        Terminal => (Namespace::Control, "Terminal"),
        Text => (Namespace::Control, "Text"),
        ToggleButton => (Namespace::Control, "ToggleButton"),
        ToolBar => (Namespace::Control, "ToolBar"),
        ToolTip => (Namespace::Control, "ToolTip"),
        Tree => (Namespace::Control, "Tree"),
        TreeTable => (Namespace::Control, "TreeTable"),
        Unknown => (Namespace::Control, "Unknown"),
        Viewport => (Namespace::Control, "Viewport"),
        Window => (Namespace::Control, "Window"),
        Extended => (Namespace::Control, "Extended"),
        Header => (Namespace::Control, "Header"),
        Footer => (Namespace::Control, "Footer"),
        Paragraph => (Namespace::Control, "Paragraph"),
        Ruler => (Namespace::Control, "Ruler"),
        Application => (Namespace::Control, "Application"),
        Autocomplete => (Namespace::Control, "Autocomplete"),
        Editbar => (Namespace::Control, "Editbar"),
        Embedded => (Namespace::Control, "Embedded"),
        Entry => (Namespace::Control, "Entry"),
        CHART => (Namespace::Control, "Chart"),
        Caption => (Namespace::Control, "Caption"),
        DocumentFrame => (Namespace::Control, "DocumentFrame"),
        Heading => (Namespace::Control, "Heading"),
        Page => (Namespace::Control, "Page"),
        Section => (Namespace::Control, "Section"),
        RedundantObject => (Namespace::Control, "RedundantObject"),
        Form => (Namespace::Control, "Form"),
        Link => (Namespace::Control, "Link"),
        InputMethodWindow => (Namespace::Control, "InputMethodWindow"),
        TableRow => (Namespace::Item, "TableRow"),
        TreeItem => (Namespace::Item, "TreeItem"),
        DocumentSpreadsheet => (Namespace::Control, "DocumentSpreadsheet"),
        DocumentPresentation => (Namespace::Control, "DocumentPresentation"),
        DocumentText => (Namespace::Control, "DocumentText"),
        DocumentWeb => (Namespace::Control, "DocumentWeb"),
        DocumentEmail => (Namespace::Control, "DocumentEmail"),
        Comment => (Namespace::Control, "Comment"),
        ListBox => (Namespace::Control, "ListBox"),
        Grouping => (Namespace::Control, "Grouping"),
        ImageMap => (Namespace::Control, "ImageMap"),
        Notification => (Namespace::Control, "Notification"),
        InfoBar => (Namespace::Control, "InfoBar"),
        LevelBar => (Namespace::Control, "LevelBar"),
        TitleBar => (Namespace::Control, "TitleBar"),
        BlockQuote => (Namespace::Control, "BlockQuote"),
        Audio => (Namespace::Control, "Audio"),
        Video => (Namespace::Control, "Video"),
        Definition => (Namespace::Control, "Definition"),
        Article => (Namespace::Control, "Article"),
        Landmark => (Namespace::Control, "Landmark"),
        Log => (Namespace::Control, "Log"),
        Marquee => (Namespace::Control, "Marquee"),
        Math => (Namespace::Control, "Math"),
        Rating => (Namespace::Control, "Rating"),
        Timer => (Namespace::Control, "Timer"),
        Static => (Namespace::Control, "Static"),
        MathFraction => (Namespace::Control, "MathFraction"),
        MathRoot => (Namespace::Control, "MathRoot"),
        Subscript => (Namespace::Control, "Subscript"),
        Superscript => (Namespace::Control, "Superscript"),
        DescriptionList => (Namespace::Control, "DescriptionList"),
        DescriptionTerm => (Namespace::Item, "DescriptionTerm"),
        DescriptionValue => (Namespace::Item, "DescriptionValue"),
        Footnote => (Namespace::Control, "Footnote"),
        ContentDeletion => (Namespace::Control, "ContentDeletion"),
        ContentInsertion => (Namespace::Control, "ContentInsertion"),
        Mark => (Namespace::Control, "Mark"),
        Suggestion => (Namespace::Control, "Suggestion"),
        PushButtonMenu => (Namespace::Control, "PushButtonMenu"),
    };
    (namespace, name.to_string())
}

/// Namespace and role name of a node at `level` whose object reports `role`.
///
/// The level fixes only the namespace: an application is in `app` with the
/// role its object reports, and every node below it is classified by its role
/// alone. The node's interfaces are no input — the Application interface below
/// the application level is visible only as native attributes.
fn classify(level: Level, role: Role) -> (Namespace, String) {
    let (namespace, name) = map_role(role);
    match level {
        Level::Application => (Namespace::App, name),
        Level::BelowApplication => (namespace, name),
    }
}

struct AttrsIter {
    idx: u8,
    namespace: Namespace,
    rid_str: String,
    supports_component: bool,
    /// Whether this node exposes the AT-SPI `Text` interface, gating the
    /// canonical `control:Text` attribute (`TextContent`).
    supports_text: bool,
    /// Pre-resolved role string (avoids re-querying D-Bus).
    role: String,
    /// Shared lazy-resolution context for standard attributes.
    /// D-Bus calls are deferred until `.value()` and cached via `OnceLock`.
    ctx: Arc<LazyNodeData>,
    /// The node's level, which decides its `Id` (see [`id_at`]). `None` skips
    /// the `Id` without reading it, as a named lookup of another attribute does.
    id_level: Option<Level>,
    /// Process-derived attributes (only set for application-level nodes).
    process: ProcessAttributes,
    /// The node's recorded process, shared with it.
    process_identity: Arc<OnceLock<Option<ProcessIdentity>>>,
    /// The `app:*` values, read once, through the node's recorded process,
    /// when the listing reaches the first of them.
    process_values: Option<platynui_process::ProcessAttributes>,
    /// Whether this node is a real platform top-level window
    /// (direct child of an application-level node).
    is_window_surface: bool,
    /// Pre-filtered list of native property names applicable to this node.
    native_props: Vec<&'static str>,
    /// Current index into `native_props`.
    native_idx: usize,
}

impl AttrsIter {
    fn new(node: &AtspiNode, rid_str: String) -> Self {
        let supports_component = node.supports_component();
        let role = node.role().to_string();
        let ctx = Arc::new(LazyNodeData::new(
            node.conn.clone(),
            node.obj.clone(),
            node.self_weak.get().cloned(),
            node.is_window_surface(),
            node.is_transient_popup(),
            node.window_manager.clone(),
            Arc::clone(&node.timeouts),
        ));
        // Standard attributes always live in the Control namespace,
        // regardless of the node's own namespace (e.g. App for
        // Application nodes).
        let namespace = Namespace::Control;

        let interfaces = node.resolve_interfaces();
        let supports_text = interfaces.as_ref().is_some_and(|ifaces| ifaces.contains(Interface::Text));
        let native_props = native_property_names(interfaces);

        let process = node.process_attributes();

        let is_window_surface = node.is_window_surface();

        Self {
            idx: 0,
            namespace,
            rid_str,
            supports_component,
            supports_text,
            role,
            ctx,
            id_level: Some(node.level),
            process,
            process_identity: Arc::clone(&node.process_identity),
            process_values: None,
            is_window_surface,
            native_props,
            native_idx: 0,
        }
    }

    /// The `app:*` values of the node's process, read on the first call
    /// through the process recorded for the node: empty without a locally
    /// valid number, or once that process has ended or been replaced.
    fn process_values(&mut self) -> &platynui_process::ProcessAttributes {
        let (number, cell) = (self.process.process_table, &self.process_identity);
        self.process_values.get_or_insert_with(|| {
            // Gated on the number, so a lookup that clears it reads nothing.
            number
                .and_then(|number| recorded_identity(cell, Some(number)))
                .map(|identity| identity.read_all())
                .unwrap_or_default()
        })
    }
}

/// The native property names applicable to a node with `interfaces`, in the
/// order the attribute iterator yields them. No D-Bus calls here — the
/// interface set is already cached on `AtspiNode`.
// A flat table of property names per interface; splitting it adds nothing.
#[allow(clippy::too_many_lines)]
fn native_property_names(interfaces: Option<InterfaceSet>) -> Vec<&'static str> {
    let mut native_props: Vec<&'static str> = vec![
        "Accessible.Name",
        "Accessible.Description",
        "Accessible.HelpText",
        "Accessible.Locale",
        "Accessible.Role",
        "Accessible.RoleName",
        "Accessible.LocalizedRoleName",
        "Accessible.AccessibleId",
        "Accessible.ChildCount",
        "Accessible.IndexInParent",
        "Accessible.Interfaces",
        "Accessible.State",
        "Accessible.Attributes",
    ];
    if let Some(ifaces) = interfaces {
        if ifaces.contains(Interface::Action) {
            native_props.extend_from_slice(&["Action.NActions", "Action.Actions"]);
        }
        if ifaces.contains(Interface::Application) {
            native_props.extend_from_slice(&[
                "Application.Id",
                "Application.Version",
                "Application.ToolkitName",
                "Application.AtspiVersion",
                "Application.BusAddress",
            ]);
        }
        if ifaces.contains(Interface::Component) {
            native_props.extend_from_slice(&[
                "Component.Alpha",
                "Component.Extents.Screen",
                "Component.Extents.Window",
                "Component.Extents.Parent",
                "Component.Position.Screen",
                "Component.Position.Window",
                "Component.Position.Parent",
                "Component.Size",
                "Component.Layer",
                "Component.MDIZOrder",
            ]);
        }
        if ifaces.contains(Interface::Document) {
            native_props.extend_from_slice(&[
                "Document.PageCount",
                "Document.CurrentPageNumber",
                "Document.Locale",
                "Document.Attributes",
            ]);
        }
        if ifaces.contains(Interface::Hyperlink) {
            native_props.extend_from_slice(&[
                "Hyperlink.IsValid",
                "Hyperlink.EndIndex",
                "Hyperlink.StartIndex",
                "Hyperlink.NAnchors",
            ]);
        }
        if ifaces.contains(Interface::Hypertext) {
            native_props.push("Hypertext.NLinks");
        }
        if ifaces.contains(Interface::Image) {
            native_props.extend_from_slice(&[
                "Image.Description",
                "Image.Locale",
                "Image.Extents.Screen",
                "Image.Extents.Window",
                "Image.Extents.Parent",
                "Image.Position.Screen",
                "Image.Position.Window",
                "Image.Position.Parent",
                "Image.Size",
            ]);
        }
        if ifaces.contains(Interface::Selection) {
            native_props.push("Selection.NSelectedChildren");
        }
        if ifaces.contains(Interface::Table) {
            native_props.extend_from_slice(&[
                "Table.NColumns",
                "Table.NRows",
                "Table.NSelectedColumns",
                "Table.NSelectedRows",
                "Table.SelectedRows",
                "Table.SelectedColumns",
            ]);
        }
        if ifaces.contains(Interface::TableCell) {
            native_props.extend_from_slice(&["TableCell.ColumnSpan", "TableCell.RowSpan", "TableCell.Position"]);
        }
        if ifaces.contains(Interface::Text) {
            native_props.extend_from_slice(&[
                "Text.CharacterCount",
                "Text.CaretOffset",
                "Text.NSelections",
                "Text.DefaultAttributes",
                "Text.DefaultAttributeSet",
            ]);
        }
        if ifaces.contains(Interface::Value) {
            native_props.extend_from_slice(&[
                "Value.CurrentValue",
                "Value.MaximumValue",
                "Value.MinimumValue",
                "Value.MinimumIncrement",
                "Value.Text",
            ]);
        }
    }
    native_props
}

impl Iterator for AttrsIter {
    type Item = Arc<dyn UiAttribute>;

    // One match arm per standard attribute slot, in the order they are yielded.
    #[allow(clippy::too_many_lines)]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let item: Option<Arc<dyn UiAttribute>> = match self.idx {
                0 => Some(Arc::new(RoleAttr { namespace: self.namespace, role: self.role.clone() })),
                1 => Some(Arc::new(LazyStdAttr {
                    namespace: self.namespace,
                    kind: StdAttrKind::Name,
                    ctx: self.ctx.clone(),
                })),
                // Listed only with a value (spec `id-attribute`). The read is
                // cached on the ctx, so it happens once per listing.
                2 => self.id_level.and_then(|level| id_at(level, || self.ctx.resolve_id())).map(|id| {
                    Arc::new(IdAttr { namespace: self.namespace, id: id.to_string() }) as Arc<dyn UiAttribute>
                }),
                3 => {
                    // Gated on a non-empty accessible description (D2). The
                    // resolve is cached on the ctx, so the later `.value()`
                    // call on the yielded attribute reuses this roundtrip.
                    if self.ctx.resolve_description().is_some() {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::Description,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                4 => Some(Arc::new(RuntimeIdAttr { namespace: self.namespace, rid: self.rid_str.clone() })),
                5 => Some(Arc::new(TechnologyAttr { namespace: self.namespace })),
                6 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::Bounds,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                7 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::ActivationPoint,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                8 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::IsEnabled,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                9 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::IsVisible,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                10 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::IsInView,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                11 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::IsFocused,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                12 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::SupportedPatterns,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                13 => self.process.process_id.map(|pid| Arc::new(ProcessIdAttr { pid }) as Arc<dyn UiAttribute>),
                14..=18 => {
                    let kind = AppAttr::ALL[usize::from(self.idx - 14)];
                    self.process_values().get(kind.attribute()).map(|value| {
                        Arc::new(AppValueAttr { name: kind.name(), value: value.to_owned() }) as Arc<dyn UiAttribute>
                    })
                }
                19 => {
                    if self.is_window_surface {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::IsActive,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                20 => {
                    if self.is_window_surface {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::IsModal,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                21 => {
                    if self.supports_text {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::Text,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                22..=24 => {
                    if self.is_window_surface {
                        let kind = match self.idx {
                            22 => StdAttrKind::IsMinimized,
                            23 => StdAttrKind::IsMaximized,
                            _ => StdAttrKind::IsTopmost,
                        };
                        Some(Arc::new(LazyStdAttr { namespace: self.namespace, kind, ctx: self.ctx.clone() }))
                    } else {
                        None
                    }
                }
                25 => {
                    if self.supports_component {
                        Some(Arc::new(LazyStdAttr {
                            namespace: self.namespace,
                            kind: StdAttrKind::VisibleBounds,
                            ctx: self.ctx.clone(),
                        }))
                    } else {
                        None
                    }
                }
                // Yield lazy native properties — D-Bus is only called
                // when the consumer invokes `.value()` on the attribute.
                _ => {
                    if self.native_idx < self.native_props.len() {
                        let name = self.native_props[self.native_idx];
                        self.native_idx += 1;
                        return Some(Arc::new(LazyNativeAttr {
                            conn: self.ctx.conn.clone(),
                            obj: self.ctx.obj.clone(),
                            timeouts: Arc::clone(&self.ctx.timeouts),
                            name,
                        }));
                    }
                    return None;
                }
            };

            self.idx = self.idx.saturating_add(1);
            if let Some(attr) = item {
                return Some(attr);
            }
            if self.idx > 26 {
                return None;
            }
        }
    }
}

/// Shared lazy-resolution context for standard attributes.
///
/// D-Bus calls are deferred until first access and cached via `OnceLock`,
/// so multiple attributes that need the same underlying data (e.g. state)
/// share a single D-Bus roundtrip.
struct LazyNodeData {
    conn: Arc<AccessibilityConnection>,
    obj: ObjectRefOwned,
    /// Weak reference to the owning `UiNode`, used for window manager queries.
    owner: Option<Weak<dyn UiNode>>,
    /// Per-runtime window manager cloned from the owning node; `None` when no
    /// runtime-injected window manager is present, in which case
    /// window-manager-backed attributes resolve to their fallback values.
    window_manager: Option<InjectedWindowManager>,
    /// The owning node's per-application timeout latch.
    timeouts: Arc<AppTimeouts>,
    /// Whether this node is a real platform top-level window. Cached at
    /// construction, so asking costs no parent lookup.
    is_real_toplevel: bool,
    /// Whether this node is a grafted transient popup (see
    /// [`AtspiNode::is_transient_popup`]); cached at construction for the
    /// same reason as `is_real_toplevel`.
    is_transient_popup: bool,
    state: OnceLock<Option<StateSet>>,
    extents: OnceLock<Option<Rect>>,
    name: OnceLock<String>,
    id: OnceLock<Option<String>>,
    /// Cached accessible description (`Accessible.Description`). `None` when
    /// empty/unset — see [`resolve_description`].
    description: OnceLock<Option<String>>,
    /// Cached full text content (`GetText(0,-1)`) for text-bearing nodes.
    /// `Some("")` for an empty field; `None` only when the D-Bus read fails.
    text: OnceLock<Option<String>>,
}

impl LazyNodeData {
    fn new(
        conn: Arc<AccessibilityConnection>,
        obj: ObjectRefOwned,
        owner: Option<Weak<dyn UiNode>>,
        is_real_toplevel: bool,
        is_transient_popup: bool,
        window_manager: Option<InjectedWindowManager>,
        timeouts: Arc<AppTimeouts>,
    ) -> Self {
        Self {
            conn,
            obj,
            owner,
            is_real_toplevel,
            is_transient_popup,
            window_manager,
            timeouts,
            state: OnceLock::new(),
            extents: OnceLock::new(),
            name: OnceLock::new(),
            id: OnceLock::new(),
            description: OnceLock::new(),
            text: OnceLock::new(),
        }
    }

    /// A read of this node, whose timeout counts against its application.
    fn call<F: std::future::Future>(&self, call: &'static str, future: F) -> Option<F::Output> {
        block_on_timeout_call(&self.timeouts, bus_name(&self.obj), call, future)
    }

    fn resolve_state(&self) -> Option<StateSet> {
        *self.state.get_or_init(|| {
            accessible_proxy(&self.conn, &self.obj)
                .and_then(|proxy| self.call("Accessible.GetState", proxy.get_state()).and_then(std::result::Result::ok))
        })
    }

    /// Resolve the element's full text content via the AT-SPI `Text`
    /// interface (`GetText(0,-1)`), verbatim. Callers gate this on the
    /// interface being present. Returns `Some("")` for an empty field and
    /// `None` only when the D-Bus read fails.
    fn resolve_text(&self) -> Option<String> {
        self.text
            .get_or_init(|| {
                text_proxy(&self.conn, &self.obj).and_then(|proxy| {
                    self.call("Text.GetText", proxy.get_text(0, -1)).and_then(std::result::Result::ok)
                })
            })
            .clone()
    }

    /// `control:VisibleBounds`: the node's bounds clipped to the area its
    /// ancestors leave visible, by the shared computation (spec
    /// `element-visible-area`). Not cached: it follows the ancestors'
    /// geometry, which the computation shares within one query.
    fn resolve_visible_bounds(&self) -> Rect {
        let bounds = self.resolve_extents().unwrap_or_else(empty_rect);
        match self.owner.as_ref().and_then(Weak::upgrade) {
            Some(node) => visible_part(node.as_ref(), bounds),
            None => VisibleArea::Unbounded.clip(bounds),
        }
    }

    fn resolve_extents(&self) -> Option<Rect> {
        *self.extents.get_or_init(|| extents::resolve_bounds(self))
    }

    /// The node these attributes belong to, as the provider built it.
    fn with_node<R>(&self, f: impl FnOnce(&AtspiNode) -> R) -> Option<R> {
        let node = self.owner.as_ref()?.upgrade()?;
        Some(f(node.as_any()?.downcast_ref::<AtspiNode>()?))
    }

    fn on_popup_layer(&self) -> bool {
        self.with_node(AtspiNode::is_on_popup_layer).unwrap_or(false)
    }

    /// The node's extents in the given coordinate type, as its toolkit reports
    /// them.
    fn extents_in(&self, coord_type: CoordType) -> Option<Rect> {
        component_proxy(&self.conn, &self.obj).and_then(|proxy| {
            self.call("Component.GetExtents", proxy.get_extents(coord_type))
                .and_then(std::result::Result::ok)
                .map(|(x, y, w, h)| Rect::new(f64::from(x), f64::from(y), f64::from(w), f64::from(h)))
        })
    }

    /// Unix PID of the application owning this node's bus name (the number
    /// of [`AtspiNode::resolve_peer`]; uncached — `resolve_extents` memoizes
    /// the whole result).
    fn resolve_process_id(&self) -> Option<u32> {
        let bus_name = self.obj.name_as_str()?;
        crate::identity::peer_of(self.conn.connection(), bus_name).number
    }

    /// Run `read` with the window manager, this top-level node and how the
    /// records name it; `None` without a window manager or a living node.
    fn with_window_manager<R>(
        &self,
        read: impl FnOnce(&dyn WindowManager, &dyn UiNode, &window_state::Subject<'_>) -> R,
    ) -> Option<R> {
        let node = self.owner.as_ref()?.upgrade()?;
        let window_manager = self.window_manager.as_ref()?;
        let describe = || ExtentSources::describe(self);
        let subject = window_state::Subject {
            bus_name: self.obj.name_as_str().unwrap_or("<unknown>"),
            path: self.obj.path_as_str(),
            describe: &describe,
        };
        Some(read(&**window_manager, node.as_ref(), &subject))
    }

    /// Resolve the toolkit identifier for the application owning this node.
    fn resolve_toolkit(&self) -> Option<String> {
        resolve_toolkit_name(&self.conn, &self.timeouts, &self.obj)
    }

    fn resolve_name(&self) -> &str {
        self.name.get_or_init(|| resolve_name(&self.conn, &self.timeouts, &self.obj))
    }

    fn resolve_id(&self) -> Option<&str> {
        self.id.get_or_init(|| resolve_id(&self.conn, &self.timeouts, &self.obj)).as_deref()
    }

    fn resolve_description(&self) -> Option<&str> {
        self.description.get_or_init(|| resolve_description(&self.conn, &self.timeouts, &self.obj)).as_deref()
    }

    /// Whether this window is the active (foreground) window, as the
    /// window manager reports it. `false` without a window manager, or when it
    /// cannot find the window or say (see [`window_state`]).
    fn resolve_is_active_window(&self) -> bool {
        self.with_window_manager(window_state::is_active).unwrap_or(false)
    }

    /// This window's minimized/maximized/topmost state, as the window manager
    /// reports it. `None` without a window manager, or when it cannot find the
    /// window or report its state (see [`window_state`]).
    fn resolve_window_state(&self) -> Option<WindowState> {
        self.with_window_manager(window_state::state).flatten()
    }
}

impl ExtentSources for LazyNodeData {
    /// Whether this node is a real platform top-level window (direct child of
    /// an application-level node, and not a popup). See
    /// [`AtspiNode::is_window_surface`] for the rationale.
    fn is_real_toplevel(&self) -> bool {
        self.is_real_toplevel && !self.on_popup_layer()
    }

    fn is_popup(&self) -> bool {
        self.is_transient_popup || self.on_popup_layer()
    }

    /// Ask the registered window manager for the geometry of this window.
    fn window_manager_geometry(&self) -> Option<Result<WindowGeometry, WindowManagerFailure>> {
        let node = self.owner.as_ref()?.upgrade()?;
        let wm = self.window_manager.as_ref()?;
        Some(extents::window_manager_geometry(&**wm, node.as_ref()))
    }

    fn substitutions(&self) -> Option<(&Substitutions, TopLevelKey)> {
        let wm = self.window_manager.as_ref()?;
        let key = TopLevelKey { bus_name: self.obj.name_as_str()?.to_owned(), path: self.obj.path_as_str().to_owned() };
        Some((wm.substitutions(), key))
    }

    fn describe(&self) -> String {
        match self.owner.as_ref().and_then(Weak::upgrade) {
            Some(node) => platynui_core::ui::describe(node.as_ref()),
            None => "a dropped top-level window".to_owned(),
        }
    }

    fn screen_extents(&self) -> Option<Rect> {
        self.extents_in(CoordType::Screen)
    }

    fn window_extents(&self) -> Option<Rect> {
        self.extents_in(CoordType::Window)
    }

    fn toolkit(&self) -> Option<String> {
        self.resolve_toolkit()
    }

    fn screen_is_desktop(&self) -> bool {
        self.window_manager.as_ref().is_none_or(|wm| wm.toolkit_screen_coordinates_are_desktop())
    }

    fn popups(&self) -> Option<Vec<PopupGeometry>> {
        let wm = self.window_manager.as_ref()?;
        wm.popups(self.resolve_process_id()?).ok()
    }

    fn ancestor_reference(&self) -> Option<Reference> {
        let node = self.owner.as_ref()?.upgrade()?;
        let parent = node.parent_arc()?;
        parent.as_any()?.downcast_ref::<AtspiNode>()?.placement_reference()
    }

    fn child_popup(&self, popups: &[PopupGeometry], parent_depth: u32) -> Option<Reference> {
        let node = self.owner.as_ref()?.upgrade()?;
        node.children().find_map(|child| {
            let child = child.as_any()?.downcast_ref::<AtspiNode>()?;
            if !child.is_on_popup_layer() {
                return None;
            }
            extents::listed_popup_reference(&child.extent_sources(), popups, parent_depth)
        })
    }
}

/// The popups the platform listed for each process during one query.
type ListedPopups = (Evaluation, HashMap<u32, Option<Vec<PopupGeometry>>>);

thread_local! {
    /// The popups the platform listed per process, read once per query
    /// (spec `element-visible-area`); replaced when the next query starts.
    static LISTED_POPUPS: RefCell<Option<ListedPopups>> = const { RefCell::new(None) };
}

/// The platform's popups for the process of `sources`, shared between the
/// nodes of the query running on this thread; read anew outside a query.
fn listed_popups(sources: &LazyNodeData) -> Option<Vec<PopupGeometry>> {
    let Some(query) = Evaluation::current() else {
        return sources.popups();
    };
    let pid = sources.resolve_process_id()?;
    let remembered = LISTED_POPUPS.with(|memo| {
        memo.borrow().as_ref().filter(|(seen, _)| *seen == query).and_then(|(_, popups)| popups.get(&pid).cloned())
    });
    if let Some(popups) = remembered {
        return popups;
    }
    let popups = sources.popups();
    LISTED_POPUPS.with(|memo| {
        let mut memo = memo.borrow_mut();
        let by_process = match memo.as_mut() {
            Some((seen, by_process)) if *seen == query => by_process,
            _ => &mut memo.insert((query, HashMap::new())).1,
        };
        by_process.insert(pid, popups.clone());
    });
    popups
}

/// Whether `inner` lies inside `outer`, edges included.
fn rect_contains(outer: Rect, inner: Rect) -> bool {
    inner.left() >= outer.left()
        && inner.top() >= outer.top()
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

/// Whether two rectangles agree within a pixel per edge, the rounding of the
/// integer coordinates AT-SPI and the window system report.
fn same_rect(a: Rect, b: Rect) -> bool {
    const TOLERANCE: f64 = 1.0;
    (a.left() - b.left()).abs() <= TOLERANCE
        && (a.top() - b.top()).abs() <= TOLERANCE
        && (a.right() - b.right()).abs() <= TOLERANCE
        && (a.bottom() - b.bottom()).abs() <= TOLERANCE
}

/// Discriminant for lazily-evaluated standard attributes.
#[derive(Clone, Copy)]
enum StdAttrKind {
    Name,
    Description,
    Bounds,
    ActivationPoint,
    IsEnabled,
    IsVisible,
    IsInView,
    VisibleBounds,
    IsFocused,
    SupportedPatterns,
    IsActive,
    IsModal,
    IsMinimized,
    IsMaximized,
    IsTopmost,
    Text,
}

/// A lazily-evaluated standard attribute.
///
/// The attribute's name and namespace are available immediately; the actual
/// D-Bus roundtrip to resolve the value is deferred until
/// [`UiAttribute::value()`] is called.  Multiple attributes sharing the same
/// underlying data (e.g. state-dependent flags) reuse a single
/// [`LazyNodeData`] context so the D-Bus call happens at most once.
struct LazyStdAttr {
    namespace: Namespace,
    kind: StdAttrKind,
    ctx: Arc<LazyNodeData>,
}

impl UiAttribute for LazyStdAttr {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        match self.kind {
            StdAttrKind::Name => common::NAME,
            StdAttrKind::Description => common::DESCRIPTION,
            StdAttrKind::Bounds => element::BOUNDS,
            StdAttrKind::ActivationPoint => activation_target::ACTIVATION_POINT,
            StdAttrKind::IsEnabled => element::IS_ENABLED,
            StdAttrKind::IsVisible => element::IS_VISIBLE,
            StdAttrKind::IsInView => element::IS_IN_VIEW,
            StdAttrKind::VisibleBounds => element::VISIBLE_BOUNDS,
            StdAttrKind::IsFocused => focusable::IS_FOCUSED,
            StdAttrKind::SupportedPatterns => common::SUPPORTED_PATTERNS,
            StdAttrKind::IsActive => window_state_attr::IS_ACTIVE,
            StdAttrKind::IsModal => window_state_attr::IS_MODAL,
            StdAttrKind::IsMinimized => minimizable::IS_MINIMIZED,
            StdAttrKind::IsMaximized => maximizable::IS_MAXIMIZED,
            StdAttrKind::IsTopmost => window_state_attr::IS_TOPMOST,
            StdAttrKind::Text => text_content::TEXT,
        }
    }

    fn value(&self) -> UiValue {
        match self.kind {
            StdAttrKind::Name => UiValue::from(self.ctx.resolve_name().to_string()),
            StdAttrKind::Description => UiValue::from(self.ctx.resolve_description().unwrap_or_default().to_string()),
            StdAttrKind::Bounds => {
                let rect = self.ctx.resolve_extents().unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0));
                UiValue::from(rect)
            }
            StdAttrKind::ActivationPoint => {
                // AT-SPI has no clickable point: the center of the visible part
                // (spec `element-visible-area`).
                let rect = self.ctx.resolve_extents().unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0));
                UiValue::from(fallback_activation_point(rect, self.ctx.resolve_visible_bounds()))
            }
            StdAttrKind::IsEnabled => {
                let enabled = self
                    .ctx
                    .resolve_state()
                    .is_some_and(|s| s.contains(State::Enabled) || s.contains(State::Sensitive));
                UiValue::from(enabled)
            }
            StdAttrKind::IsVisible => {
                let visible =
                    self.ctx.resolve_state().is_some_and(|s| s.contains(State::Visible) || s.contains(State::Showing));
                UiValue::from(visible)
            }
            StdAttrKind::IsInView => {
                let visible =
                    self.ctx.resolve_state().is_some_and(|s| s.contains(State::Visible) || s.contains(State::Showing));
                UiValue::from(visible && !self.ctx.resolve_visible_bounds().is_empty())
            }
            StdAttrKind::VisibleBounds => UiValue::from(self.ctx.resolve_visible_bounds()),
            StdAttrKind::IsFocused => {
                let focused = self.ctx.resolve_state().is_some_and(|s| s.contains(State::Focused));
                UiValue::from(focused)
            }
            StdAttrKind::SupportedPatterns => {
                let focusable = self
                    .ctx
                    .resolve_state()
                    .is_some_and(|s| s.contains(State::Focusable) || s.contains(State::Focused));
                let window_surface = self.ctx.is_real_toplevel();
                let mut patterns = Vec::new();
                if focusable {
                    patterns.push(PatternName::from(pattern_names::FOCUSABLE));
                }
                if window_surface {
                    patterns.push(PatternName::from(pattern_names::ACTIVATABLE));
                    patterns.push(PatternName::from(pattern_names::MINIMIZABLE));
                    patterns.push(PatternName::from(pattern_names::MAXIMIZABLE));
                    patterns.push(PatternName::from(pattern_names::RESTORABLE));
                    patterns.push(PatternName::from(pattern_names::CLOSEABLE));
                    patterns.push(PatternName::from(pattern_names::MOVABLE));
                    patterns.push(PatternName::from(pattern_names::RESIZABLE));
                    patterns.push(PatternName::from(pattern_names::RESPONSIVE));
                }
                supported_patterns_value(&patterns)
            }
            StdAttrKind::IsActive => UiValue::from(self.ctx.resolve_is_active_window()),
            StdAttrKind::IsModal => {
                let modal = self.ctx.resolve_state().is_some_and(|s| s.contains(State::Modal));
                UiValue::from(modal)
            }
            StdAttrKind::IsMinimized => {
                UiValue::from(self.ctx.resolve_window_state().is_some_and(|state| state.is_minimized()))
            }
            StdAttrKind::IsMaximized => {
                UiValue::from(self.ctx.resolve_window_state().is_some_and(|state| state.is_maximized()))
            }
            StdAttrKind::IsTopmost => UiValue::from(self.ctx.resolve_window_state().is_some_and(|state| state.topmost)),
            StdAttrKind::Text => {
                // Verbatim GetText(0,-1); an empty text field stays
                // present-and-empty, not Null (spec `attribute-values`).
                self.ctx.resolve_text().map_or(UiValue::Null, UiValue::from)
            }
        }
    }
}

struct RoleAttr {
    namespace: Namespace,
    role: String,
}

impl UiAttribute for RoleAttr {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        common::ROLE
    }

    fn value(&self) -> UiValue {
        UiValue::from(self.role.clone())
    }
}

/// `control:Id`, built only from a value [`id_at`] answered.
struct IdAttr {
    namespace: Namespace,
    id: String,
}

impl UiAttribute for IdAttr {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        common::ID
    }

    fn value(&self) -> UiValue {
        UiValue::from(self.id.clone())
    }
}

struct RuntimeIdAttr {
    namespace: Namespace,
    rid: String,
}

impl UiAttribute for RuntimeIdAttr {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        common::RUNTIME_ID
    }

    fn value(&self) -> UiValue {
        UiValue::from(self.rid.clone())
    }
}

struct TechnologyAttr {
    namespace: Namespace,
}

impl UiAttribute for TechnologyAttr {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        common::TECHNOLOGY
    }

    fn value(&self) -> UiValue {
        UiValue::from(TECHNOLOGY)
    }
}

struct ProcessIdAttr {
    pid: u32,
}

impl UiAttribute for ProcessIdAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }

    fn name(&self) -> &str {
        application::PROCESS_ID
    }

    fn value(&self) -> UiValue {
        UiValue::from(i64::from(self.pid))
    }
}

// ---------------------------------------------------------------------------
// Process-derived attributes of an application node
//
// `@ProcessId` reports the number the bus daemon gave for the application's
// connection. The five `app:*` attributes read the local process table — only
// through a number valid in the runtime's namespace, and only as far as it
// could actually be read. There is no architecture among them: Linux keeps none
// per process, and the only source left would be the executable's ELF header.
// ---------------------------------------------------------------------------

/// What an application node reports about its process, from what the bus daemon
/// said about its connection (design D3, D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ProcessAttributes {
    /// `@ProcessId`: the number the application's own environment knows it by,
    /// reported whether or not it is valid in the runtime's namespace.
    process_id: Option<u32>,
    /// The number the `app:*` block is read with — present only under local
    /// numbering, so the local process table is never read with a number from
    /// another namespace.
    process_table: Option<u32>,
}

impl From<PeerIdentity> for ProcessAttributes {
    fn from(peer: PeerIdentity) -> Self {
        Self { process_id: peer.number, process_table: peer.local_number }
    }
}

/// The process an application node reads its `app:*` block through: the one
/// recorded in `cell`, or, before one is, the process `number` stands for now,
/// which is then recorded. Nothing is recorded without a number, so a node
/// whose number is not known yet records it later.
fn recorded_identity(cell: &OnceLock<Option<ProcessIdentity>>, number: Option<u32>) -> Option<ProcessIdentity> {
    if let Some(recorded) = cell.get() {
        return recorded.clone();
    }
    let number = number?;
    cell.get_or_init(|| ProcessIdentity::capture(number)).clone()
}

/// What a node at `level` reports about its process: its application's peer at
/// the application level — asked for only there — and nothing below it, whatever
/// interfaces the node reports.
fn process_attributes_at(level: Level, peer: impl FnOnce() -> PeerIdentity) -> ProcessAttributes {
    match level {
        Level::Application => ProcessAttributes::from(peer()),
        Level::BelowApplication => ProcessAttributes::default(),
    }
}

/// The `Id` of a node at `level` (spec `id-attribute`), for the accessor and the
/// attribute alike: none at the application level, whose identity is its
/// `@ProcessId`, without asking for the accessible-id; below it, the toolkit's
/// identifier, which `accessible_id` answers only when there is one.
fn id_at<T>(level: Level, accessible_id: impl FnOnce() -> Option<T>) -> Option<T> {
    match level {
        Level::Application => None,
        Level::BelowApplication => accessible_id(),
    }
}

/// The five `app:*` attributes read from the local process table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppAttr {
    ProcessName,
    ExecutablePath,
    CommandLine,
    UserName,
    StartTime,
}

impl AppAttr {
    /// In the order the attribute iterator emits them.
    const ALL: [Self; 5] =
        [Self::ProcessName, Self::ExecutablePath, Self::CommandLine, Self::UserName, Self::StartTime];

    /// The process-table attribute `namespace`/`name` names, if it names one.
    fn named(namespace: Namespace, name: &str) -> Option<Self> {
        if namespace != Namespace::App {
            return None;
        }
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    fn name(self) -> &'static str {
        match self {
            Self::ProcessName => application::PROCESS_NAME,
            Self::ExecutablePath => application::EXECUTABLE_PATH,
            Self::CommandLine => application::COMMAND_LINE,
            Self::UserName => application::USER_NAME,
            Self::StartTime => application::START_TIME,
        }
    }

    /// The process attribute of `platynui-process` this one reads.
    const fn attribute(self) -> ProcessAttribute {
        match self {
            Self::ProcessName => ProcessAttribute::ProcessName,
            Self::ExecutablePath => ProcessAttribute::ExecutablePath,
            Self::CommandLine => ProcessAttribute::CommandLine,
            Self::UserName => ProcessAttribute::UserName,
            Self::StartTime => ProcessAttribute::StartTime,
        }
    }
}

/// A process-table attribute, present only when its value could be read, and
/// only while the process is still the recorded one.
///
/// Presence is decided here, when the attribute is enumerated, rather than at
/// `value()` time: a value that cannot be read is no attribute at all, never an
/// empty string, a null or `"unknown"` that nothing could tell from a real one.
fn app_attribute(kind: AppAttr, process: &ProcessIdentity) -> Option<Arc<dyn UiAttribute>> {
    let value = process.read(kind.attribute())?;
    Some(Arc::new(AppValueAttr { name: kind.name(), value }))
}

/// A process-table value that was actually read.
struct AppValueAttr {
    name: &'static str,
    value: String,
}

impl UiAttribute for AppValueAttr {
    fn namespace(&self) -> Namespace {
        Namespace::App
    }

    fn name(&self) -> &str {
        self.name
    }

    fn value(&self) -> UiValue {
        UiValue::from(self.value.clone())
    }
}

/// A lazily-evaluated native AT-SPI property attribute.
///
/// Iterating over attributes yields these without any D-Bus calls.
/// The actual D-Bus roundtrip is deferred until [`UiAttribute::value()`] is
/// called, so the `XPath` engine only pays for properties it actually reads.
struct LazyNativeAttr {
    conn: Arc<AccessibilityConnection>,
    obj: ObjectRefOwned,
    /// The owning node's per-application timeout latch.
    timeouts: Arc<AppTimeouts>,
    /// Property name in `"Interface.Property"` format.
    name: &'static str,
}

impl UiAttribute for LazyNativeAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Native
    }

    fn name(&self) -> &str {
        self.name
    }

    fn value(&self) -> UiValue {
        match self.name.split_once('.') {
            Some(("Accessible", prop)) => self.fetch_accessible(prop),
            Some(("Action", prop)) => self.fetch_action(prop),
            Some(("Application", prop)) => self.fetch_application(prop),
            Some(("Component", prop)) => self.fetch_component(prop),
            Some(("Document", prop)) => self.fetch_document(prop),
            Some(("Hyperlink", prop)) => self.fetch_hyperlink(prop),
            Some(("Hypertext", prop)) => self.fetch_hypertext(prop),
            Some(("Image", prop)) => self.fetch_image(prop),
            Some(("Selection", prop)) => self.fetch_selection(prop),
            Some(("Table", prop)) => self.fetch_table(prop),
            Some(("TableCell", prop)) => self.fetch_table_cell(prop),
            Some(("Text", prop)) => self.fetch_text(prop),
            Some(("Value", prop)) => self.fetch_value_iface(prop),
            _ => UiValue::Null,
        }
    }
}

impl LazyNativeAttr {
    /// A read of this attribute, named by the attribute, whose timeout counts
    /// against the node's application.
    fn call<F: std::future::Future>(&self, future: F) -> Option<F::Output> {
        block_on_timeout_call(&self.timeouts, bus_name(&self.obj), self.name, future)
    }

    /// Fetch a D-Bus property and convert the result directly to [`UiValue`].
    ///
    /// Returns [`UiValue::Null`] on timeout or D-Bus error.
    fn fetch<T: Into<UiValue>, E>(&self, future: impl std::future::Future<Output = Result<T, E>>) -> UiValue {
        self.call(future).and_then(std::result::Result::ok).map_or(UiValue::Null, Into::into)
    }

    /// Fetch a D-Bus string property as reported, `""` included (see
    /// [`native_string`]). Returns [`UiValue::Null`] on timeout or D-Bus error.
    fn fetch_str<E>(&self, future: impl std::future::Future<Output = Result<String, E>>) -> UiValue {
        native_string(self.call(future).and_then(std::result::Result::ok))
    }

    /// Fetch a D-Bus property and apply a custom mapping to [`UiValue`].
    fn fetch_map<T, E>(
        &self,
        future: impl std::future::Future<Output = Result<T, E>>,
        f: impl FnOnce(T) -> UiValue,
    ) -> UiValue {
        self.call(future).and_then(std::result::Result::ok).map_or(UiValue::Null, f)
    }

    /// Shorthand for converting a D-Bus integer property to `UiValue::Integer`.
    fn fetch_int<T: Into<i64>, E>(&self, future: impl std::future::Future<Output = Result<T, E>>) -> UiValue {
        self.fetch_map(future, |v| UiValue::from(v.into()))
    }

    /// Fetch a D-Bus property that returns a `HashMap<String, String>` and
    /// convert it to a [`UiValue::Object`].  Returns [`UiValue::Null`] when
    /// the call fails, times out, or the map is empty.
    fn fetch_string_map<E>(
        &self,
        future: impl std::future::Future<Output = Result<std::collections::HashMap<String, String>, E>>,
    ) -> UiValue {
        self.call(future)
            .and_then(std::result::Result::ok)
            .filter(|attrs| !attrs.is_empty())
            .map_or(UiValue::Null, |attrs| string_map_object(&attrs))
    }
}

/// Convert D-Bus extents `(x, y, w, h)` to a [`Rect`] value.
fn extents_value((x, y, w, h): (i32, i32, i32, i32)) -> UiValue {
    UiValue::from(Rect::new(f64::from(x), f64::from(y), f64::from(w), f64::from(h)))
}

/// Convert D-Bus position `(x, y)` to a [`Point`] value.
fn position_value((x, y): (i32, i32)) -> UiValue {
    UiValue::from(Point::new(f64::from(x), f64::from(y)))
}

/// Convert D-Bus size `(w, h)` to a [`Size`] value.
fn size_value((w, h): (i32, i32)) -> UiValue {
    UiValue::from(Size::new(f64::from(w), f64::from(h)))
}

impl LazyNativeAttr {
    fn fetch_accessible(&self, prop: &str) -> UiValue {
        let Some(proxy) = accessible_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "Name" => self.fetch_str(proxy.name()),
            "Description" => self.fetch_str(proxy.description()),
            "HelpText" => self.fetch_str(proxy.help_text()),
            "Locale" => self.fetch_str(proxy.locale()),
            "Role" => self.fetch_map(proxy.get_role(), |role| UiValue::from(role.name().to_string())),
            "RoleName" => self.fetch_str(proxy.get_role_name()),
            "LocalizedRoleName" => self.fetch_str(proxy.get_localized_role_name()),
            "AccessibleId" => self.fetch_str(proxy.accessible_id()),
            "ChildCount" => self.fetch_int(proxy.child_count()),
            "IndexInParent" => self.fetch_int(proxy.get_index_in_parent()),
            "Interfaces" => self.fetch_map(proxy.get_interfaces(), interface_set_value),
            "State" => self.fetch_map(proxy.get_state(), state_set_value),
            "Attributes" => self.fetch_map(proxy.get_attributes(), |attrs| {
                let pairs: Vec<(String, String)> = attrs.into_iter().collect();
                attributes_object(&pairs)
            }),
            _ => UiValue::Null,
        }
    }

    fn fetch_action(&self, prop: &str) -> UiValue {
        let Some(proxy) = action_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "NActions" => self.fetch_int(proxy.n_actions()),
            "Actions" => {
                let Some(actions) = block_on_timeout_call(
                    &self.timeouts,
                    bus_name(&self.obj),
                    "Action.GetActions",
                    proxy.get_actions(),
                )
                .and_then(std::result::Result::ok) else {
                    return UiValue::Null;
                };
                // Enrich each action with its non-localized machine-readable
                // name via the per-index `GetName` method.
                // AT-SPI indexes actions with an i32; an action list never
                // approaches `i32::MAX` entries.
                #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                let names: Vec<Option<String>> = (0..actions.len() as i32)
                    .map(|i| {
                        block_on_timeout_call(&self.timeouts, bus_name(&self.obj), "Action.GetName", proxy.get_name(i))
                            .and_then(std::result::Result::ok)
                    })
                    .collect();
                actions_value(actions, &names)
            }
            _ => UiValue::Null,
        }
    }

    fn fetch_application(&self, prop: &str) -> UiValue {
        let Some(proxy) = application_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "Id" => self.fetch_map(proxy.id(), |id| UiValue::from(i64::from(id))),
            "Version" => self.fetch_str(proxy.version()),
            "ToolkitName" => self.fetch_str(proxy.toolkit_name()),
            "AtspiVersion" => self.fetch_str(proxy.atspi_version()),
            "BusAddress" => self.fetch_str(proxy.get_application_bus_address()),
            _ => UiValue::Null,
        }
    }

    fn fetch_component(&self, prop: &str) -> UiValue {
        let Some(proxy) = component_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "Alpha" => self.fetch(proxy.get_alpha()),
            "Extents.Screen" => self.fetch_map(proxy.get_extents(CoordType::Screen), extents_value),
            "Extents.Window" => self.fetch_map(proxy.get_extents(CoordType::Window), extents_value),
            "Extents.Parent" => self.fetch_map(proxy.get_extents(CoordType::Parent), extents_value),
            "Position.Screen" => self.fetch_map(proxy.get_position(CoordType::Screen), position_value),
            "Position.Window" => self.fetch_map(proxy.get_position(CoordType::Window), position_value),
            "Position.Parent" => self.fetch_map(proxy.get_position(CoordType::Parent), position_value),
            "Size" => self.fetch_map(proxy.get_size(), size_value),
            "Layer" => self.fetch_map(proxy.get_layer(), |layer| UiValue::from(format!("{layer:?}"))),
            "MDIZOrder" => self.fetch_map(proxy.get_mdiz_order(), |order| UiValue::from(i64::from(order))),
            _ => UiValue::Null,
        }
    }

    fn fetch_document(&self, prop: &str) -> UiValue {
        let Some(proxy) = document_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "PageCount" => self.fetch_int(proxy.page_count()),
            "CurrentPageNumber" => self.fetch_int(proxy.current_page_number()),
            "Locale" => self.fetch_str(proxy.get_locale()),
            "Attributes" => self.fetch_string_map(proxy.get_attributes()),
            _ => UiValue::Null,
        }
    }

    fn fetch_hyperlink(&self, prop: &str) -> UiValue {
        let Some(proxy) = hyperlink_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "IsValid" => self.fetch(proxy.is_valid()),
            "EndIndex" => self.fetch_int(proxy.end_index()),
            "StartIndex" => self.fetch_int(proxy.start_index()),
            "NAnchors" => self.fetch_int(proxy.n_anchors()),
            _ => UiValue::Null,
        }
    }

    fn fetch_hypertext(&self, prop: &str) -> UiValue {
        let Some(proxy) = hypertext_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "NLinks" => self.fetch_int(proxy.get_n_links()),
            _ => UiValue::Null,
        }
    }

    fn fetch_image(&self, prop: &str) -> UiValue {
        let Some(proxy) = image_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "Description" => self.fetch_str(proxy.image_description()),
            "Locale" => self.fetch_str(proxy.image_locale()),
            "Extents.Screen" => self.fetch_map(proxy.get_image_extents(CoordType::Screen), extents_value),
            "Extents.Window" => self.fetch_map(proxy.get_image_extents(CoordType::Window), extents_value),
            "Extents.Parent" => self.fetch_map(proxy.get_image_extents(CoordType::Parent), extents_value),
            "Position.Screen" => self.fetch_map(proxy.get_image_position(CoordType::Screen), position_value),
            "Position.Window" => self.fetch_map(proxy.get_image_position(CoordType::Window), position_value),
            "Position.Parent" => self.fetch_map(proxy.get_image_position(CoordType::Parent), position_value),
            "Size" => self.fetch_map(proxy.get_image_size(), size_value),
            _ => UiValue::Null,
        }
    }

    fn fetch_selection(&self, prop: &str) -> UiValue {
        let Some(proxy) = selection_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "NSelectedChildren" => self.fetch_int(proxy.n_selected_children()),
            _ => UiValue::Null,
        }
    }

    fn fetch_table(&self, prop: &str) -> UiValue {
        let Some(proxy) = table_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "NColumns" => self.fetch_int(proxy.n_columns()),
            "NRows" => self.fetch_int(proxy.n_rows()),
            "NSelectedColumns" => self.fetch_int(proxy.n_selected_columns()),
            "NSelectedRows" => self.fetch_int(proxy.n_selected_rows()),
            "SelectedRows" => self.fetch_map(proxy.get_selected_rows(), |rows| {
                UiValue::from(rows.into_iter().map(i64::from).collect::<Vec<_>>())
            }),
            "SelectedColumns" => self.fetch_map(proxy.get_selected_columns(), |cols| {
                UiValue::from(cols.into_iter().map(i64::from).collect::<Vec<_>>())
            }),
            _ => UiValue::Null,
        }
    }

    fn fetch_table_cell(&self, prop: &str) -> UiValue {
        let Some(proxy) = table_cell_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "ColumnSpan" => self.fetch_int(proxy.column_span()),
            "RowSpan" => self.fetch_int(proxy.row_span()),
            "Position" => self.fetch_map(proxy.position(), |(row, col)| row_column_value(row, col)),
            _ => UiValue::Null,
        }
    }

    fn fetch_text(&self, prop: &str) -> UiValue {
        let Some(proxy) = text_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "CharacterCount" => self.fetch_int(proxy.character_count()),
            "CaretOffset" => self.fetch_int(proxy.caret_offset()),
            "NSelections" => self.fetch_int(proxy.get_n_selections()),
            "DefaultAttributes" => self.fetch_string_map(proxy.get_default_attributes()),
            "DefaultAttributeSet" => self.fetch_string_map(proxy.get_default_attribute_set()),
            _ => UiValue::Null,
        }
    }

    fn fetch_value_iface(&self, prop: &str) -> UiValue {
        let Some(proxy) = value_proxy(&self.conn, &self.obj) else {
            return UiValue::Null;
        };
        match prop {
            "CurrentValue" => self.fetch(proxy.current_value()),
            "MaximumValue" => self.fetch(proxy.maximum_value()),
            "MinimumValue" => self.fetch(proxy.minimum_value()),
            "MinimumIncrement" => self.fetch(proxy.minimum_increment()),
            "Text" => self.fetch_str(proxy.text()),
            _ => UiValue::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{Answer, ConnectionIdentity};

    // ---- process-derived attributes of an application node ----

    /// No process has this number: Linux caps `pid_max` at 2^22.
    const NO_SUCH_PROCESS: u32 = u32::MAX;
    const OURS: u32 = 4242;
    const APP: u32 = 17;

    /// What a peer looks like once the daemon answered `for_us` about our own
    /// connection and `for_app` about the application's.
    fn peer_under(for_us: Answer, for_app: Answer) -> PeerIdentity {
        let identity = ConnectionIdentity::new(OURS, ":1.1".to_string());
        identity.record_numbering(for_us);
        identity.record_peer(":1.9", for_app)
    }

    /// Our own connection numbered as we number ourselves: local numbering.
    const LOCAL: Answer = Answer::Definitive(Some(OURS));
    /// A daemon that cannot see us: no identity.
    const BLIND: Answer = Answer::Definitive(None);

    /// Every shape a daemon answers in when it cannot tell an application's
    /// process — the three measured ones and a call that did not complete.
    /// "Omitted" and "`UnixProcessIdUnknown`" reach this layer alike, as a
    /// definitive `None` (see `identity::classify_error`).
    const CANNOT_TELL: [Answer; 3] = [Answer::Definitive(Some(0)), Answer::Definitive(None), Answer::Transient];

    // Spec: *An attribute that cannot be determined is absent, not guessed* —
    // the attribute-layer half of task 2.5.
    #[test]
    fn a_process_table_value_that_cannot_be_read_is_no_attribute() {
        let cell = OnceLock::new();
        assert!(
            recorded_identity(&cell, Some(NO_SUCH_PROCESS)).is_none(),
            "no process has the number, so no app attribute is read"
        );
        // The positive control: a process that can be read gives attributes.
        let own = ProcessIdentity::capture(std::process::id()).expect("the own process exists");
        for kind in [AppAttr::ProcessName, AppAttr::StartTime] {
            assert!(app_attribute(kind, &own).is_some(), "{kind:?} of the own process");
        }
    }

    /// Set for the child process that [`waiting_child`] runs as.
    const WAITING_CHILD_ENV: &str = "PLATYNUI_ATSPI_TEST_WAITING_CHILD";

    /// Not a test of its own: the child process of the test below, which only
    /// waits until it is killed, or half a minute at most.
    #[test]
    #[ignore = "the child process of a test that starts it"]
    fn waiting_child() {
        if std::env::var_os(WAITING_CHILD_ENV).is_some() {
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    }

    /// Spec (`application-process-attributes`): *An application node whose
    /// process has ended reports no process attributes*. The process is
    /// recorded once, so a later number, such as one reused by another
    /// process, is never read in its place.
    #[test]
    fn a_node_reads_only_the_process_recorded_for_it() {
        let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args(["--exact", "node::tests::waiting_child", "--ignored"])
            .env(WAITING_CHILD_ENV, "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start the child");
        let cell = OnceLock::new();
        let recorded = recorded_identity(&cell, Some(child.id())).expect("the child exists");
        assert!(!recorded.read_all().is_empty(), "the living child is readable");

        child.kill().expect("kill the child");
        child.wait().expect("reap the child");
        // Another number now: the own process, which is readable. The node
        // still reads through the ended child's record, and gets nothing.
        let again = recorded_identity(&cell, Some(std::process::id())).expect("the record stays");
        assert_eq!(again, recorded);
        assert!(again.read_all().is_empty(), "the ended child reads nothing");
    }

    // Task 2.6: the attribute split, as a pure choice over the daemon's number
    // and the connection's verdict.
    #[test]
    fn the_number_is_reported_although_it_is_not_locally_valid() {
        let reported = ProcessAttributes::from(peer_under(BLIND, Answer::Definitive(Some(APP))));
        assert_eq!(reported.process_id, Some(APP));
    }

    #[test]
    fn no_process_id_and_never_zero_when_the_daemon_cannot_tell() {
        for for_us in [LOCAL, BLIND] {
            for for_app in CANNOT_TELL {
                let reported = ProcessAttributes::from(peer_under(for_us, for_app));
                assert_eq!(reported.process_id, None, "{for_us:?} / {for_app:?}");
                assert_eq!(reported.process_table, None, "{for_us:?} / {for_app:?}");
            }
        }
    }

    #[test]
    fn no_process_table_under_no_identity_although_the_process_id_is_reported() {
        let reported = ProcessAttributes::from(peer_under(BLIND, Answer::Definitive(Some(APP))));
        assert_eq!(reported.process_id, Some(APP));
        assert_eq!(reported.process_table, None, "nothing may read /proc with a foreign number");
    }

    #[test]
    fn both_open_under_local_numbering() {
        let reported = ProcessAttributes::from(peer_under(LOCAL, Answer::Definitive(Some(APP))));
        assert_eq!(reported.process_id, Some(APP));
        assert_eq!(reported.process_table, Some(APP));
    }

    // Spec: *Process attributes and Id follow the level, not the interface*. A
    // node below the application level may report the Application interface
    // (Avalonia's windows do) and shares its application's bus peer; neither
    // gives it the application's process.
    #[test]
    fn below_the_application_level_a_known_process_is_no_attribute() {
        let reported =
            process_attributes_at(Level::BelowApplication, || peer_under(LOCAL, Answer::Definitive(Some(APP))));
        assert_eq!(reported, ProcessAttributes::default());
    }

    #[test]
    fn at_the_application_level_the_process_is_reported() {
        let peer = peer_under(LOCAL, Answer::Definitive(Some(APP)));
        assert_eq!(process_attributes_at(Level::Application, || peer), ProcessAttributes::from(peer));
    }

    // Spec (`id-attribute`): the `Id` of the accessor and of the attribute, one
    // decision over the level and the accessible-id read.
    #[test]
    fn the_id_follows_the_level() {
        // The level, the accessible-id read, and the `Id` the decision answers.
        type Row = (Level, fn() -> Option<String>, Option<&'static str>);
        let rows: [Row; 3] = [
            // *Application nodes carry no Id*. The application level does not
            // read the accessible-id — a Qt root would answer `QApplication` —
            // and takes no process ID, so an application without one has none
            // either.
            (Level::Application, || panic!("must not ask for the accessible-id (`QApplication`)"), None),
            // *Process attributes and Id follow the level, not the interface*:
            // below the application level the toolkit's identifier answers.
            (Level::BelowApplication, || Some("btn-ok".to_string()), Some("btn-ok")),
            // *An identifier that does not answer in time is absent*, and *An
            // empty accessible-id is no Id*: a read that answers nothing leaves
            // no `Id`, rather than an empty one.
            (Level::BelowApplication, || None, None),
        ];
        for (level, accessible_id, expected) in rows {
            assert_eq!(id_at(level, accessible_id).as_deref(), expected, "{level:?}");
        }
    }

    #[test]
    fn a_named_lookup_reads_the_process_table_only_for_the_app_attribute_it_names() {
        for kind in AppAttr::ALL {
            assert_eq!(AppAttr::named(Namespace::App, kind.name()), Some(kind));
            assert_eq!(AppAttr::named(Namespace::Control, kind.name()), None, "another namespace reads nothing");
        }
        // `@ProcessId` comes from the daemon, not from the process table.
        assert_eq!(AppAttr::named(Namespace::App, application::PROCESS_ID), None);
        assert_eq!(AppAttr::named(Namespace::Control, "IsActive"), None);
    }

    // ---- values as the bus returned them (spec `attribute-values`) ----

    /// Object attributes as `GetAttributes` returns them.
    fn pairs(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
    }

    /// An object-attribute read that must not happen, because the property
    /// read answered.
    fn unread() -> Option<Vec<(String, String)>> {
        panic!("must not read the object attributes")
    }

    #[test]
    fn the_name_is_taken_as_reported() {
        // *An AT-SPI name keeps its whitespace*
        assert_eq!(name_from(Some("  Save  as  ".to_owned())), "  Save  as  ");
        // *A whitespace-only AT-SPI name is a name*
        assert_eq!(name_from(Some("   ".to_owned())), "   ");
    }

    /// Spec `name-attribute`: *An empty Accessible.Name is no name, whatever the
    /// object attributes carry*. The object attributes are no input of the
    /// decision at all; they stay readable in `native:Accessible.Attributes`.
    #[test]
    fn an_empty_name_is_not_replaced_by_an_object_attribute() {
        // *An element without an accessible name has an empty Name*
        assert_eq!(name_from(Some(String::new())), "");
        assert_eq!(name_from(None), "", "a name that cannot be read is no name either");
    }

    /// Spec `name-attribute`: *AT-SPI object attributes stay readable*.
    #[test]
    fn a_naming_object_attribute_stays_readable() {
        let UiValue::Object(map) = attributes_object(&pairs(&[("label", "Save")])) else {
            panic!("expected UiValue::Object");
        };
        assert_eq!(map.get("label"), Some(&UiValue::from("Save")));
    }

    #[test]
    fn the_id_is_taken_as_reported() {
        // *An AT-SPI identifier keeps its whitespace*
        assert_eq!(id_from(Some(" btn-save ".to_owned()), unread).as_deref(), Some(" btn-save "));
        // *A whitespace-only AT-SPI identifier is not replaced by an object attribute*
        assert_eq!(id_from(Some("  ".to_owned()), || Some(pairs(&[("id", "btn-save")]))).as_deref(), Some("  "));
    }

    #[test]
    fn an_empty_id_falls_back_to_the_first_non_empty_attribute_unmodified() {
        // *An AT-SPI object-attribute identifier is taken unmodified*
        let attributes = || Some(pairs(&[("accessible-id", ""), ("id", " btn-save ")]));
        assert_eq!(id_from(Some(String::new()), attributes).as_deref(), Some(" btn-save "));
        // An `AccessibleId` that cannot be read falls back alike.
        assert_eq!(id_from(None, attributes).as_deref(), Some(" btn-save "));
    }

    #[test]
    fn an_empty_id_without_an_identifying_attribute_is_absent() {
        // *An empty identifier or description is absent*
        assert_eq!(id_from(Some(String::new()), || Some(pairs(&[("accessible-id", ""), ("id", "")]))), None);
        assert_eq!(id_from(None, || None), None);
    }

    #[test]
    fn the_description_is_taken_as_reported_and_absent_only_when_empty() {
        // *AT-SPI keeps the description's whitespace*
        assert_eq!(
            description_from(Some("  Closes the dialog  ".to_owned())).as_deref(),
            Some("  Closes the dialog  ")
        );
        // *A whitespace-only AT-SPI description is listed as reported*
        assert_eq!(description_from(Some("   ".to_owned())).as_deref(), Some("   "));
        // *An empty identifier or description is absent*
        assert_eq!(description_from(Some(String::new())), None);
        assert_eq!(description_from(None), None);
    }

    #[test]
    fn native_strings_are_taken_as_reported() {
        // *AT-SPI native string properties are taken as reported*
        assert_eq!(native_string(Some(" Press F1 ".to_owned())), UiValue::from(" Press F1 "));
        assert_eq!(native_string(Some("de_DE".to_owned())), UiValue::from("de_DE"));
        // *An empty AT-SPI native property is listed*: `""`, not null.
        assert_eq!(native_string(Some(String::new())), UiValue::from(""));
        // A read that failed reports nothing.
        assert_eq!(native_string(None), UiValue::Null);
    }

    #[test]
    fn the_native_description_equals_the_description() {
        // *The native AT-SPI description is the description as reported*
        let reported = || Some("Closes the dialog ".to_owned());
        assert_eq!(native_string(reported()), UiValue::from("Closes the dialog "));
        assert_eq!(description_from(reported()).as_deref(), Some("Closes the dialog "));
    }

    #[test]
    fn an_application_is_seeded_with_its_name_as_reported() {
        // *An AT-SPI application's name is taken as reported*
        assert_eq!(application_name(Some(" gedit ".to_owned())), " gedit ");
        assert_eq!(application_name(Some(String::new())), "");
        assert_eq!(application_name(None), "");
    }

    #[test]
    fn action_names_are_taken_as_reported() {
        // *AT-SPI action names are taken as reported*
        let action = || AtspiAction { name: "Click".to_owned(), description: String::new(), keybinding: String::new() };
        let names = [Some(" click ".to_owned()), Some(String::new()), None];
        let UiValue::Array(actions) = actions_value(vec![action(), action(), action()], &names) else {
            panic!("expected UiValue::Array");
        };
        let names: Vec<Option<&UiValue>> = actions
            .iter()
            .map(|action| match action {
                UiValue::Object(map) => map.get("Name"),
                other => panic!("expected UiValue::Object, got {other:?}"),
            })
            .collect();
        // An empty name is a name; a read that failed gives none.
        assert_eq!(names, [Some(&UiValue::from(" click ")), Some(&UiValue::from("")), None]);
    }

    // ---- pick_attr_value ----

    #[test]
    fn pick_attr_value_finds_first_matching_key() {
        let attrs =
            vec![("name".to_string(), "Name Value".to_string()), ("label".to_string(), "Label Value".to_string())];
        assert_eq!(pick_attr_value(&attrs, &["name", "label"]), Some("Name Value".to_string()));
    }

    #[test]
    fn pick_attr_value_case_insensitive() {
        let attrs = vec![("NAME".to_string(), "upper".to_string())];
        assert_eq!(pick_attr_value(&attrs, &["name"]), Some("upper".to_string()));
    }

    #[test]
    fn pick_attr_value_takes_the_first_non_empty_value_unmodified() {
        let attrs = pairs(&[("name", ""), ("label", " fallback ")]);
        assert_eq!(pick_attr_value(&attrs, &["name", "label"]), Some(" fallback ".to_string()));
        // Whitespace is a value.
        let attrs = pairs(&[("name", "   "), ("label", "fallback")]);
        assert_eq!(pick_attr_value(&attrs, &["name", "label"]), Some("   ".to_string()));
    }

    #[test]
    fn pick_attr_value_returns_none_when_no_match() {
        let attrs = vec![("other".to_string(), "value".to_string())];
        assert_eq!(pick_attr_value(&attrs, &["name", "label"]), None);
    }

    #[test]
    fn pick_attr_value_empty_attrs() {
        let attrs: Vec<(String, String)> = vec![];
        assert_eq!(pick_attr_value(&attrs, &["name"]), None);
    }

    // ---- map_role ----

    #[test]
    fn map_role_button() {
        let (ns, name) = map_role(Role::Button);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "Button");
    }

    #[test]
    fn map_role_application_is_a_control() {
        // The `app` namespace comes from the level alone (see `classify`).
        let (ns, name) = map_role(Role::Application);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "Application");
    }

    #[test]
    fn map_role_invalid_maps_to_unknown() {
        let (ns, name) = map_role(Role::Invalid);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "Unknown");
    }

    #[test]
    fn map_role_list_item_is_item_namespace() {
        let (ns, name) = map_role(Role::ListItem);
        assert_eq!(ns, Namespace::Item);
        assert_eq!(name, "ListItem");
    }

    #[test]
    fn map_role_menu_item_is_control_namespace() {
        let (ns, name) = map_role(Role::MenuItem);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "MenuItem");
    }

    #[test]
    fn map_role_check_menu_item_maps_to_menu_item() {
        let (ns, name) = map_role(Role::CheckMenuItem);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "MenuItem");
    }

    #[test]
    fn map_role_radio_menu_item_maps_to_menu_item() {
        let (ns, name) = map_role(Role::RadioMenuItem);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "MenuItem");
    }

    #[test]
    fn map_role_tearoff_menu_item_is_control_namespace() {
        let (ns, name) = map_role(Role::TearoffMenuItem);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "TearoffMenuItem");
    }

    #[test]
    fn map_role_page_tab_maps_to_tab_item() {
        let (ns, name) = map_role(Role::PageTab);
        assert_eq!(ns, Namespace::Item);
        assert_eq!(name, "TabItem");
    }

    #[test]
    fn map_role_page_tab_list_maps_to_tab() {
        let (ns, name) = map_role(Role::PageTabList);
        assert_eq!(ns, Namespace::Control);
        assert_eq!(name, "Tab");
    }

    #[test]
    fn map_role_tree_item_is_item_namespace() {
        let (ns, name) = map_role(Role::TreeItem);
        assert_eq!(ns, Namespace::Item);
        assert_eq!(name, "TreeItem");
    }

    // ---- classify: the application level and the reported role ----

    // Spec `atspi-application-level`. The interfaces a node reports are no
    // input, so no row can depend on the Application interface.
    #[test]
    fn the_level_decides_the_namespace_and_the_reported_role_the_role() {
        let table = [
            // *A root with the application role is app:Application*, and
            // *A registered application without the Application interface
            // stays at the application level*
            (Level::Application, Role::Application, Namespace::App, "Application"),
            // *A root with another role keeps that role*
            (Level::Application, Role::Frame, Namespace::App, "Frame"),
            // *A root whose role cannot be read stays at the application level*
            (Level::Application, Role::Invalid, Namespace::App, "Unknown"),
            // *An Avalonia window is a frame*
            (Level::BelowApplication, Role::Frame, Namespace::Control, "Frame"),
            // *An application role inside a tree is a control*
            (Level::BelowApplication, Role::Application, Namespace::Control, "Application"),
        ];
        for (level, role, namespace, name) in table {
            assert_eq!(classify(level, role), (namespace, name.to_string()), "{level:?} / {role:?}");
        }
    }

    // ---- helper value conversions ----

    /// Object attributes with a whitespace key, an empty key and an empty
    /// value, and the object they are reported as.
    fn every_kind_of_key() -> (Vec<(String, String)>, UiValue) {
        let attrs = pairs(&[("toolkit", "Qt"), (" ", "x"), ("", "no key"), ("tag", "")]);
        let object = attrs.iter().map(|(key, value)| (key.clone(), UiValue::from(value.as_str()))).collect();
        (attrs, UiValue::Object(object))
    }

    #[test]
    fn attributes_object_keeps_every_key() {
        // *AT-SPI object attributes keep every key and value*
        let (attrs, expected) = every_kind_of_key();
        assert_eq!(attributes_object(&attrs), expected);
    }

    #[test]
    fn string_map_object_keeps_every_key() {
        let (attrs, expected) = every_kind_of_key();
        let map: std::collections::HashMap<String, String> = attrs.into_iter().collect();
        assert_eq!(string_map_object(&map), expected);
    }

    #[test]
    fn interface_set_value_format() {
        let ifaces = InterfaceSet::new(Interface::Accessible);
        let value = interface_set_value(ifaces);
        match value {
            UiValue::Array(arr) => {
                assert_ne!(arr, Vec::<UiValue>::new());
            }
            other => panic!("expected UiValue::Array, got {other:?}"),
        }
    }

    #[test]
    fn state_set_value_format() {
        let mut state = StateSet::empty();
        state.insert(State::Focused);
        let value = state_set_value(state);
        match value {
            UiValue::Array(arr) => {
                assert_ne!(arr, Vec::<UiValue>::new());
            }
            other => panic!("expected UiValue::Array, got {other:?}"),
        }
    }

    // ---- AtspiError conversions ----

    #[test]
    fn atspi_error_to_provider_error() {
        use platynui_core::provider::ProviderError;
        let err = AtspiError::timeout("test");
        let pe: ProviderError = err.into();
        assert!(matches!(pe, ProviderError::CommunicationFailure { .. }));
    }

    #[test]
    fn atspi_error_to_pattern_error() {
        use platynui_core::ui::PatternError;
        let err = AtspiError::InterfaceMissing("Component");
        let pe: PatternError = err.into();
        assert!(pe.message().contains("Component"));
    }

    #[test]
    fn atspi_error_connection_becomes_init_failed() {
        use platynui_core::provider::ProviderError;
        let err = AtspiError::ConnectionFailed("refused".to_string());
        let pe: ProviderError = err.into();
        assert!(matches!(pe, ProviderError::InitializationFailed { .. }));
    }

    #[test]
    fn atspi_error_dbus_helper() {
        let err = AtspiError::dbus("proxy.name", &"some D-Bus error");
        assert!(err.to_string().contains("proxy.name"));
        assert!(err.to_string().contains("some D-Bus error"));
    }
}
