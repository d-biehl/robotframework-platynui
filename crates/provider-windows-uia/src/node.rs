//! Windows `UIAutomation` node wrapper and iterators (no provider-side caching).
//!
//! `UiaNode` reflects the current UIA state; no heavy provider‑side caches.

// COM FFI module: nearly every UIA call it makes is `unsafe` by signature.
#![allow(unsafe_code)]

use std::sync::LazyLock;
use std::sync::{Arc, Mutex, Weak};
// no name cache atomics needed

use platynui_core::platform::{JavaClassifier, WindowId, java};
use platynui_core::types::Rect;
use platynui_core::ui::attribute_names::{application, common, text_content, text_editable};
use platynui_core::ui::pattern::{
    ActivatableAction, CloseableAction, FocusableAction, MaximizableAction, MinimizableAction, MovableAction,
    PatternError, ResizableAction, ResponsiveAction, RestorableAction, UiPattern,
};
use platynui_core::ui::{
    Namespace, PatternName, RuntimeId, UiAttribute, UiNode, UiValue, fallback_activation_point, is_in_view,
    pattern_names, supported_patterns_value, visible_part,
};
use platynui_process::{ProcessAttribute, ProcessIdentity};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, WaitForInputIdle};
use windows::Win32::UI::Accessibility::{
    IUIAutomationElement, IUIAutomationTransformPattern, IUIAutomationVirtualizedItemPattern,
    IUIAutomationWindowPattern, WindowVisualState_Maximized, WindowVisualState_Minimized,
};
use windows::core::Interface;

/// Thread-safe checker for `WaitForInputIdle` using process ID
#[derive(Clone)]
struct WaitForInputIdleChecker {
    pid: i32,
}

impl WaitForInputIdleChecker {
    fn new(pid: i32) -> Self {
        Self { pid }
    }

    fn check_input_idle(&self) -> bool {
        if self.pid <= 0 {
            return false; // Invalid process ID
        }

        // Open process handle with query rights (the pid is positive, checked above)
        let Ok(process_handle) = (unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, self.pid.cast_unsigned()) })
        else {
            // Process might not be accessible or doesn't exist anymore
            return false;
        };

        // Call WaitForInputIdle with a short timeout (100ms)
        let result = unsafe { WaitForInputIdle(process_handle, 100) };
        unsafe {
            let _ = CloseHandle(process_handle);
        };

        result == WAIT_OBJECT_0.0
    }
}

unsafe impl Send for WaitForInputIdleChecker {}
unsafe impl Sync for WaitForInputIdleChecker {}

/// Turns what UIA reports for `IsKeyboardFocusable`
/// ([`crate::map::keyboard_focusable`]) into the decision to advertise the
/// `Focusable` pattern.
///
/// An explicit answer is taken at face value. When the provider supplies
/// nothing the question is open — and it is settled by whether this is a
/// window: a top-level window can be focused, so it keeps the pattern, while a
/// silent element deeper in the tree does not get the benefit of the doubt and
/// stays out of `SupportedPatterns`.
///
/// The open case is real rather than theoretical: an Electron window with
/// accessibility switched off (measured on VS Code) supplies nothing, and
/// resolving it to "not focusable" — which is what the property's documented
/// `FALSE` default would silently produce — would withdraw a working capability
/// from the whole window.
///
/// `has_window_surface` stands in for "top-level window" here. Measured, it
/// separates the observed cases exactly: the silent window has it, the silent
/// child panes (`DesktopWindowXamlSource`, a Program Manager pane) do not,
/// even though both carry a native window handle — so an `HWND` test would not
/// tell them apart. Being slightly loose is the safe direction: advertising the
/// pattern on an element that turns out not to be focusable costs a failed
/// action, withdrawing it from one that is costs the capability outright.
fn advertise_focusable(reported: Option<bool>, has_window_surface: bool) -> bool {
    reported.unwrap_or(has_window_surface)
}

pub struct UiaNode {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
    parent: Mutex<Option<Weak<dyn UiNode>>>,
    /// Strong ref to the parent, so that a node keeps its chain of ancestors
    /// for as long as it lives (the rule of [`UiNode::parent`]). Set for every
    /// node a child iterator lists, and for the ancestor chain of the live
    /// picker's `element_at_point` result (see
    /// [`UiaNode::attach_ancestor_chain`]). Top-level windows listed for the
    /// desktop leave it `None`: they reach the runtime's desktop only through
    /// the `parent` `Weak`.
    parent_keepalive: Mutex<Option<Arc<dyn UiNode>>>,
    self_weak: std::sync::OnceLock<Weak<dyn UiNode>>,
    // Minimal identity caches required by trait return types
    rid_cell: std::sync::OnceLock<RuntimeId>,
    id_scope: crate::map::UiaIdScope,
    /// The element's 0-based position among its parent's raw-view children, set by the child
    /// iterator that listed it. Only an element that UI Automation reports no runtime id for and
    /// that has no MSAA child id needs it (spec `uia-runtime-id`).
    position_hint: std::sync::OnceLock<usize>,
    // Cached: does window/transform pattern exist? Avoids repeated COM calls.
    has_window_surface: std::sync::OnceLock<bool>,
    // Cached: can this element take keyboard focus? Gates the Focusable pattern.
    is_keyboard_focusable: std::sync::OnceLock<bool>,
    // Cached: does the element bear text (Text/Value pattern)? Gates control:Text
    // and control:IsReadOnly, both of which are asked for on every enumeration.
    has_text_surface: std::sync::OnceLock<bool>,
    // Cached: is that text editable? Gates the TextEditable capability marker.
    is_text_editable: std::sync::OnceLock<bool>,
    // Cached namespace and role, control type, and automation id — avoid repeated
    // cross-process COM calls.
    kind_cell: std::sync::OnceLock<(Namespace, &'static str)>,
    ct_cell: std::sync::OnceLock<i32>,
    // The element's own native window handle, if it has one (`HWND` as an integer, so the
    // node stays `Send`).
    hwnd_cell: std::sync::OnceLock<Option<isize>>,
    id_cell: std::sync::OnceLock<Option<String>>,
    description_cell: std::sync::OnceLock<Option<String>>,
    /// Java-app classifier from the platform bundle; set only on nodes created
    /// as top-level windows (the classification is keyed on a top-level
    /// handle), so descendants never classify.
    java_classifier: Mutex<Option<Arc<dyn JavaClassifier>>>,
}
unsafe impl Send for UiaNode {}
unsafe impl Sync for UiaNode {}

impl UiaNode {
    pub fn from_elem_with_scope(
        elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
        scope: crate::map::UiaIdScope,
    ) -> Arc<Self> {
        Arc::new(Self {
            elem,
            parent: Mutex::new(None),
            parent_keepalive: Mutex::new(None),
            self_weak: std::sync::OnceLock::new(),
            rid_cell: std::sync::OnceLock::new(),
            id_scope: scope,
            position_hint: std::sync::OnceLock::new(),
            has_window_surface: std::sync::OnceLock::new(),
            is_keyboard_focusable: std::sync::OnceLock::new(),
            has_text_surface: std::sync::OnceLock::new(),
            is_text_editable: std::sync::OnceLock::new(),
            kind_cell: std::sync::OnceLock::new(),
            ct_cell: std::sync::OnceLock::new(),
            hwnd_cell: std::sync::OnceLock::new(),
            id_cell: std::sync::OnceLock::new(),
            description_cell: std::sync::OnceLock::new(),
            java_classifier: Mutex::new(None),
        })
    }
    /// Attach the platform's Java-app classifier. Called only for top-level
    /// window nodes (desktop streaming and per-application window listing).
    pub(crate) fn set_java_classifier(&self, classifier: Arc<dyn JavaClassifier>) {
        if let Ok(mut guard) = self.java_classifier.lock() {
            *guard = Some(classifier);
        }
    }
    pub fn set_parent(&self, parent: &Arc<dyn UiNode>) {
        if let Ok(mut guard) = self.parent.lock() {
            *guard = Some(Arc::downgrade(parent));
        }
    }
    /// Keeps `parent` alive for as long as this node lives, so that `parent()`,
    /// whose stored ref is only a `Weak`, stays walkable. Chained from the
    /// deepest node up, it roots the whole ancestor chain in the leaf.
    pub fn hold_parent(&self, parent: Arc<dyn UiNode>) {
        if let Ok(mut guard) = self.parent_keepalive.lock() {
            *guard = Some(parent);
        }
    }
    pub fn init_self(this: &Arc<Self>) {
        let arc: Arc<dyn UiNode> = this.clone();
        let _ = this.self_weak.set(Arc::downgrade(&arc));
    }
    fn as_ui_node(&self) -> Option<Arc<dyn UiNode>> {
        self.self_weak.get().and_then(std::sync::Weak::upgrade)
    }

    /// Builds the App-scoped ancestor chain above `leaf` — a node resolved out
    /// of tree order by the live picker's hit-test — by walking the raw-view UIA
    /// parent chain up to the desktop root, wiring and pinning each parent, then
    /// caps the top-level window with an [`ApplicationNode`]. This gives `leaf`
    /// the same walkable `parent()` chain (with matching scoped runtime ids) a
    /// top-down traversal would produce, so the Inspector's reveal-and-select can
    /// locate it under `app:Application/<pid>/…` and select it in the tree.
    ///
    /// The raw-view walker mirrors the tree's own child enumeration
    /// ([`ElementChildrenIter`]), so the ids line up level for level. Best-effort:
    /// on any COM failure the chain simply ends early (reveal then no-ops rather
    /// than mis-selecting), and the depth is bounded.
    pub(crate) fn attach_ancestor_chain(leaf: &Arc<UiaNode>, pid: i32) {
        let Ok(uia) = crate::com::uia() else { return };
        let Ok(walker) = crate::com::raw_walker() else { return };
        let Ok(root) = (unsafe { uia.GetRootElement() }) else { return };

        let scope = crate::map::UiaIdScope::App { pid };
        let mut child: Arc<UiaNode> = Arc::clone(leaf);
        let mut child_elem = leaf.elem.clone();

        for _ in 0..crate::map::MAX_ANCESTORS {
            let Ok(parent_elem) = (unsafe { walker.GetParentElement(&child_elem) }) else { break };
            // Reached the desktop root: `child` is a top-level window. Stop and
            // cap it with the application node below (the tree groups an app's
            // windows under `app:Application`, not under the raw desktop root).
            if unsafe { uia.CompareElements(&parent_elem, &root) }.is_ok_and(windows::core::BOOL::as_bool) {
                break;
            }
            let parent_node = UiaNode::from_elem_with_scope(parent_elem.clone(), scope);
            UiaNode::init_self(&parent_node);
            let parent_dyn: Arc<dyn UiNode> = parent_node.clone();
            child.set_parent(&parent_dyn);
            child.hold_parent(parent_dyn);
            child = parent_node;
            child_elem = parent_elem;
        }

        let app: Arc<dyn UiNode> = ApplicationNode::orphan(pid);
        child.set_parent(&app);
        child.hold_parent(app);
    }

    /// The node's namespace and role, decided by its control type (spec `menu-item-namespace`).
    fn kind(&self) -> (Namespace, &'static str) {
        *self.kind_cell.get_or_init(|| {
            let ct = *self.ct_cell.get_or_init(|| crate::map::get_control_type(&self.elem).unwrap_or(0));
            let selectable = crate::map::is_tree(ct) && crate::map::supports_selection_item(&self.elem, false);
            crate::map::namespace_and_role(ct, selectable)
        })
    }

    /// The element's own native window handle, if UI Automation reports one.
    fn native_window_handle(&self) -> Option<windows::Win32::Foundation::HWND> {
        let handle = *self.hwnd_cell.get_or_init(|| {
            // SAFETY: read-only property query on a valid UIA element.
            unsafe { self.elem.CurrentNativeWindowHandle() }
                .ok()
                .filter(|hwnd| !hwnd.0.is_null())
                .map(|hwnd| hwnd.0 as isize)
        });
        handle.map(|handle| windows::Win32::Foundation::HWND(handle as *mut core::ffi::c_void))
    }

    /// Whether the node lies outside its parent's bounds and inside a popup window of its
    /// process that does not contain its parent: the entries of a `WinForms` menu, listed below
    /// the item that opened the menu (design D2 of the change `element-visible-bounds`).
    fn lies_in_popup_beside_parent(&self) -> bool {
        let Some(bounds) = crate::map::get_bounding_rect(&self.elem).ok().filter(|bounds| !bounds.is_empty()) else {
            return false;
        };
        let Some(parent) = self.parent().and_then(|parent| parent.upgrade()) else {
            return false;
        };
        let parent_bounds = match parent.attribute(Namespace::Control, "Bounds").map(|attr| attr.value()) {
            Some(UiValue::Rect(parent_bounds)) if !parent_bounds.is_empty() => parent_bounds,
            _ => return false,
        };
        if crate::popups::rect_contains(parent_bounds, bounds) {
            return false;
        }
        process_id(&self.elem).is_some_and(|pid| {
            crate::popups::popup_rects(pid).into_iter().any(|popup| {
                crate::popups::rect_contains(popup, bounds) && !crate::popups::rect_contains(popup, parent_bounds)
            })
        })
    }

    /// Eagerly populate `OnceLock` caches from element cached properties.
    pub(crate) fn populate_cached_properties(&self) {
        let elem = &self.elem;
        let ct = *self.ct_cell.get_or_init(|| unsafe { elem.CachedControlType().map_or(0, |value| value.0) });
        let _ = self.kind_cell.get_or_init(|| {
            let selectable = crate::map::is_tree(ct) && crate::map::supports_selection_item(elem, true);
            crate::map::namespace_and_role(ct, selectable)
        });
        let _ = self.hwnd_cell.get_or_init(|| {
            unsafe { elem.CachedNativeWindowHandle() }.ok().filter(|hwnd| !hwnd.0.is_null()).map(|hwnd| hwnd.0 as isize)
        });
        let _ = self.id_cell.get_or_init(|| unsafe {
            match elem.CachedAutomationId() {
                Ok(bstr) => {
                    let text = bstr.to_string();
                    if text.is_empty() { None } else { Some(text) }
                }
                Err(_) => None,
            }
        });
    }

    /// Cached check: does this element support `WindowPattern` or `TransformPattern`?
    /// Avoids repeated COM cross-process calls.
    fn has_window_surface(&self) -> bool {
        *self.has_window_surface.get_or_init(|| {
            use windows::Win32::UI::Accessibility::{UIA_PATTERN_ID, UIA_TransformPatternId, UIA_WindowPatternId};
            unsafe {
                let has_window = self.elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_WindowPatternId.0)).is_ok();
                let has_transform = self.elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_TransformPatternId.0)).is_ok();
                has_window || has_transform
            }
        })
    }

    /// Cached check: may this element be advertised as `Focusable`?
    ///
    /// Gates the pattern so a static label no longer claims to be focusable,
    /// matching how AT-SPI and JAB gate on their focusable state.
    fn is_keyboard_focusable(&self) -> bool {
        *self
            .is_keyboard_focusable
            .get_or_init(|| advertise_focusable(crate::map::keyboard_focusable(&self.elem), self.has_window_surface()))
    }

    /// Cached check: does this element expose readable text content?
    ///
    /// Cached because it gates two attributes on both the enumeration and the
    /// single-lookup path, so an uncached read costs the same two cross-process
    /// property reads several times over for one node.
    fn has_text_surface(&self) -> bool {
        *self.has_text_surface.get_or_init(|| crate::map::supports_text_content(&self.elem))
    }

    /// Cached check: may this element be advertised as `TextEditable`?
    ///
    /// A capability statement rather than live state — `control:IsReadOnly`
    /// stays a per-read attribute for callers who need the current value.
    fn is_text_editable(&self) -> bool {
        *self.is_text_editable.get_or_init(|| crate::map::supports_text_editing(&self.elem))
    }

    /// JVM classification facts (java-app-classification) for this top-level
    /// window, as ready-made `native:` attributes. Empty when no classifier is
    /// attached (descendant nodes, platforms without a backend), when the
    /// element carries no native window handle, when classification fails, or
    /// when the window is simply not JVM-backed — absence of the attributes is
    /// the "not a Java app" statement.
    fn jvm_attributes(&self) -> Vec<Arc<dyn UiAttribute>> {
        let Some(classifier) = self.java_classifier.lock().ok().and_then(|guard| guard.clone()) else {
            return Vec::new();
        };
        // SAFETY: read-only property query on a valid UIA element.
        let Some(hwnd) = unsafe { self.elem.CurrentNativeWindowHandle() }.ok().filter(|hwnd| !hwnd.0.is_null()) else {
            return Vec::new();
        };
        let Some(pid) = crate::map::get_process_id(&self.elem).ok().and_then(|pid| u32::try_from(pid).ok()) else {
            return Vec::new();
        };
        let Ok(classification) = classifier.classify(WindowId::new(hwnd.0 as u64), pid) else {
            return Vec::new();
        };
        if !classification.is_jvm {
            return Vec::new();
        }
        let mut attrs: Vec<Arc<dyn UiAttribute>> =
            vec![Arc::new(NativePropAttr { name: java::IS_JVM_ATTRIBUTE.into(), value: UiValue::from(true) })];
        if let Some(toolkit) = classification.toolkit {
            attrs.push(Arc::new(NativePropAttr {
                name: java::JVM_TOOLKIT_ATTRIBUTE.into(),
                value: UiValue::from(toolkit.label()),
            }));
        }
        if let Some(reachable) = classification.native_a11y_visible {
            attrs.push(Arc::new(NativePropAttr {
                name: java::JVM_ACCESSIBILITY_REACHABLE_ATTRIBUTE.into(),
                value: UiValue::from(reachable),
            }));
        }
        if let Some(agent_present) = classification.agent_present {
            attrs.push(Arc::new(NativePropAttr {
                name: java::JVM_AGENT_PRESENT_ATTRIBUTE.into(),
                value: UiValue::from(agent_present),
            }));
        }
        attrs
    }

    /// Records where the child iterator listed this element among its parent's raw-view children.
    pub(crate) fn set_position_hint(&self, position: usize) {
        let _ = self.position_hint.set(position);
    }

    /// The id of an element that UI Automation reports no runtime id for: its parent's id followed
    /// by its MSAA child id or, without one, its position (spec `uia-runtime-id`). The child id
    /// comes first because it is what UI Automation's own identity of such an element rests on,
    /// and because a hit-tested element knows it without walking its siblings. When neither the
    /// parent's id nor a key can be formed, the element gets an id of its own, unique but not
    /// reproducible.
    fn derived_runtime_id(&self) -> String {
        let Ok(parent_id) = self.parent_runtime_id() else {
            let prefix = match self.id_scope {
                crate::map::UiaIdScope::Desktop => "uia://desktop".to_string(),
                crate::map::UiaIdScope::App { pid } => format!("uia://app/{pid}"),
            };
            return unlisted_runtime_id(&prefix);
        };
        match crate::map::SiblingKey::choose(crate::map::msaa_child_id(&self.elem), || self.raw_position()) {
            Some(key) => crate::map::derived_runtime_id(&parent_id, key),
            None => unlisted_runtime_id(&parent_id),
        }
    }

    /// The runtime id of this node's parent: of the parent node when there is one (a listed child,
    /// a hit-test result with its ancestor chain), otherwise of UI Automation's raw-view parent,
    /// walked up at most [`crate::map::MAX_ANCESTORS`] elements to one with a reported id.
    ///
    /// Only UI Automation's root has no parent, and it reports an id, so for an element that
    /// reaches here a parent that cannot be read is unresolved, not absent: treating it as absent
    /// would give two such elements with the same child id one id.
    fn parent_runtime_id(&self) -> Result<String, crate::map::UnresolvedParent> {
        if let Some(parent) = self.parent().and_then(|parent| parent.upgrade()) {
            return Ok(parent.runtime_id().as_str().to_owned());
        }
        let walker = crate::com::raw_walker().map_err(|_| crate::map::UnresolvedParent)?;
        let first_parent = unsafe { walker.GetParentElement(&self.elem) }.map_err(|_| crate::map::UnresolvedParent)?;
        let scope = self.id_scope;
        crate::map::resolve_parent_id(
            Some(first_parent),
            |elem| unsafe { walker.GetParentElement(elem) }.ok(),
            |elem| crate::map::reported_scoped_runtime_id(elem, scope),
            |elem| crate::map::SiblingKey::choose(crate::map::msaa_child_id(elem), || raw_position_of(elem)),
        )?
        .ok_or(crate::map::UnresolvedParent)
    }

    /// This element's position among its parent's raw-view children: the hint of the iterator
    /// that listed it, otherwise found with `CompareElements`.
    fn raw_position(&self) -> Option<usize> {
        match self.position_hint.get() {
            Some(position) => Some(*position),
            None => raw_position_of(&self.elem),
        }
    }

    /// Best-effort realization for virtualized items.
    /// If the element supports `VirtualizedItem` pattern, call `Realize()`.
    /// Errors are ignored to keep traversal non-panicking.
    fn try_realize(&self) {
        let unk = unsafe {
            self.elem
                .GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_VirtualizedItemPatternId.0,
                ))
                .ok()
        };
        if let Some(unk) = unk
            && let Ok(pat) = unk.cast::<IUIAutomationVirtualizedItemPattern>()
        {
            let _ = unsafe { pat.Realize() };
        }
    }
}

impl UiNode for UiaNode {
    fn namespace(&self) -> Namespace {
        self.kind().0
    }
    fn role(&self) -> &str {
        self.kind().1
    }
    /// A window of its own (spec `element-visible-area`): the element has a native window
    /// handle that is a top-level window, or it lies outside its parent inside a popup window
    /// of its process.
    fn is_own_window(&self) -> bool {
        self.native_window_handle().is_some_and(crate::popups::is_top_level) || self.lies_in_popup_beside_parent()
    }
    fn name(&self) -> String {
        crate::map::get_name(&self.elem).unwrap_or_default()
    }
    /// The id UI Automation reports, scoped to the node's view; for an element that UI Automation
    /// reports none for, an id derived from its parent's (spec `uia-runtime-id`). Formed on the
    /// first read, when the node's parent is already linked.
    fn runtime_id(&self) -> &RuntimeId {
        self.rid_cell.get_or_init(|| {
            let id = crate::map::reported_scoped_runtime_id(&self.elem, self.id_scope)
                .unwrap_or_else(|| self.derived_runtime_id());
            RuntimeId::from(id)
        })
    }
    fn id(&self) -> Option<String> {
        self.id_cell
            .get_or_init(|| unsafe {
                match self.elem.CurrentAutomationId() {
                    Ok(bstr) => {
                        let s = bstr.to_string();
                        if s.is_empty() { None } else { Some(s) }
                    }
                    Err(_) => None,
                }
            })
            .clone()
    }
    fn description(&self) -> Option<String> {
        self.description_cell.get_or_init(|| crate::map::get_description(&self.elem)).clone()
    }
    fn parent(&self) -> Option<Weak<dyn UiNode>> {
        match self.parent.lock() {
            Ok(g) => g.clone(),
            Err(_) => None,
        }
    }
    fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
        // Ensure a virtualized item is realized before enumerating its children.
        self.try_realize();
        match self.as_ui_node() {
            Some(parent_arc) => Box::new(ElementChildrenIter::new(self.elem.clone(), Some(parent_arc), self.id_scope)),
            None => Box::new(std::iter::empty::<Arc<dyn UiNode>>()),
        }
    }

    fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
        let rid_str = self.runtime_id().as_str().to_string();
        let owner = self.as_ui_node();
        let has_ws = self.has_window_surface();
        let has_text = self.has_text_surface();
        Box::new(
            AttrsIter::with_surfaces(self.elem.clone(), owner.as_ref(), rid_str, has_ws, has_text)
                .chain(self.jvm_attributes()),
        )
    }

    fn attribute(&self, namespace: Namespace, name: &str) -> Option<Arc<dyn UiAttribute>> {
        let elem = &self.elem;
        match namespace {
            Namespace::Control => match name {
                "Role" => Some(Arc::new(RoleAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                "Name" => Some(Arc::new(NameAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                "Id" => {
                    if self.id().is_some() {
                        Some(Arc::new(IdAttr { owner: self.self_weak.get().cloned() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                "Description" => {
                    if self.description().is_some() {
                        Some(Arc::new(DescriptionAttr { owner: self.self_weak.get().cloned() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                "RuntimeId" => {
                    Some(Arc::new(RuntimeIdAttr { rid: self.runtime_id().as_str().to_string() }) as Arc<dyn UiAttribute>)
                }
                "Bounds" => Some(Arc::new(BoundsAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                "VisibleBounds" => {
                    Some(Arc::new(VisibleBoundsAttr { owner: self.self_weak.get().cloned(), elem: elem.clone() })
                        as Arc<dyn UiAttribute>)
                }
                "ActivationPoint" => {
                    Some(Arc::new(ActivationPointAttr { owner: self.self_weak.get().cloned(), elem: elem.clone() })
                        as Arc<dyn UiAttribute>)
                }
                "IsEnabled" => Some(Arc::new(IsEnabledAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                "IsInView" => Some(Arc::new(IsInViewAttr { owner: self.self_weak.get().cloned(), elem: elem.clone() })
                    as Arc<dyn UiAttribute>),
                "IsVisible" => Some(Arc::new(IsVisibleAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                "IsFocused" => Some(Arc::new(IsFocusedAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                "Text" if self.has_text_surface() => {
                    Some(Arc::new(TextAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                common::TECHNOLOGY => Some(Arc::new(TechnologyAttr) as Arc<dyn UiAttribute>),
                common::SUPPORTED_PATTERNS => {
                    Some(Arc::new(SupportedPatternsAttr { owner: self.self_weak.get().cloned() })
                        as Arc<dyn UiAttribute>)
                }
                text_editable::IS_READ_ONLY if self.has_text_surface() => {
                    Some(Arc::new(IsReadOnlyAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "IsMinimized" if self.has_window_surface() => {
                    Some(Arc::new(IsMinimizedAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "IsMaximized" if self.has_window_surface() => {
                    Some(Arc::new(IsMaximizedAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "IsTopmost" if self.has_window_surface() => {
                    Some(Arc::new(IsTopmostAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "IsActive" if self.has_window_surface() => {
                    Some(Arc::new(IsActiveAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "IsModal" if self.has_window_surface() => {
                    Some(Arc::new(IsModalAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "CanMove" if self.has_window_surface() => {
                    Some(Arc::new(CanMoveAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                "CanResize" if self.has_window_surface() => {
                    Some(Arc::new(CanResizeAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                }
                _ => None,
            },
            Namespace::Native => {
                // JVM classification facts live outside the UIA property set.
                if matches!(
                    name,
                    java::IS_JVM_ATTRIBUTE
                        | java::JVM_TOOLKIT_ATTRIBUTE
                        | java::JVM_ACCESSIBILITY_REACHABLE_ATTRIBUTE
                        | java::JVM_AGENT_PRESENT_ATTRIBUTE
                ) {
                    return self.jvm_attributes().into_iter().find(|attr| attr.name() == name);
                }
                // Look up a single native property by name without collecting all of them.
                crate::map::get_native_property_by_name(elem, name)
                    .map(|(n, v)| Arc::new(NativePropAttr { name: n, value: v }) as Arc<dyn UiAttribute>)
            }
            _ => None,
        }
    }

    fn supported_patterns(&self) -> Vec<PatternName> {
        let mut out = Vec::new();
        if self.is_keyboard_focusable() {
            out.push(FocusableAction::static_pattern_name());
        }
        // Capability marker only: text entry stays keyboard-driven, so this
        // pattern deliberately has no action instance (see `pattern_by_name`).
        if self.is_text_editable() {
            out.push(PatternName::from(pattern_names::TEXT_EDITABLE));
        }
        if self.has_window_surface() {
            out.push(PatternName::from(pattern_names::ACTIVATABLE));
            out.push(PatternName::from(pattern_names::MINIMIZABLE));
            out.push(PatternName::from(pattern_names::MAXIMIZABLE));
            out.push(PatternName::from(pattern_names::RESTORABLE));
            out.push(PatternName::from(pattern_names::CLOSEABLE));
            out.push(PatternName::from(pattern_names::MOVABLE));
            out.push(PatternName::from(pattern_names::RESIZABLE));
            out.push(PatternName::from(pattern_names::RESPONSIVE));
        }
        out
    }
    // One branch per supported pattern name, each building its action closure.
    #[allow(clippy::too_many_lines)]
    fn pattern_by_name(&self, pattern: &PatternName) -> Option<Arc<dyn UiPattern>> {
        use windows::Win32::UI::Accessibility::{
            IUIAutomationTransformPattern, IUIAutomationVirtualizedItemPattern, IUIAutomationWindowPattern,
            UIA_PATTERN_ID, UIA_TransformPatternId, UIA_WindowPatternId, WindowVisualState,
            WindowVisualState_Maximized, WindowVisualState_Minimized, WindowVisualState_Normal,
        };
        use windows::core::Interface;
        let pid = pattern.as_str();
        if pid == FocusableAction::static_pattern_name().as_str() && self.is_keyboard_focusable() {
            #[derive(Clone)]
            struct ElemSend {
                elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
            }
            unsafe impl Send for ElemSend {}
            unsafe impl Sync for ElemSend {}
            impl ElemSend {
                unsafe fn set_focus(&self) -> Result<(), crate::error::UiaError> {
                    crate::error::uia_api("IUIAutomationElement::SetFocus", unsafe { self.elem.SetFocus() })
                }
            }
            let es = ElemSend { elem: self.elem.clone() };
            let action = FocusableAction::new(move || unsafe {
                // If the element is virtualized, try to realize before focusing.
                if let Ok(unk) = es.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_VirtualizedItemPatternId.0,
                )) && let Ok(vpat) = unk.cast::<IUIAutomationVirtualizedItemPattern>()
                {
                    let _ = vpat.Realize();
                }
                es.set_focus().map_err(|e| PatternError::new(e.to_string()))
            });
            return Some(Arc::new(action) as Arc<dyn UiPattern>);
        }
        if pid == pattern_names::ACTIVATABLE
            || pid == pattern_names::MINIMIZABLE
            || pid == pattern_names::MAXIMIZABLE
            || pid == pattern_names::RESTORABLE
            || pid == pattern_names::CLOSEABLE
            || pid == pattern_names::MOVABLE
            || pid == pattern_names::RESIZABLE
            || pid == pattern_names::RESPONSIVE
        {
            #[derive(Clone)]
            struct ElemSend {
                elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
                /// The node the patterns belong to, only to describe it in
                /// diagnostics; weak, so a pattern never keeps its node alive.
                owner: Option<Weak<dyn UiNode>>,
            }
            unsafe impl Send for ElemSend {}
            unsafe impl Sync for ElemSend {}
            impl ElemSend {
                unsafe fn set_focus(&self) -> Result<(), crate::error::UiaError> {
                    crate::error::uia_api("IUIAutomationElement::SetFocus", unsafe { self.elem.SetFocus() })
                }
                /// The owning window in the description form of diagnostics. Asks
                /// the application for name and id, so it is only built inside a
                /// record's arguments, which are evaluated when the record is on.
                fn window_description(&self) -> String {
                    self.owner
                        .as_ref()
                        .and_then(Weak::upgrade)
                        .map_or_else(|| "unknown".to_owned(), |node| platynui_core::ui::describe(&*node))
                }
                /// Activate the window and wait (bounded) until it is actually the
                /// foreground window. `SetFocus`/foreground changes are asynchronous
                /// on Windows, so without this a caller reading the active state
                /// immediately afterwards could observe the pre-activation state.
                ///
                /// A minimized window is brought back first with `SW_RESTORE`, which
                /// returns it to the state it was minimized from (maximized stays
                /// maximized). `SetWindowVisualState(Normal)` would un-maximize it.
                ///
                /// A window that is not the foreground window when the wait ends is
                /// recorded at debug and not reported as a failure: Windows may
                /// refuse a foreground change (focus-stealing prevention), and an
                /// automatic activation before an action proceeds either way.
                unsafe fn activate(&self) -> Result<(), crate::error::UiaError> {
                    use windows::Win32::UI::WindowsAndMessaging::{
                        GetForegroundWindow, IsIconic, SW_RESTORE, ShowWindow,
                    };
                    const FOREGROUND_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1000);
                    let hwnd = unsafe { self.elem.CurrentNativeWindowHandle() }.ok().filter(|hwnd| !hwnd.0.is_null());
                    let minimized = hwnd.is_some_and(|hwnd| unsafe { IsIconic(hwnd) }.as_bool());
                    tracing::debug!(window = %self.window_description(), minimized, "activating window");
                    if let Some(hwnd) = hwnd
                        && minimized
                    {
                        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
                    }
                    unsafe { self.set_focus()? };
                    if let Some(hwnd) = hwnd {
                        let deadline = std::time::Instant::now() + FOREGROUND_TIMEOUT;
                        let mut in_foreground = false;
                        while std::time::Instant::now() < deadline {
                            if unsafe { GetForegroundWindow() }.0 == hwnd.0 {
                                in_foreground = true;
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(20));
                        }
                        if !in_foreground {
                            tracing::debug!(
                                window = %self.window_description(),
                                timeout_ms = u64::try_from(FOREGROUND_TIMEOUT.as_millis()).unwrap_or(u64::MAX),
                                "window did not become the foreground window after activation"
                            );
                        }
                    }
                    Ok(())
                }
                unsafe fn window_set_state(&self, state: WindowVisualState) -> Result<(), crate::error::UiaError> {
                    let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Window)", unsafe {
                        self.elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_WindowPatternId.0))
                    })?;
                    let pat: IUIAutomationWindowPattern =
                        crate::error::uia_api("IUnknown::cast(WindowPattern)", unk.cast())?;
                    crate::error::uia_api("IUIAutomationWindowPattern::SetWindowVisualState", unsafe {
                        pat.SetWindowVisualState(state)
                    })
                }
                unsafe fn window_close(&self) -> Result<(), crate::error::UiaError> {
                    let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Window)", unsafe {
                        self.elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_WindowPatternId.0))
                    })?;
                    let pat: IUIAutomationWindowPattern =
                        crate::error::uia_api("IUnknown::cast(WindowPattern)", unk.cast())?;
                    crate::error::uia_api("IUIAutomationWindowPattern::Close", unsafe { pat.Close() })
                }
                unsafe fn transform_move(&self, x: f64, y: f64) -> Result<(), crate::error::UiaError> {
                    let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Transform)", unsafe {
                        self.elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_TransformPatternId.0))
                    })?;
                    let pat: IUIAutomationTransformPattern =
                        crate::error::uia_api("IUnknown::cast(TransformPattern)", unk.cast())?;
                    crate::error::uia_api("IUIAutomationTransformPattern::Move", unsafe { pat.Move(x, y) })
                }
                unsafe fn transform_resize(&self, w: f64, h: f64) -> Result<(), crate::error::UiaError> {
                    let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Transform)", unsafe {
                        self.elem.GetCurrentPattern(UIA_PATTERN_ID(UIA_TransformPatternId.0))
                    })?;
                    let pat: IUIAutomationTransformPattern =
                        crate::error::uia_api("IUnknown::cast(TransformPattern)", unk.cast())?;
                    crate::error::uia_api("IUIAutomationTransformPattern::Resize", unsafe { pat.Resize(w, h) })
                }
            }
            let es = ElemSend { elem: self.elem.clone(), owner: self.self_weak.get().cloned() };

            if pid == pattern_names::ACTIVATABLE {
                let e = es.clone();
                let action = ActivatableAction::new(move || unsafe {
                    e.activate().map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::MINIMIZABLE {
                let e = es.clone();
                let action = MinimizableAction::new(move || unsafe {
                    e.window_set_state(WindowVisualState_Minimized).map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::MAXIMIZABLE {
                let e = es.clone();
                let action = MaximizableAction::new(move || unsafe {
                    e.window_set_state(WindowVisualState_Maximized).map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::RESTORABLE {
                let e = es.clone();
                let action = RestorableAction::new(move || unsafe {
                    e.window_set_state(WindowVisualState_Normal).map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::CLOSEABLE {
                let e = es.clone();
                let action = CloseableAction::new(move || unsafe {
                    e.window_close().map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::MOVABLE {
                let e = es.clone();
                let action = MovableAction::new(move |p| unsafe {
                    e.transform_move(p.x(), p.y()).map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::RESIZABLE {
                let e = es.clone();
                let action = ResizableAction::new(move |s| unsafe {
                    e.transform_resize(s.width(), s.height()).map_err(|err| PatternError::new(err.to_string()))
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
            if pid == pattern_names::RESPONSIVE {
                // Get process ID for WaitForInputIdle checking
                let proc_pid = crate::map::get_process_id(&self.elem).unwrap_or(-1);
                let input_checker = WaitForInputIdleChecker::new(proc_pid);
                let action = ResponsiveAction::new(move || -> Result<Option<bool>, PatternError> {
                    if !input_checker.check_input_idle() {
                        return Ok(Some(false));
                    }
                    Ok(None)
                });
                return Some(Arc::new(action) as Arc<dyn UiPattern>);
            }
        }
        None
    }

    fn invalidate(&self) {}

    fn is_valid(&self) -> bool {
        // Try a very cheap property read that should succeed for live elements.
        // If the element is stale (e.g., UIA_E_ELEMENTNOTAVAILABLE), windows::core::Result will be Err.
        unsafe {
            // CurrentControlType is a minimal call and doesn't alter state.
            self.elem.CurrentProcessId().is_ok()
        }
    }
}

pub(crate) struct ElementChildrenIter {
    walker: Option<windows::Win32::UI::Accessibility::IUIAutomationTreeWalker>,
    cache_req: Option<windows::Win32::UI::Accessibility::IUIAutomationCacheRequest>,
    parent_elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
    current: Option<windows::Win32::UI::Accessibility::IUIAutomationElement>,
    first: bool,
    /// The raw-view position of the next element, counting the own-process ones that are skipped,
    /// so that it matches what [`UiaNode::raw_position`] finds for a hit-tested element.
    raw_position: usize,
    parent: Option<Arc<dyn UiNode>>,
    scope: crate::map::UiaIdScope,
}
impl ElementChildrenIter {
    pub fn new(
        parent_elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
        parent_node: Option<Arc<dyn UiNode>>,
        scope: crate::map::UiaIdScope,
    ) -> Self {
        let walker = crate::com::raw_walker().ok();
        let cache_req = crate::com::traversal_cache_request().ok();
        Self { walker, cache_req, parent_elem, current: None, first: true, raw_position: 0, parent: parent_node, scope }
    }

    fn next_internal(&mut self) -> Option<IUIAutomationElement> {
        let Some(walker) = &self.walker else { return None };
        if self.first {
            self.first = false;
            self.current = if let Some(ref req) = self.cache_req {
                unsafe { walker.GetFirstChildElementBuildCache(&self.parent_elem, req).ok() }
            } else {
                unsafe { walker.GetFirstChildElement(&self.parent_elem).ok() }
            };
            self.current.as_ref()?;
        } else {
            let cur = self.current.as_ref()?.clone();
            self.current = if let Some(ref req) = self.cache_req {
                unsafe { walker.GetNextSiblingElementBuildCache(&cur, req).ok() }
            } else {
                unsafe { walker.GetNextSiblingElement(&cur).ok() }
            };
        }
        let elem = self.current.as_ref()?.clone();
        // Note: virtualized-item realization is deferred to UiaNode::children()
        // which calls try_realize() only when the child's own children are requested.
        Some(elem)
    }
}

unsafe impl Send for ElementChildrenIter {}
impl Iterator for ElementChildrenIter {
    type Item = Arc<dyn UiNode>;
    fn next(&mut self) -> Option<Self::Item> {
        let has_cache = self.cache_req.is_some();
        loop {
            let elem = self.next_internal()?;
            let position = self.raw_position;
            self.raw_position += 1;
            // Use cached ProcessId when available to avoid an extra COM call.
            let pid = if has_cache {
                unsafe { elem.CachedProcessId().unwrap_or(-1) }
            } else {
                crate::map::get_process_id(&elem).unwrap_or(-1)
            };
            if pid == *SELF_PID {
                // Skip elements from the same process to avoid infinite loops.
                continue;
            }

            let node = UiaNode::from_elem_with_scope(elem, self.scope);
            node.set_position_hint(position);
            if has_cache {
                node.populate_cached_properties();
            }
            if let Some(ref parent) = self.parent {
                node.set_parent(parent);
                node.hold_parent(Arc::clone(parent));
            }
            UiaNode::init_self(&node);
            return Some(node as Arc<dyn UiNode>);
        }
    }
}

// Cache current process id once for the entire module; process id is stable for the process lifetime.
static SELF_PID: LazyLock<i32> = LazyLock::new(|| std::process::id().cast_signed());

/// Numbers the elements that have neither a reported runtime id, nor an MSAA child id, nor a place
/// among their parent's children, so that no two of them share an id.
static UNLISTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// An id of its own for an element whose id cannot be derived: `<parent id>/unlisted:<n>`, numbered
/// within the process. Unique, so no two such elements share an id, but not reproducible.
fn unlisted_runtime_id(parent_id: &str) -> String {
    format!("{parent_id}/unlisted:{}", UNLISTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// The position of `elem` among its raw-view parent's children, found with `CompareElements`,
/// which tells apart elements that UI Automation gives no runtime id.
fn raw_position_of(elem: &IUIAutomationElement) -> Option<usize> {
    /// How many siblings the search reads at most, so that a walker that cycles cannot hold it.
    const MAX_SIBLINGS: usize = 10_000;
    let uia = crate::com::uia().ok()?;
    let walker = crate::com::raw_walker().ok()?;
    let parent = unsafe { walker.GetParentElement(elem) }.ok()?;
    let mut sibling = unsafe { walker.GetFirstChildElement(&parent) }.ok();
    for position in 0..MAX_SIBLINGS {
        let current = sibling?;
        if unsafe { uia.CompareElements(&current, elem) }.is_ok_and(windows::core::BOOL::as_bool) {
            return Some(position);
        }
        sibling = unsafe { walker.GetNextSiblingElement(&current) }.ok();
    }
    None
}

struct RoleAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for RoleAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "Role"
    }
    fn value(&self) -> UiValue {
        UiValue::from(crate::map::control_type_to_role(crate::map::get_control_type(&self.elem).unwrap_or(0)))
    }
}
unsafe impl Send for RoleAttr {}
unsafe impl Sync for RoleAttr {}

struct NameAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for NameAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "Name"
    }
    fn value(&self) -> UiValue {
        UiValue::from(crate::map::get_name(&self.elem).unwrap_or_default())
    }
}
unsafe impl Send for NameAttr {}
unsafe impl Sync for NameAttr {}

struct RuntimeIdAttr {
    rid: String,
}
impl UiAttribute for RuntimeIdAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "RuntimeId"
    }
    fn value(&self) -> UiValue {
        UiValue::from(self.rid.clone())
    }
}
unsafe impl Send for RuntimeIdAttr {}
unsafe impl Sync for RuntimeIdAttr {}

struct BoundsAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for BoundsAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "Bounds"
    }
    fn value(&self) -> UiValue {
        UiValue::from(crate::map::get_bounding_rect(&self.elem).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0)))
    }
}
unsafe impl Send for BoundsAttr {}
unsafe impl Sync for BoundsAttr {}

struct IsEnabledAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsEnabledAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsEnabled"
    }
    fn value(&self) -> UiValue {
        UiValue::from(crate::map::get_is_enabled(&self.elem).unwrap_or(false))
    }
}
unsafe impl Send for IsEnabledAttr {}
unsafe impl Sync for IsEnabledAttr {}

struct VisibleBoundsAttr {
    owner: Option<Weak<dyn UiNode>>,
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for VisibleBoundsAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "VisibleBounds"
    }
    /// The part of the bounds that can be seen, from the shared computation over the ancestors
    /// (spec `element-visible-area`).
    fn value(&self) -> UiValue {
        let bounds = crate::map::get_bounding_rect(&self.elem).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        UiValue::from(visible_bounds_of(self.owner.as_ref(), bounds))
    }
}
unsafe impl Send for VisibleBoundsAttr {}
unsafe impl Sync for VisibleBoundsAttr {}

/// `bounds` clipped to the area the ancestors of `owner` leave visible; `bounds` itself when the
/// node is gone.
fn visible_bounds_of(owner: Option<&Weak<dyn UiNode>>, bounds: Rect) -> Rect {
    owner.and_then(Weak::upgrade).map_or(bounds, |node| visible_part(node.as_ref(), bounds))
}

/// The id of the element's process, if UI Automation reports one.
fn process_id(elem: &windows::Win32::UI::Accessibility::IUIAutomationElement) -> Option<u32> {
    crate::map::get_process_id(elem).ok().and_then(|pid| u32::try_from(pid).ok())
}

struct IsInViewAttr {
    owner: Option<Weak<dyn UiNode>>,
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsInViewAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsInView"
    }
    /// Visible and something of it can be seen (spec `element-visible-area`); UI Automation's
    /// `IsOffscreen` only when the node is gone.
    fn value(&self) -> UiValue {
        let in_view = match self.owner.as_ref().and_then(Weak::upgrade) {
            Some(node) => is_in_view(node.as_ref()).unwrap_or(false),
            None => !crate::map::get_is_offscreen(&self.elem).unwrap_or(false),
        };
        UiValue::from(in_view)
    }
}
unsafe impl Send for IsInViewAttr {}
unsafe impl Sync for IsInViewAttr {}

struct ActivationPointAttr {
    owner: Option<Weak<dyn UiNode>>,
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for ActivationPointAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "ActivationPoint"
    }
    /// UI Automation's clickable point; when it has none, the centre of the visible part
    /// (spec `element-visible-area`).
    fn value(&self) -> UiValue {
        let point = crate::map::get_clickable_point(&self.elem).ok().unwrap_or_else(|| {
            let bounds = crate::map::get_bounding_rect(&self.elem).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
            fallback_activation_point(bounds, visible_bounds_of(self.owner.as_ref(), bounds))
        });
        UiValue::from(point)
    }
}
unsafe impl Send for ActivationPointAttr {}
unsafe impl Sync for ActivationPointAttr {}

struct IsVisibleAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsVisibleAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsVisible"
    }
    /// Not offscreen, whatever the rectangle: a container without geometry, such as an egui
    /// panel through AccessKit, reports an empty one and is still shown. A node UI Automation
    /// reports as offscreen counts as visible when it lies entirely inside a popup window of its
    /// process: `WinForms` reports most entries of an open menu as offscreen (spec
    /// `element-visible-area`).
    fn value(&self) -> UiValue {
        if !crate::map::get_is_offscreen(&self.elem).unwrap_or(false) {
            return UiValue::from(true);
        }
        let bounds = crate::map::get_bounding_rect(&self.elem).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        let in_popup = !bounds.is_empty()
            && process_id(&self.elem).is_some_and(|pid| {
                crate::popups::popup_rects(pid).into_iter().any(|popup| crate::popups::rect_contains(popup, bounds))
            });
        UiValue::from(in_popup)
    }
}
unsafe impl Send for IsVisibleAttr {}
unsafe impl Sync for IsVisibleAttr {}

/// Iterator index at which the fixed standard attributes end and the dynamic
/// `native:` property stream begins. Adding a standard attribute means bumping
/// this — the streaming logic below keys the exhaustion checks on it.
const NATIVE_ATTR_IDX: u8 = 23;

struct AttrsIter {
    idx: u8,
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
    has_window_surface: bool,
    has_text_surface: bool,
    native_cache: Option<Vec<Arc<dyn UiAttribute>>>,
    native_pos: usize,
    rid_str: String,
    owner: Option<Weak<dyn UiNode>>,
}
impl AttrsIter {
    /// Both surface flags are resolved by the owning node, which caches them —
    /// they gate several entries each, so re-probing them here would repeat
    /// cross-process reads the node has already paid for.
    fn with_surfaces(
        elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
        owner: Option<&Arc<dyn UiNode>>,
        rid_str: String,
        has_window_surface: bool,
        has_text_surface: bool,
    ) -> Self {
        let owner_weak = owner.map(Arc::downgrade);
        Self {
            idx: 0,
            elem,
            has_window_surface,
            has_text_surface,
            native_cache: None,
            native_pos: 0,
            rid_str,
            owner: owner_weak,
        }
    }
}
impl Iterator for AttrsIter {
    type Item = Arc<dyn UiAttribute>;
    // One dispatch arm per standard attribute index, then the native stream.
    #[allow(clippy::too_many_lines)]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let elem = self.elem.clone();
            let item = match self.idx {
                0 => Some(Arc::new(RoleAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                1 => Some(Arc::new(NameAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                2 => {
                    // Only expose Id attribute when node.id() is present
                    let present = self.owner.as_ref().and_then(std::sync::Weak::upgrade).and_then(|n| n.id()).is_some();
                    if present {
                        Some(Arc::new(IdAttr { owner: self.owner.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                3 => {
                    // Only expose Description when node.description() is present
                    // (D2: non-empty `FullDescription`).
                    let present =
                        self.owner.as_ref().and_then(std::sync::Weak::upgrade).and_then(|n| n.description()).is_some();
                    if present {
                        Some(Arc::new(DescriptionAttr { owner: self.owner.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                4 => Some(Arc::new(RuntimeIdAttr { rid: self.rid_str.clone() }) as Arc<dyn UiAttribute>),
                5 => Some(Arc::new(BoundsAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                6 => Some(Arc::new(ActivationPointAttr { owner: self.owner.clone(), elem: elem.clone() })
                    as Arc<dyn UiAttribute>),
                7 => Some(Arc::new(IsEnabledAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                8 => {
                    Some(Arc::new(IsInViewAttr { owner: self.owner.clone(), elem: elem.clone() })
                        as Arc<dyn UiAttribute>)
                }
                9 => Some(Arc::new(IsVisibleAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                10 => Some(Arc::new(IsFocusedAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>),
                11 => {
                    if self.has_window_surface {
                        Some(Arc::new(IsMinimizedAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                12 => {
                    if self.has_window_surface {
                        Some(Arc::new(IsMaximizedAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                13 => {
                    if self.has_window_surface {
                        Some(Arc::new(IsTopmostAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                14 => {
                    if self.has_window_surface {
                        Some(Arc::new(CanMoveAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                15 => {
                    if self.has_window_surface {
                        Some(Arc::new(CanResizeAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                16 => {
                    if self.has_window_surface {
                        Some(Arc::new(IsActiveAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                17 => {
                    if self.has_window_surface {
                        Some(Arc::new(IsModalAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                18 => {
                    // Canonical read-only `control:Text` (TextContent), gated on
                    // the element supporting a UIA Text/Value pattern. Absent
                    // otherwise — never sourced from the accessible name.
                    if self.has_text_surface {
                        Some(Arc::new(TextAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                19 => Some(Arc::new(TechnologyAttr) as Arc<dyn UiAttribute>),
                20 => Some(Arc::new(SupportedPatternsAttr { owner: self.owner.clone() }) as Arc<dyn UiAttribute>),
                21 => {
                    // Editability metadata, gated on the same text surface as
                    // `control:Text` — absent (not `true`) on elements that bear
                    // no text at all.
                    if self.has_text_surface {
                        Some(Arc::new(IsReadOnlyAttr { elem: elem.clone() }) as Arc<dyn UiAttribute>)
                    } else {
                        None
                    }
                }
                22 => Some(Arc::new(VisibleBoundsAttr { owner: self.owner.clone(), elem: elem.clone() })
                    as Arc<dyn UiAttribute>),
                // Native property attributes (dynamic): build once, then stream
                NATIVE_ATTR_IDX => {
                    if self.native_cache.is_none() {
                        let pairs = crate::map::collect_native_properties(&elem);
                        let attrs: Vec<Arc<dyn UiAttribute>> = pairs
                            .into_iter()
                            .map(|(name, value)| Arc::new(NativePropAttr { name, value }) as Arc<dyn UiAttribute>)
                            .collect();
                        self.native_cache = Some(attrs);
                        self.native_pos = 0;
                    }
                    match self.native_cache.as_ref().and_then(|v| v.get(self.native_pos)).cloned() {
                        Some(attr) => {
                            self.native_pos += 1;
                            Some(attr)
                        }
                        None => None,
                    }
                }
                _ => None,
            };
            self.idx = self.idx.saturating_add(1);
            if let Some(attr) = item {
                return Some(attr);
            }
            if self.idx > NATIVE_ATTR_IDX && self.native_cache.is_some() {
                // Continue streaming native cache until exhausted
                if let Some(list) = self.native_cache.as_ref()
                    && self.native_pos < list.len()
                {
                    // compensate index bump and yield next from cache
                    self.idx -= 1;
                    let attr = list[self.native_pos].clone();
                    self.native_pos += 1;
                    return Some(attr);
                }
            }
            if self.idx > NATIVE_ATTR_IDX && self.native_cache.is_none() {
                // No native props at all
                return None;
            }
            if self.idx > NATIVE_ATTR_IDX && self.native_cache.as_ref().is_some_and(|v| self.native_pos >= v.len()) {
                return None;
            }
        }
    }
}
unsafe impl Send for AttrsIter {}

struct IsFocusedAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsFocusedAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsFocused"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let v = crate::error::uia_api("IUIAutomationElement::CurrentHasKeyboardFocus", unsafe {
                self.elem.CurrentHasKeyboardFocus()
            })?;
            Ok(v.as_bool())
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for IsFocusedAttr {}
unsafe impl Sync for IsFocusedAttr {}

/// Canonical read-only `control:Text` (TextContent): the element's current
/// textual content, from the UIA `TextPattern` document text (preferred) or
/// the `ValuePattern` value (fallback). Never the accessible name. Preserves
/// an empty string; only yields `Null` when both pattern reads fail.
struct TextAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for TextAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        text_content::TEXT
    }
    fn value(&self) -> UiValue {
        crate::map::get_text_content(&self.elem).map_or(UiValue::Null, UiValue::from)
    }
}
unsafe impl Send for TextAttr {}
unsafe impl Sync for TextAttr {}

/// `control:IsReadOnly` for text-bearing elements, paired with the
/// `TextEditable` capability marker. Read per access like the other UIA
/// attributes, since a control can flip between read-only and editable.
struct IsReadOnlyAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsReadOnlyAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        text_editable::IS_READ_ONLY
    }
    fn value(&self) -> UiValue {
        UiValue::from(crate::map::is_text_read_only(&self.elem))
    }
}
unsafe impl Send for IsReadOnlyAttr {}
unsafe impl Sync for IsReadOnlyAttr {}

/// `control:Technology` — the technology that surfaced this node, matching the
/// provider's registered [`crate::provider::TECHNOLOGY`] id.
struct TechnologyAttr;
impl UiAttribute for TechnologyAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        common::TECHNOLOGY
    }
    fn value(&self) -> UiValue {
        UiValue::from(crate::provider::TECHNOLOGY.as_str())
    }
}

/// `control:SupportedPatterns`, read back through the owner's
/// `supported_patterns()` at value time rather than snapshotted.
///
/// This is what keeps the attribute and the pattern advertisement from
/// drifting: the gating (keyboard focusability, window surface, editability)
/// lives in exactly one place. Yields an empty list once the owner is gone.
struct SupportedPatternsAttr {
    owner: Option<Weak<dyn UiNode>>,
}
impl UiAttribute for SupportedPatternsAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        common::SUPPORTED_PATTERNS
    }
    fn value(&self) -> UiValue {
        let patterns = self
            .owner
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .map(|node| node.supported_patterns())
            .unwrap_or_default();
        supported_patterns_value(&patterns)
    }
}
unsafe impl Send for SupportedPatternsAttr {}
unsafe impl Sync for SupportedPatternsAttr {}

struct NativePropAttr {
    name: String,
    value: UiValue,
}
impl UiAttribute for NativePropAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Native
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn value(&self) -> UiValue {
        self.value.clone()
    }
}

// ---------------------------------------------------------------------------
// Application attribute types and iterator (module-level, lazy values)

struct AppRoleAttr;
impl UiAttribute for AppRoleAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        platynui_core::ui::attribute_names::common::ROLE
    }
    fn value(&self) -> UiValue {
        UiValue::from("Application")
    }
}

/// `control:Name` for Application nodes: the node's cached name, which is its
/// process name (design D9 of `application-process-attributes`). Windows UIA
/// has no separate display name for applications.
struct AppNameAttr {
    owner: Option<Weak<dyn UiNode>>,
}
impl UiAttribute for AppNameAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        platynui_core::ui::attribute_names::common::NAME
    }
    fn value(&self) -> UiValue {
        UiValue::from(self.owner.as_ref().and_then(Weak::upgrade).map(|node| node.name()).unwrap_or_default())
    }
}
unsafe impl Send for AppNameAttr {}
unsafe impl Sync for AppNameAttr {}

struct AppRuntimeIdAttr {
    rid: String,
}
impl UiAttribute for AppRuntimeIdAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        platynui_core::ui::attribute_names::common::RUNTIME_ID
    }
    fn value(&self) -> UiValue {
        UiValue::from(self.rid.clone())
    }
}

struct AppProcessIdAttr {
    pid: i32,
}
impl UiAttribute for AppProcessIdAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        platynui_core::ui::attribute_names::application::PROCESS_ID
    }
    fn value(&self) -> UiValue {
        UiValue::from(i64::from(self.pid))
    }
}

/// One `app` process attribute, as the reader returned it for the node's
/// recorded process.
struct AppProcessAttr {
    name: &'static str,
    value: UiValue,
}
impl UiAttribute for AppProcessAttr {
    fn namespace(&self) -> Namespace {
        Namespace::App
    }
    fn name(&self) -> &str {
        self.name
    }
    fn value(&self) -> UiValue {
        self.value.clone()
    }
}

/// The `app` name of a process attribute.
const fn process_attribute_name(attribute: ProcessAttribute) -> &'static str {
    match attribute {
        ProcessAttribute::ProcessName => application::PROCESS_NAME,
        ProcessAttribute::ExecutablePath => application::EXECUTABLE_PATH,
        ProcessAttribute::CommandLine => application::COMMAND_LINE,
        ProcessAttribute::UserName => application::USER_NAME,
        ProcessAttribute::StartTime => application::START_TIME,
        ProcessAttribute::Architecture => application::ARCHITECTURE,
    }
}

/// The process attribute an `app` name stands for.
fn process_attribute(name: &str) -> Option<ProcessAttribute> {
    ProcessAttribute::ALL.into_iter().find(|attribute| process_attribute_name(*attribute) == name)
}

/// An application node's attributes, listed with one process open at most.
///
/// The process attributes are read once, through the node's recorded identity,
/// when the listing reaches the first `app` attribute. The same read seeds the
/// node's name, so the two cannot disagree. Only the process attributes that
/// were read are listed. An application node lists no `Id` (spec
/// `id-attribute`): its `ProcessId` identifies it.
struct AppAttrsIter {
    pid: i32,
    process: Option<ProcessIdentity>,
    /// The node's name cell, shared with it.
    name: Arc<std::sync::OnceLock<String>>,
    rid: String,
    idx: u8,
    owner: Option<Weak<dyn UiNode>>,
    process_values: Option<std::vec::IntoIter<(ProcessAttribute, String)>>,
}
impl AppAttrsIter {
    fn new(
        pid: i32,
        process: Option<ProcessIdentity>,
        name: Arc<std::sync::OnceLock<String>>,
        rid: &str,
        owner: Option<&Arc<dyn UiNode>>,
    ) -> Self {
        Self { pid, process, name, rid: rid.to_owned(), idx: 0, owner: owner.map(Arc::downgrade), process_values: None }
    }

    /// Reads the process attributes, on the first call only, and seeds the
    /// node's name from the process name when it has none yet.
    fn read_process(&mut self) -> &mut std::vec::IntoIter<(ProcessAttribute, String)> {
        let (process, name) = (&self.process, &self.name);
        self.process_values.get_or_insert_with(|| {
            let read = process.as_ref().map(ProcessIdentity::read_all).unwrap_or_default();
            let _ = name.set(read.get(ProcessAttribute::ProcessName).unwrap_or_default().to_owned());
            read.iter().map(|(attribute, value)| (attribute, value.to_owned())).collect::<Vec<_>>().into_iter()
        })
    }
}
impl Iterator for AppAttrsIter {
    type Item = Arc<dyn UiAttribute>;
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let item = match self.idx {
                0 => Some(Arc::new(AppRoleAttr) as Arc<dyn UiAttribute>),
                1 => Some(Arc::new(AppNameAttr { owner: self.owner.clone() }) as Arc<dyn UiAttribute>),
                2 => Some(Arc::new(AppRuntimeIdAttr { rid: self.rid.clone() }) as Arc<dyn UiAttribute>),
                // A process ID of 0 identifies nothing.
                3 => (self.pid > 0).then(|| Arc::new(AppProcessIdAttr { pid: self.pid }) as Arc<dyn UiAttribute>),
                4 => {
                    // Stays at this index until the process attributes run out.
                    if let Some((attribute, value)) = self.read_process().next() {
                        return Some(Arc::new(AppProcessAttr {
                            name: process_attribute_name(attribute),
                            value: UiValue::from(value),
                        }));
                    }
                    None
                }
                // Common attributes, in `Control` like the element nodes: an
                // application node is addressable by the same filters.
                5 => Some(Arc::new(TechnologyAttr) as Arc<dyn UiAttribute>),
                6 => Some(Arc::new(SupportedPatternsAttr { owner: self.owner.clone() }) as Arc<dyn UiAttribute>),
                _ => return None,
            };
            self.idx = self.idx.saturating_add(1);
            if item.is_some() {
                return item;
            }
        }
    }
}
unsafe impl Send for AppAttrsIter {}

struct IsMinimizedAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsMinimizedAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsMinimized"
    }
    fn value(&self) -> UiValue {
        // Default false on errors/missing pattern
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Window)", unsafe {
                self.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_WindowPatternId.0,
                ))
            })?;
            let pat: IUIAutomationWindowPattern = crate::error::uia_api("IUnknown::cast(WindowPattern)", unk.cast())?;
            let state = crate::error::uia_api("IUIAutomationWindowPattern::CurrentWindowVisualState", unsafe {
                pat.CurrentWindowVisualState()
            })?;
            Ok(state == WindowVisualState_Minimized)
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for IsMinimizedAttr {}
unsafe impl Sync for IsMinimizedAttr {}

struct IsMaximizedAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsMaximizedAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsMaximized"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Window)", unsafe {
                self.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_WindowPatternId.0,
                ))
            })?;
            let pat: IUIAutomationWindowPattern = crate::error::uia_api("IUnknown::cast(WindowPattern)", unk.cast())?;
            let state = crate::error::uia_api("IUIAutomationWindowPattern::CurrentWindowVisualState", unsafe {
                pat.CurrentWindowVisualState()
            })?;
            Ok(state == WindowVisualState_Maximized)
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for IsMaximizedAttr {}
unsafe impl Sync for IsMaximizedAttr {}

struct IsTopmostAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsTopmostAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsTopmost"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Window)", unsafe {
                self.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_WindowPatternId.0,
                ))
            })?;
            let pat: IUIAutomationWindowPattern = crate::error::uia_api("IUnknown::cast(WindowPattern)", unk.cast())?;
            let v = crate::error::uia_api("IUIAutomationWindowPattern::CurrentIsTopmost", unsafe {
                pat.CurrentIsTopmost()
            })?;
            Ok(v.as_bool())
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for IsTopmostAttr {}
unsafe impl Sync for IsTopmostAttr {}

struct IsActiveAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsActiveAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsActive"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            // Read this element's native HWND. Non-window elements return 0.
            let hwnd = crate::error::uia_api("IUIAutomationElement::CurrentNativeWindowHandle", unsafe {
                self.elem.CurrentNativeWindowHandle()
            })?;
            if hwnd.0.is_null() {
                return Ok(false);
            }
            let foreground = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
            Ok(foreground.0 == hwnd.0)
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for IsActiveAttr {}
unsafe impl Sync for IsActiveAttr {}

struct IsModalAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for IsModalAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "IsModal"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Window)", unsafe {
                self.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_WindowPatternId.0,
                ))
            })?;
            let pat: IUIAutomationWindowPattern = crate::error::uia_api("IUnknown::cast(WindowPattern)", unk.cast())?;
            let v =
                crate::error::uia_api("IUIAutomationWindowPattern::CurrentIsModal", unsafe { pat.CurrentIsModal() })?;
            Ok(v.as_bool())
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for IsModalAttr {}
unsafe impl Sync for IsModalAttr {}

struct CanMoveAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for CanMoveAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "CanMove"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Transform)", unsafe {
                self.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_TransformPatternId.0,
                ))
            })?;
            let pat: IUIAutomationTransformPattern =
                crate::error::uia_api("IUnknown::cast(TransformPattern)", unk.cast())?;
            let v = crate::error::uia_api("IUIAutomationTransformPattern::CurrentCanMove", unsafe {
                pat.CurrentCanMove()
            })?;
            Ok(v.as_bool())
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for CanMoveAttr {}
unsafe impl Sync for CanMoveAttr {}

struct CanResizeAttr {
    elem: windows::Win32::UI::Accessibility::IUIAutomationElement,
}
impl UiAttribute for CanResizeAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &'static str {
        "CanResize"
    }
    fn value(&self) -> UiValue {
        let result = (|| -> Result<bool, crate::error::UiaError> {
            let unk = crate::error::uia_api("IUIAutomationElement::GetCurrentPattern(Transform)", unsafe {
                self.elem.GetCurrentPattern(windows::Win32::UI::Accessibility::UIA_PATTERN_ID(
                    windows::Win32::UI::Accessibility::UIA_TransformPatternId.0,
                ))
            })?;
            let pat: IUIAutomationTransformPattern =
                crate::error::uia_api("IUnknown::cast(TransformPattern)", unk.cast())?;
            let v = crate::error::uia_api("IUIAutomationTransformPattern::CurrentCanResize", unsafe {
                pat.CurrentCanResize()
            })?;
            Ok(v.as_bool())
        })();
        UiValue::from(result.unwrap_or(false))
    }
}
unsafe impl Send for CanResizeAttr {}
unsafe impl Sync for CanResizeAttr {}

// ---------------------------------------------------------------------------
// Synthetic Application node for grouped view (Application -> Window)

pub struct ApplicationNode {
    pid: i32,
    /// The process this node was created for, recorded at creation so that a
    /// later process with the same pid does not count; `None` when no process
    /// had the pid by then. Its process attributes are read through it.
    process: Option<ProcessIdentity>,
    parent: Mutex<Option<Weak<dyn UiNode>>>,
    self_weak: std::sync::OnceLock<Weak<dyn UiNode>>,
    rid_cell: std::sync::OnceLock<RuntimeId>,
    /// The process name, cached; shared with the attribute listing, which may
    /// fill it from the same read as the process attributes.
    name_cell: Arc<std::sync::OnceLock<String>>,
    /// Whether the window enumeration for this app's children skips windows
    /// claimed by other providers (threaded in from the provider config).
    honor_window_claims: bool,
    /// Java-app classifier handed down to this app's window nodes.
    java_classifier: Option<Arc<dyn JavaClassifier>>,
}
unsafe impl Send for ApplicationNode {}
unsafe impl Sync for ApplicationNode {}

impl ApplicationNode {
    fn build(
        pid: i32,
        parent: Option<Weak<dyn UiNode>>,
        honor_window_claims: bool,
        java_classifier: Option<Arc<dyn JavaClassifier>>,
    ) -> Arc<Self> {
        let node = Arc::new(Self {
            pid,
            process: u32::try_from(pid).ok().and_then(ProcessIdentity::capture),
            parent: Mutex::new(parent),
            self_weak: std::sync::OnceLock::new(),
            rid_cell: std::sync::OnceLock::new(),
            name_cell: Arc::new(std::sync::OnceLock::new()),
            honor_window_claims,
            java_classifier,
        });
        let arc: Arc<dyn UiNode> = node.clone();
        let _ = node.self_weak.set(Arc::downgrade(&arc));
        node
    }

    pub fn new(
        pid: i32,
        parent: &Arc<dyn UiNode>,
        honor_window_claims: bool,
        java_classifier: Option<Arc<dyn JavaClassifier>>,
    ) -> Arc<Self> {
        Self::build(pid, Some(Arc::downgrade(parent)), honor_window_claims, java_classifier)
    }

    /// Parent-less application node used to cap an off-tree ancestor chain (the
    /// live picker's `element_at_point` result). Its `runtime_id`
    /// (`uia://app/<pid>`) matches the tree's application node, so reveal walks
    /// the picked node's `parent()` chain up to here, then matches it against the
    /// desktop root's children; `parent()` is `None`, so it is the topmost ancestor.
    pub fn orphan(pid: i32) -> Arc<Self> {
        Self::build(pid, None, true, None)
    }
}

/// Iterates one application's top-level windows.
///
/// Uses the shared `EnumWindows`-based enumeration ([`crate::provider::ready_top_level_elements`])
/// filtered to `pid`, rather than a UIA `ProcessId` tree walk from the desktop
/// root: navigating the root's children through UIA materialises other top-level
/// windows and can stall ~10 s on OLEACC's `WM_GETOBJECT` bridge for a window
/// that has not registered its provider yet.
struct AppWindowIter {
    pid: i32,
    elements: std::vec::IntoIter<IUIAutomationElement>,
    parent: Option<Arc<dyn UiNode>>,
    java_classifier: Option<Arc<dyn JavaClassifier>>,
}

impl AppWindowIter {
    fn new(
        pid: i32,
        parent: Option<Arc<dyn UiNode>>,
        honor_window_claims: bool,
        java_classifier: Option<Arc<dyn JavaClassifier>>,
    ) -> Self {
        Self {
            pid,
            elements: crate::provider::ready_top_level_elements(Some(pid), honor_window_claims).into_iter(),
            parent,
            java_classifier,
        }
    }
}

unsafe impl Send for AppWindowIter {}

impl Iterator for AppWindowIter {
    type Item = Arc<dyn UiNode>;

    fn next(&mut self) -> Option<Self::Item> {
        let elem = self.elements.next()?;
        let node = UiaNode::from_elem_with_scope(elem, crate::map::UiaIdScope::App { pid: self.pid });
        UiaNode::init_self(&node);
        if let Some(classifier) = &self.java_classifier {
            node.set_java_classifier(Arc::clone(classifier));
        }
        if let Some(ref parent) = self.parent {
            node.set_parent(parent);
            // A window keeps its application node alive.
            node.hold_parent(Arc::clone(parent));
        }
        Some(node as Arc<dyn UiNode>)
    }
}

impl UiNode for ApplicationNode {
    fn namespace(&self) -> Namespace {
        Namespace::App
    }
    fn role(&self) -> &'static str {
        "Application"
    }
    /// The process name, the name every provider gives an application named
    /// after its program; empty when it cannot be read.
    fn name(&self) -> String {
        self.name_cell
            .get_or_init(|| {
                self.process
                    .as_ref()
                    .and_then(|process| process.read(ProcessAttribute::ProcessName))
                    .unwrap_or_default()
            })
            .clone()
    }
    fn runtime_id(&self) -> &RuntimeId {
        self.rid_cell.get_or_init(|| RuntimeId::from(format!("uia://app/{}", self.pid)))
    }
    fn parent(&self) -> Option<Weak<dyn UiNode>> {
        match self.parent.lock() {
            Ok(g) => g.clone(),
            Err(_) => None,
        }
    }
    fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
        let parent = self.self_weak.get().and_then(std::sync::Weak::upgrade);
        Box::new(AppWindowIter::new(self.pid, parent, self.honor_window_claims, self.java_classifier.clone()))
    }

    fn has_children(&self) -> bool {
        // Application nodes are emitted only after at least one top-level window was seen for the process.
        true
    }

    fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
        let owner = self.self_weak.get().and_then(std::sync::Weak::upgrade);
        Box::new(AppAttrsIter::new(
            self.pid,
            self.process.clone(),
            Arc::clone(&self.name_cell),
            self.runtime_id().as_str(),
            owner.as_ref(),
        ))
    }
    /// A lookup by name reads only what it names: an `app` name reads that one
    /// process attribute, `Name` answers from the cached name, and every other
    /// name is answered without a process read. It agrees with the listing.
    fn attribute(&self, namespace: Namespace, name: &str) -> Option<Arc<dyn UiAttribute>> {
        match namespace {
            Namespace::App => {
                let attribute = process_attribute(name)?;
                let value = self.process.as_ref()?.read(attribute)?;
                Some(Arc::new(AppProcessAttr { name: process_attribute_name(attribute), value: UiValue::from(value) }))
            }
            Namespace::Control => {
                let owner = || self.self_weak.get().cloned();
                match name {
                    common::ROLE => Some(Arc::new(AppRoleAttr)),
                    common::NAME => Some(Arc::new(AppNameAttr { owner: owner() })),
                    common::RUNTIME_ID => {
                        Some(Arc::new(AppRuntimeIdAttr { rid: self.runtime_id().as_str().to_owned() }))
                    }
                    application::PROCESS_ID => {
                        (self.pid > 0).then(|| Arc::new(AppProcessIdAttr { pid: self.pid }) as Arc<dyn UiAttribute>)
                    }
                    common::TECHNOLOGY => Some(Arc::new(TechnologyAttr)),
                    common::SUPPORTED_PATTERNS => Some(Arc::new(SupportedPatternsAttr { owner: owner() })),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn supported_patterns(&self) -> Vec<PatternName> {
        Vec::new()
    }
    /// Valid while the process it was created for runs, whether or not it has
    /// windows. A process that cannot be inspected counts as running.
    fn is_valid(&self) -> bool {
        self.process.as_ref().is_some_and(|process| !process.check().has_ended())
    }
    fn invalidate(&self) {
        // No-op: children are resolved from UIA on demand.
    }
}
struct IdAttr {
    owner: Option<Weak<dyn UiNode>>,
}
impl UiAttribute for IdAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        platynui_core::ui::attribute_names::common::ID
    }
    fn value(&self) -> UiValue {
        if let Some(ref weak) = self.owner
            && let Some(node) = weak.upgrade()
            && let Some(id) = node.id()
        {
            return UiValue::from(id);
        }
        UiValue::Null
    }
}
unsafe impl Send for IdAttr {}
unsafe impl Sync for IdAttr {}

/// `control:Description`, mirroring [`IdAttr`]: owner-backed so the value
/// reuses the node's cached `description()` read (strict `FullDescription`).
struct DescriptionAttr {
    owner: Option<Weak<dyn UiNode>>,
}
impl UiAttribute for DescriptionAttr {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn name(&self) -> &str {
        platynui_core::ui::attribute_names::common::DESCRIPTION
    }
    fn value(&self) -> UiValue {
        if let Some(ref weak) = self.owner
            && let Some(node) = weak.upgrade()
            && let Some(description) = node.description()
        {
            return UiValue::from(description);
        }
        UiValue::Null
    }
}
unsafe impl Send for DescriptionAttr {}
unsafe impl Sync for DescriptionAttr {}

#[cfg(test)]
mod focusable_gate_tests {
    use super::advertise_focusable;

    /// The bug being fixed: UIA states the element cannot take focus (measured
    /// on static `Text` labels and on title-bar min/max/close buttons). An
    /// explicit answer holds regardless of the window surface.
    #[test]
    fn explicit_denial_withdraws_the_pattern() {
        assert!(!advertise_focusable(Some(false), false));
        assert!(!advertise_focusable(Some(false), true));
    }

    #[test]
    fn explicit_confirmation_keeps_the_pattern() {
        assert!(advertise_focusable(Some(true), false));
        assert!(advertise_focusable(Some(true), true));
    }

    /// The case that makes the `Current*` accessor unusable here: its documented
    /// default is `FALSE`, so a provider that never implements the property is
    /// indistinguishable from one that denies it. A silent *window* keeps the
    /// pattern — measured on an Electron window with accessibility off.
    #[test]
    fn silent_window_keeps_the_pattern() {
        assert!(advertise_focusable(None, true));
    }

    /// A silent element deeper in the tree gets no benefit of the doubt.
    #[test]
    fn silent_inner_element_stays_out() {
        assert!(!advertise_focusable(None, false));
    }
}

#[cfg(test)]
mod attribute_surface_tests {
    use super::*;

    /// A real UIA element to test against — the desktop root, the only element
    /// reachable without a fixture application.
    ///
    /// Panics rather than skipping when UIA is unreachable: a skip would let
    /// every test in this module pass while checking nothing. The crate is
    /// `cfg`-gated to Windows, where `UIAutomationCore` is part of the OS, so an
    /// unreachable desktop root is a genuine problem rather than an environment
    /// to tiptoe around.
    fn desktop_root_node() -> Arc<UiaNode> {
        let uia = crate::com::uia().expect("UIAutomation is part of Windows and must be reachable");
        let root = unsafe { uia.GetRootElement() }.expect("UIA desktop root element");
        let node = UiaNode::from_elem_with_scope(root, crate::map::UiaIdScope::Desktop);
        UiaNode::init_self(&node);
        node
    }

    fn control_attribute_names(node: &UiaNode) -> Vec<String> {
        node.attributes()
            .filter(|attr| attr.namespace() == Namespace::Control)
            .map(|attr| attr.name().to_owned())
            .collect()
    }

    /// The guard for the dual attribute path: `attributes()` enumerates and
    /// `attribute()` matches by name, independently. Anything the enumeration
    /// yields must be reachable through the single lookup too, or an `XPath`
    /// predicate silently matches nothing while the Inspector shows the value.
    #[test]
    fn enumerated_control_attributes_are_resolvable_by_name() {
        let node = desktop_root_node();

        let names = control_attribute_names(&node);
        assert!(names.iter().any(|name| name == common::TECHNOLOGY), "Technology must be enumerated: {names:?}");
        assert!(
            names.iter().any(|name| name == common::SUPPORTED_PATTERNS),
            "SupportedPatterns must be enumerated: {names:?}"
        );

        for name in &names {
            assert!(
                node.attribute(Namespace::Control, name).is_some(),
                "`{name}` is enumerated but not resolvable via attribute()"
            );
        }
    }

    /// The other direction for the conditionally exposed attributes: a name the
    /// single lookup answers must also show up in the enumeration, so the two
    /// gates cannot drift apart.
    #[test]
    fn gated_attributes_agree_in_both_directions() {
        let node = desktop_root_node();

        let names = control_attribute_names(&node);
        for gated in [text_content::TEXT, text_editable::IS_READ_ONLY, common::ID, common::DESCRIPTION] {
            let enumerated = names.iter().any(|name| name == gated);
            let resolvable = node.attribute(Namespace::Control, gated).is_some();
            assert_eq!(enumerated, resolvable, "`{gated}`: enumerated={enumerated}, resolvable={resolvable}");
        }
    }

    #[test]
    fn technology_reports_the_registered_id() {
        let node = desktop_root_node();

        let value = node.attribute(Namespace::Control, common::TECHNOLOGY).expect("Technology attribute").value();
        assert_eq!(value, UiValue::from("UIAutomation"));
    }

    /// `SupportedPatterns` reads back through `supported_patterns()`, so the two
    /// cannot disagree — including the focusability gate that decides whether
    /// `Focusable` is in the list at all.
    #[test]
    fn supported_patterns_attribute_mirrors_the_pattern_list() {
        let node = desktop_root_node();

        let value = node.attribute(Namespace::Control, common::SUPPORTED_PATTERNS).expect("attribute").value();
        assert_eq!(value, supported_patterns_value(&node.supported_patterns()));

        let focusable = node.supported_patterns().contains(&FocusableAction::static_pattern_name());
        assert_eq!(
            focusable,
            node.pattern_by_name(&FocusableAction::static_pattern_name()).is_some(),
            "advertisement and action instance must share the focusability gate"
        );
    }

    /// The synthetic application node, which is built from a pid alone and so
    /// needs no live element at all — pointed at this test process.
    ///
    /// Deliberately does not run the full common-attribute contract: that is
    /// specified for `control:`/`item:` nodes, and whether it should cover
    /// `app:` nodes is an open question in this change's design. What is pinned
    /// here is that the two new attributes arrived without displacing the
    /// existing ones, and that the node carries no `Id` (spec `id-attribute`):
    /// an application is identified by its `ProcessId`.
    #[test]
    fn application_node_carries_the_common_attributes() {
        let app = ApplicationNode::orphan(std::process::id().cast_signed());
        let attributes: Vec<Arc<dyn UiAttribute>> = app.attributes().collect();
        let value = |name: &str| {
            attributes
                .iter()
                .find(|attr| attr.namespace() == Namespace::Control && attr.name() == name)
                .map(|attr| attr.value())
        };

        assert_eq!(value(common::TECHNOLOGY), Some(UiValue::from("UIAutomation")));
        assert_eq!(value(common::SUPPORTED_PATTERNS), Some(supported_patterns_value(&app.supported_patterns())));
        assert!(value(common::ROLE).is_some(), "Role must survive alongside the new attributes");
        assert!(value(common::NAME).is_some(), "Name must survive alongside the new attributes");
        assert!(value(common::RUNTIME_ID).is_some(), "RuntimeId must survive alongside the new attributes");

        assert_eq!(app.id(), None, "an application node has no Id");
        assert_eq!(value(common::ID), None, "an application node lists no Id");
        assert!(app.attribute(Namespace::Control, common::ID).is_none(), "an application node has no Id to look up");
        let description = platynui_core::ui::describe(app.as_ref());
        assert!(!description.contains(" #"), "an application is described without an id: {description}");
        assert_eq!(value(application::PROCESS_ID), Some(UiValue::from(i64::from(std::process::id()))));

        let issues = platynui_core::ui::contract::testkit::verify_id(app.as_ref());
        assert!(issues.is_empty(), "Id issues: {issues:?}");
    }

    /// Application nodes are listed in the order their windows were first
    /// seen, which has nothing to do with their process ids, so a process id
    /// is no document-order key (`UiNode::doc_order_key`).
    #[test]
    fn application_nodes_carry_no_key_against_document_order() {
        let listing: Vec<Arc<dyn UiNode>> = vec![ApplicationNode::orphan(2000), ApplicationNode::orphan(1000)];

        let issues = platynui_core::ui::contract::testkit::verify_doc_order_keys(&listing);

        assert!(issues.is_empty(), "document-order keys against the listing order: {issues:?}");
    }

    /// The common-attribute contract from the core testkit, against a live UIA
    /// node — the check that this change exists to make pass.
    #[test]
    fn desktop_root_satisfies_the_common_attribute_contract() {
        let node = desktop_root_node();

        let issues = platynui_core::ui::contract::testkit::verify_common_attributes(node.as_ref());
        assert!(issues.is_empty(), "common attribute issues: {issues:?}");

        let issues = platynui_core::ui::contract::testkit::verify_id(node.as_ref());
        assert!(issues.is_empty(), "Id issues: {issues:?}");
    }

    /// Set for the child process that shows the test window.
    const TEST_WINDOW_ENV: &str = "PLATYNUI_UIA_TEST_WINDOW";

    /// The control ID of the test window's first button. UI Automation reports
    /// a Win32 control's ID as its `AutomationId`; the other buttons get none.
    const FIRST_BUTTON_ID: u16 = 1001;

    /// Not a test of its own: the child process of [`TestWindow::start`]. It
    /// shows a window with three buttons of its own, prints the window's handle
    /// and keeps it answering until it is killed, or for half a minute at most.
    /// Started without that environment, it returns at once.
    #[test]
    #[ignore = "the child process of TestWindow::start, which starts it"]
    fn test_window_child() {
        use windows::Win32::UI::WindowsAndMessaging::{
            BS_PUSHBUTTON, CreateWindowExW, DispatchMessageW, HMENU, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE,
            ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        use windows::core::w;

        if std::env::var_os(TEST_WINDOW_ENV).is_none() {
            return;
        }
        // A top-level window of the predefined STATIC class, far off screen:
        // visible to UI Automation, invisible to whoever works at the desktop,
        // and shown without taking the focus.
        // SAFETY: creating a top-level window of a predefined class.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("PlatynUI UIA test window"),
                WS_OVERLAPPEDWINDOW,
                -20_000,
                -20_000,
                400,
                200,
                None,
                None,
                None,
                None,
            )
        }
        .expect("test window");
        for (index, label) in [w!("First"), w!("Second"), w!("Third")].into_iter().enumerate() {
            let x = 10 + 120 * i32::try_from(index).expect("three buttons");
            // A child window's menu handle is its control ID.
            let control_id = (index == 0).then(|| HMENU(usize::from(FIRST_BUTTON_ID) as *mut core::ffi::c_void));
            // SAFETY: creating a standard push button inside the window above.
            unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("BUTTON"),
                    label,
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(u32::try_from(BS_PUSHBUTTON).expect("button style")),
                    x,
                    10,
                    100,
                    30,
                    Some(window),
                    control_id,
                    None,
                    None,
                )
            }
            .expect("button");
        }
        // SAFETY: showing the window created above, without activating it.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        println!("TEST_WINDOW={}", window.0 as usize);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut message = MSG::default();
        while std::time::Instant::now() < deadline {
            // SAFETY: pumping this thread's messages, so that UI Automation's
            // requests to the window are answered.
            while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                // SAFETY: `message` was just filled by PeekMessageW.
                unsafe {
                    let _ = TranslateMessage(&raw const message);
                    DispatchMessageW(&raw const message);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// A window with three buttons, shown by a child process of the test: the
    /// provider skips its own process's elements, and a test must not depend
    /// on windows or applications that Windows brings, which change between
    /// versions. The child is killed when this is dropped.
    struct TestWindow {
        child: std::process::Child,
        hwnd: windows::Win32::Foundation::HWND,
    }

    impl TestWindow {
        fn start() -> Self {
            use std::io::BufRead;

            let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"))
                .args(["--exact", "node::attribute_surface_tests::test_window_child", "--ignored", "--nocapture"])
                .env(TEST_WINDOW_ENV, "1")
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("test window process");
            let stdout = child.stdout.take().expect("child stdout");
            let handle = std::io::BufReader::new(stdout)
                .lines()
                .map_while(Result::ok)
                .find_map(|line| line.strip_prefix("TEST_WINDOW=").and_then(|raw| raw.trim().parse::<usize>().ok()));
            let Some(handle) = handle else {
                let _ = child.kill();
                panic!("the test window process reported no window");
            };
            Self { child, hwnd: windows::Win32::Foundation::HWND(handle as *mut core::ffi::c_void) }
        }

        fn pid(&self) -> i32 {
            i32::try_from(self.child.id()).expect("process id")
        }

        /// A fresh node for the window, held by nobody but the caller.
        fn node(&self) -> Arc<dyn UiNode> {
            let uia = crate::com::uia().expect("UIAutomation is part of Windows and must be reachable");
            let elem = unsafe { uia.ElementFromHandle(self.hwnd) }.expect("the test window's UIA element");
            let node = UiaNode::from_elem_with_scope(elem, crate::map::UiaIdScope::Desktop);
            UiaNode::init_self(&node);
            node
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// Set for the child process that waits without a window.
    const WINDOWLESS_CHILD_ENV: &str = "PLATYNUI_UIA_WINDOWLESS_CHILD";

    /// Not a test of its own: the child process of [`WindowlessChild::start`].
    /// It shows no window and only waits until it is killed, or for half a
    /// minute at most. Started without that environment, it returns at once.
    #[test]
    #[ignore = "the child process of WindowlessChild::start, which starts it"]
    fn windowless_child() {
        if std::env::var_os(WINDOWLESS_CHILD_ENV).is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    }

    /// A process of the test's own that has no window, killed when this is
    /// dropped: the test binary, re-executed into [`windowless_child`].
    struct WindowlessChild(std::process::Child);

    impl WindowlessChild {
        fn start() -> Self {
            let child = std::process::Command::new(std::env::current_exe().expect("test binary"))
                .args(["--exact", "node::attribute_surface_tests::windowless_child", "--ignored"])
                .env(WINDOWLESS_CHILD_ENV, "1")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("windowless process");
            Self(child)
        }

        fn pid(&self) -> i32 {
            i32::try_from(self.0.id()).expect("process id")
        }
    }

    impl Drop for WindowlessChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// An application node stands for its process, not for its windows: it is
    /// valid while the process runs, although the process shows none, and
    /// invalid once the process has ended (spec *application-node-validity*).
    #[test]
    fn an_application_node_is_valid_while_its_process_runs() {
        let mut child = WindowlessChild::start();
        let app = ApplicationNode::orphan(child.pid());
        assert!(app.is_valid(), "the process runs, without a window");

        child.0.kill().expect("end the process");
        child.0.wait().expect("reap the process");
        assert!(!app.is_valid(), "the process has ended");
    }

    /// A process that was gone before its application node was created leaves
    /// a node that is invalid from the start.
    #[test]
    fn an_application_node_for_a_pid_without_a_process_is_invalid() {
        // Far above any pid Windows hands out.
        let app = ApplicationNode::orphan(0x3FFF_FFFC);
        assert!(!app.is_valid());
    }

    const PROCESS_ATTRIBUTE_NAMES: [&str; 6] = [
        application::PROCESS_NAME,
        application::EXECUTABLE_PATH,
        application::COMMAND_LINE,
        application::USER_NAME,
        application::START_TIME,
        application::ARCHITECTURE,
    ];

    /// The `app` attributes a node lists, by name.
    fn listed_app_attributes(node: &dyn UiNode) -> Vec<(String, UiValue)> {
        node.attributes()
            .filter(|attribute| attribute.namespace() == Namespace::App)
            .map(|attribute| (attribute.name().to_owned(), attribute.value()))
            .collect()
    }

    /// Spec (`application-process-attributes`): *An unreadable process carries
    /// no substituted attributes*.
    #[test]
    fn an_application_node_without_a_process_lists_no_process_attribute() {
        let app = ApplicationNode::orphan(0x3FFF_FFFC);
        assert_eq!(listed_app_attributes(app.as_ref()), Vec::new());
    }

    /// Spec: *An application node whose process has ended reports no process
    /// attributes*.
    #[test]
    fn an_application_node_whose_process_has_ended_reports_no_process_attribute() {
        let mut child = WindowlessChild::start();
        let app = ApplicationNode::orphan(child.pid());
        assert!(!listed_app_attributes(app.as_ref()).is_empty(), "the running process is readable");

        child.0.kill().expect("end the process");
        child.0.wait().expect("reap the process");
        assert_eq!(listed_app_attributes(app.as_ref()), Vec::new());
        for name in PROCESS_ATTRIBUTE_NAMES {
            assert!(app.attribute(Namespace::App, name).is_none(), "app:{name}");
        }
    }

    /// Spec: *Listing and predicate agree for a missing attribute*, in both
    /// directions and for every `control` and `app` name.
    #[test]
    fn an_application_nodes_lookups_agree_with_its_listing() {
        let child = WindowlessChild::start();
        for pid in [std::process::id().cast_signed(), child.pid()] {
            let app = ApplicationNode::orphan(pid);
            let listed: Vec<(Namespace, String, UiValue)> = app
                .attributes()
                .map(|attribute| (attribute.namespace(), attribute.name().to_owned(), attribute.value()))
                .collect();
            let control_names = [
                common::ROLE,
                common::NAME,
                common::RUNTIME_ID,
                common::ID,
                common::TECHNOLOGY,
                common::SUPPORTED_PATTERNS,
                application::PROCESS_ID,
            ];
            let names = control_names
                .iter()
                .map(|name| (Namespace::Control, *name))
                .chain(PROCESS_ATTRIBUTE_NAMES.iter().map(|name| (Namespace::App, *name)))
                .chain(PROCESS_ATTRIBUTE_NAMES.iter().map(|name| (Namespace::Control, *name)));
            for (namespace, name) in names {
                let found = app.attribute(namespace, name).map(|attribute| attribute.value());
                let expected = listed
                    .iter()
                    .find(|(listed_namespace, listed, _)| *listed_namespace == namespace && listed == name)
                    .map(|(.., value)| value.clone());
                assert_eq!(found, expected, "pid {pid}, {namespace:?}:{name}");
            }
        }
    }

    /// Decision M3: `control:ProcessId` stays for every positive pid, and so do
    /// the common attributes, also on a node whose name cannot be read. The
    /// listing used to end where `Id` was absent.
    #[test]
    fn a_nameless_application_node_keeps_its_process_id_and_common_attributes() {
        let app = ApplicationNode::orphan(0x3FFF_FFFC);
        let listed: Vec<(Namespace, String, UiValue)> = app
            .attributes()
            .map(|attribute| (attribute.namespace(), attribute.name().to_owned(), attribute.value()))
            .collect();
        let control = |name: &str| {
            listed
                .iter()
                .find(|(namespace, listed, _)| *namespace == Namespace::Control && listed == name)
                .map(|(.., value)| value.clone())
        };
        assert_eq!(control(application::PROCESS_ID), Some(UiValue::from(0x3FFF_FFFC_i64)));
        assert_eq!(control(common::TECHNOLOGY), Some(UiValue::from("UIAutomation")));
        assert!(control(common::SUPPORTED_PATTERNS).is_some());
        assert_eq!(control(common::ID), None, "an application node has no Id");
        assert_eq!(
            app.attribute(Namespace::Control, application::PROCESS_ID).map(|attribute| attribute.value()),
            Some(UiValue::from(0x3FFF_FFFC_i64))
        );
    }

    /// Spec: *A process ID of 0 identifies nothing*.
    #[test]
    fn a_process_id_of_0_or_below_is_never_listed() {
        for pid in [0, -1] {
            let app = ApplicationNode::orphan(pid);
            assert!(
                !app.attributes().any(|attribute| attribute.name() == application::PROCESS_ID),
                "pid {pid} is listed"
            );
            assert!(app.attribute(Namespace::Control, application::PROCESS_ID).is_none(), "pid {pid} is looked up");
        }
    }

    /// Decision M4: the System process as the partly unreadable one. No
    /// attribute is an empty or substituted value; `control:Name` may stay
    /// empty (design Non-Goals). Its process ID stays, and so does its start
    /// time when one was recorded, which needs an elevated run.
    #[test]
    fn the_system_process_lists_no_substituted_value() {
        let app = ApplicationNode::orphan(4);
        assert_eq!(
            app.attribute(Namespace::Control, application::PROCESS_ID).map(|attribute| attribute.value()),
            Some(UiValue::from(4_i64))
        );
        if app.process.as_ref().is_some_and(|process| process.read(ProcessAttribute::StartTime).is_some()) {
            assert!(app.attributes().any(|attribute| attribute.name() == application::START_TIME));
        }
        for attribute in app.attributes() {
            let name = attribute.name().to_owned();
            if attribute.namespace() == Namespace::Control && name != application::PROCESS_ID {
                continue;
            }
            let value = attribute.value();
            assert!(
                !matches!(&value, UiValue::Null) && value != UiValue::from("") && value != UiValue::from("unknown"),
                "{:?}:{name} is {value:?}",
                attribute.namespace()
            );
        }
    }

    /// Design D9: the node is named after its process.
    #[test]
    fn an_application_node_is_named_after_its_process_name() {
        let app = ApplicationNode::orphan(std::process::id().cast_signed());
        let process_name = app.attribute(Namespace::App, application::PROCESS_NAME).expect("app:ProcessName").value();
        assert_eq!(app.attribute(Namespace::Control, common::NAME).map(|name| name.value()), Some(process_name));
        assert!(app.attribute(Namespace::Control, common::ID).is_none(), "an application node has no Id");
    }

    /// Spec: *A platform that reports process ID 0 yields no process ID*. The
    /// hit-test scopes a node to its application only for a positive pid.
    #[test]
    fn only_a_positive_pid_scopes_a_hit_to_an_application() {
        use crate::map::UiaIdScope;
        assert_eq!(crate::provider::hit_scope(None), UiaIdScope::Desktop);
        assert_eq!(crate::provider::hit_scope(Some(0)), UiaIdScope::Desktop);
        assert_eq!(crate::provider::hit_scope(Some(-1)), UiaIdScope::Desktop);
        assert_eq!(crate::provider::hit_scope(Some(4711)), UiaIdScope::App { pid: 4711 });
    }

    /// `GetWindowThreadProcessId` leaves `0` when it fails; a target of `0`
    /// must not match such a window.
    #[test]
    fn a_window_belongs_to_a_positive_pid_only() {
        assert!(!crate::provider::window_belongs_to(0, 0));
        assert!(!crate::provider::window_belongs_to(-1, u32::MAX));
        assert!(crate::provider::window_belongs_to(4711, 4711));
        assert!(!crate::provider::window_belongs_to(4711, 4712));
    }

    /// The rule of `UiNode::parent`: every node a listing produces keeps its
    /// parent alive, and no node holds its children. Each check gets the only
    /// handle to a fresh node, so that it can prove what it checks.
    #[test]
    fn listed_nodes_keep_their_parent_and_nothing_holds_its_children() {
        use platynui_core::ui::contract::testkit::{verify_children_keep_parent, verify_subtree_released};

        let window = TestWindow::start();

        let issues = verify_children_keep_parent(window.node(), 32);
        assert!(issues.is_empty(), "the window's buttons must keep it alive: {issues:?}");

        let issues = verify_subtree_released(window.node(), 64);
        assert!(issues.is_empty(), "the window's subtree must be released: {issues:?}");

        // An application node lists its windows through its own iterator; a
        // window keeps its application node alive, too.
        let application: Arc<dyn UiNode> = ApplicationNode::orphan(window.pid());
        let issues = verify_children_keep_parent(application, 8);
        assert!(issues.is_empty(), "the application's windows must keep its node alive: {issues:?}");
    }

    /// Spec (`id-attribute`): *Enumeration and lookup agree*. The test window's
    /// first button carries its control ID as `Id` through the listing, the
    /// named lookup and the accessor; the testkit's `Id` check holds on the
    /// window and on each of its buttons.
    #[test]
    fn a_control_id_is_the_same_id_through_every_read() {
        use platynui_core::ui::contract::testkit::verify_id;

        let window = TestWindow::start();
        let window_node = window.node();
        let buttons: Vec<Arc<dyn UiNode>> = window_node.children().collect();
        let first = buttons.iter().find(|button| button.name() == "First").expect("the first button");

        let expected = FIRST_BUTTON_ID.to_string();
        let listed = first
            .attributes()
            .find(|attribute| attribute.namespace() == Namespace::Control && attribute.name() == common::ID)
            .map(|attribute| attribute.value());
        assert_eq!(listed, Some(UiValue::from(expected.clone())), "listed");
        assert_eq!(
            first.attribute(Namespace::Control, common::ID).map(|attribute| attribute.value()),
            Some(UiValue::from(expected.clone())),
            "looked up"
        );
        assert_eq!(first.id(), Some(expected), "accessor");

        for node in std::iter::once(&window_node).chain(&buttons) {
            let issues = verify_id(node.as_ref());
            assert!(issues.is_empty(), "{}: Id issues: {issues:?}", platynui_core::ui::describe(node.as_ref()));
        }
    }
}
