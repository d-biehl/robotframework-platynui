//! The part of an element that can be seen (spec `element-visible-area`).
//!
//! Every provider reports `control:VisibleBounds` through [`visible_bounds`],
//! so the value means the same on every platform. The area an element can be
//! seen in is the intersection of its ancestors' `Bounds`, the desktop's
//! included: an ancestor that reports `IsVisible = false` leaves nothing, an
//! ancestor without bounds (an application node) or with empty bounds leaves
//! the area as it is. Every ancestor clips, whatever its role, with two
//! exceptions:
//!
//! - a node its provider reports as a window of its own
//!   ([`UiNode::is_own_window`]), such as an open menu that the toolkit hangs
//!   below the widget that opened it: its area starts again from the desktop;
//! - an entry of a collection, a node in the [`Namespace::Item`] namespace such
//!   as a tree item or a tab header: toolkits put a tree item's children below
//!   its row and hang a notebook page below its tab header, so an entry narrows
//!   the area of its descendants only by being hidden, not by its bounds.
//!
//! A node without geometry (no bounds, or empty bounds while it is not hidden)
//! does not place its descendants either: they are judged against the nearest
//! window of its own above it, or the desktop. AccessKit gives egui's panels
//! and menus no geometry and hangs an open menu below the button that opened
//! it, with its entries outside that button.

use crate::types::{Point, Rect};
use crate::ui::attribute_names::element;
use crate::ui::{Evaluation, Namespace, UiNode, UiValue};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// The part of the screen a node leaves visible for its descendants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VisibleArea {
    /// No ancestor has narrowed the area.
    Unbounded,
    /// Only this rectangle is visible.
    Within(Rect),
    /// Nothing is visible: an ancestor is hidden, or the ancestors' bounds do
    /// not overlap.
    Nothing,
}

impl VisibleArea {
    /// The area left inside one more ancestor, given what that ancestor
    /// reports as `IsVisible` and `Bounds`. A hidden ancestor leaves nothing.
    /// Missing or empty bounds do not narrow the area.
    #[must_use]
    pub fn narrow(self, visible: Option<bool>, bounds: Option<Rect>) -> Self {
        if visible == Some(false) {
            return Self::Nothing;
        }
        let Some(bounds) = bounds.filter(|bounds| !bounds.is_empty()) else {
            return self;
        };
        match self {
            Self::Unbounded => Self::Within(bounds),
            Self::Within(area) => area.intersection(&bounds).map_or(Self::Nothing, Self::Within),
            Self::Nothing => Self::Nothing,
        }
    }

    /// The part of `bounds` that lies inside the area; an empty rectangle when
    /// nothing of it does.
    pub fn clip(self, bounds: Rect) -> Rect {
        let clipped = match self {
            Self::Unbounded => Some(bounds).filter(|bounds| !bounds.is_empty()),
            Self::Within(area) => area.intersection(&bounds),
            Self::Nothing => None,
        };
        clipped.unwrap_or_else(empty_rect)
    }
}

/// The rectangle reported when nothing of an element can be seen.
pub fn empty_rect() -> Rect {
    Rect::new(0.0, 0.0, 0.0, 0.0)
}

/// What a node passes on to its descendants: the area it leaves visible, the
/// area the root (the desktop) leaves, the area the nearest window of its own
/// leaves, and whether it or an ancestor is hidden. The root's area lets a
/// window of its own start again from the desktop; the window's area is where
/// a node without geometry leaves its descendants.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reach {
    area: VisibleArea,
    root: VisibleArea,
    window: VisibleArea,
    hidden: bool,
}

/// `control:VisibleBounds` of `node`: its `Bounds` clipped to the area its
/// ancestors leave visible. `None` when the node reports no `Bounds`; an empty
/// rectangle when nothing of it can be seen.
#[must_use]
pub fn visible_bounds(node: &dyn UiNode) -> Option<Rect> {
    reported_bounds(node).map(|bounds| visible_part(node, bounds))
}

/// Like [`visible_bounds`] for a provider that already knows the node's
/// `bounds`: clips them to the area the node's ancestors leave visible.
pub fn visible_part(node: &dyn UiNode, bounds: Rect) -> Rect {
    let parent = parent_of(node);
    let area = match &parent {
        Some(parent) => area_for(reach(parent), node.is_own_window()),
        None => VisibleArea::Unbounded,
    };
    area.clip(bounds)
}

/// `control:IsInView` of `node`: something of it can be seen, that is, it is
/// not reported as invisible and its `VisibleBounds` are not empty. `None` when
/// the node reports no `Bounds`.
#[must_use]
pub fn is_in_view(node: &dyn UiNode) -> Option<bool> {
    let visible = reported_visibility(node) != Some(false);
    visible_bounds(node).map(|visible_bounds| visible && !visible_bounds.is_empty())
}

/// The `ActivationPoint` of an element whose provider has no native clickable
/// point: the centre of the visible part, or the centre of `bounds` when
/// nothing of the element can be seen.
#[must_use]
pub fn fallback_activation_point(bounds: Rect, visible_bounds: Rect) -> Point {
    if visible_bounds.is_empty() { bounds.center() } else { visible_bounds.center() }
}

/// What one query has read of each ancestor, keyed by the ancestor's
/// allocation. The weak reference keeps that allocation from being reused for
/// another node while the entry exists, so an address never stands for a
/// different node. The memo is replaced when the next query on the thread
/// starts; reads outside a query never use it.
struct Memo {
    query: Evaluation,
    reaches: HashMap<usize, (Weak<dyn UiNode>, Reach)>,
}

thread_local! {
    static MEMO: RefCell<Option<Memo>> = const { RefCell::new(None) };
}

fn node_key(node: &Arc<dyn UiNode>) -> usize {
    Arc::as_ptr(node).cast::<()>() as usize
}

fn remembered(node: &Arc<dyn UiNode>, query: Evaluation) -> Option<Reach> {
    MEMO.with(|memo| {
        let memo = memo.borrow();
        let memo = memo.as_ref().filter(|memo| memo.query == query)?;
        let (held, reach) = memo.reaches.get(&node_key(node))?;
        held.upgrade().filter(|held| std::ptr::addr_eq(Arc::as_ptr(held), Arc::as_ptr(node))).map(|_| *reach)
    })
}

fn remember(node: &Arc<dyn UiNode>, query: Evaluation, reach: Reach) {
    MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        let memo = match memo.as_mut() {
            Some(memo) if memo.query == query => memo,
            _ => memo.insert(Memo { query, reaches: HashMap::new() }),
        };
        memo.reaches.insert(node_key(node), (Arc::downgrade(node), reach));
    });
}

/// The area `node` leaves visible for its descendants, shared between the
/// nodes of the query running on this thread.
fn reach(node: &Arc<dyn UiNode>) -> Reach {
    let query = Evaluation::current();
    if let Some(query) = query
        && let Some(reach) = remembered(node, query)
    {
        return reach;
    }
    let reach = read_reach(node.as_ref());
    if let Some(query) = query {
        remember(node, query, reach);
    }
    reach
}

/// [`reach`] read from the node and its ancestors. An entry of a collection
/// passes on the area above it, narrowed only by its own visibility; a node
/// without geometry passes on the area of the nearest window of its own.
fn read_reach(node: &dyn UiNode) -> Reach {
    let parent = parent_of(node);
    let above = parent.as_ref().map(reach);
    let own_window = node.is_own_window();
    let visible = reported_visibility(node);
    let hidden = above.is_some_and(|above| above.hidden) || visible == Some(false);
    let bounds = reported_bounds(node).filter(|bounds| !bounds.is_empty());
    let Some(above) = above else {
        let area = VisibleArea::Unbounded.narrow(visible, bounds);
        return Reach { area, root: area, window: area, hidden };
    };
    let base = area_for(above, own_window);
    let area = if bounds.is_none() && !own_window {
        if above.hidden { VisibleArea::Nothing } else { above.window.narrow(visible, None) }
    } else {
        let clip = if node.namespace() == Namespace::Item { None } else { bounds };
        base.narrow(visible, clip)
    };
    let window = if own_window { area } else { above.window };
    Reach { area, root: above.root, window, hidden }
}

/// The area the ancestors leave for a node, given what its parent passes on.
/// A window of its own starts again from the desktop, unless an ancestor is
/// hidden.
fn area_for(above: Reach, own_window: bool) -> VisibleArea {
    if own_window { if above.hidden { VisibleArea::Nothing } else { above.root } } else { above.area }
}

fn parent_of(node: &dyn UiNode) -> Option<Arc<dyn UiNode>> {
    node.parent().and_then(|parent| parent.upgrade())
}

fn reported_bounds(node: &dyn UiNode) -> Option<Rect> {
    match node.attribute(Namespace::Control, element::BOUNDS).map(|attr| attr.value()) {
        Some(UiValue::Rect(bounds)) => Some(bounds),
        _ => None,
    }
}

fn reported_visibility(node: &dyn UiNode) -> Option<bool> {
    match node.attribute(Namespace::Control, element::IS_VISIBLE).map(|attr| attr.value()) {
        Some(UiValue::Bool(visible)) => Some(visible),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{fallback_activation_point, is_in_view, visible_bounds};
    use crate::types::Point;
    use crate::types::Rect;
    use crate::ui::Evaluation;
    use crate::ui::attribute_names::element;
    use crate::ui::{Namespace, PatternName, RuntimeId, UiAttribute, UiNode, UiValue};
    use std::sync::{Arc, Mutex, Weak};

    struct Attr {
        name: &'static str,
        value: UiValue,
    }

    impl UiAttribute for Attr {
        fn namespace(&self) -> Namespace {
            Namespace::Control
        }
        fn name(&self) -> &'static str {
            self.name
        }
        fn value(&self) -> UiValue {
            self.value.clone()
        }
    }

    /// A node with a namespace, a role, optional `Bounds` and optional
    /// `IsVisible`, which may be a window of its own. Its attributes are in the
    /// `control` namespace whatever its own namespace, as real providers report
    /// them.
    struct TestNode {
        namespace: Namespace,
        role: &'static str,
        rid: RuntimeId,
        bounds: Mutex<Option<Rect>>,
        visible: Option<bool>,
        own_window: bool,
        parent: Mutex<Option<Weak<dyn UiNode>>>,
    }

    impl UiNode for TestNode {
        fn namespace(&self) -> Namespace {
            self.namespace
        }
        fn role(&self) -> &'static str {
            self.role
        }
        fn name(&self) -> String {
            String::new()
        }
        fn runtime_id(&self) -> &RuntimeId {
            &self.rid
        }
        fn parent(&self) -> Option<Weak<dyn UiNode>> {
            self.parent.lock().unwrap().clone()
        }
        fn is_own_window(&self) -> bool {
            self.own_window
        }
        fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
            Box::new(std::iter::empty())
        }
        fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
            let mut attrs: Vec<Arc<dyn UiAttribute>> = Vec::new();
            if let Some(bounds) = *self.bounds.lock().unwrap() {
                attrs.push(Arc::new(Attr { name: element::BOUNDS, value: UiValue::Rect(bounds) }));
            }
            if let Some(visible) = self.visible {
                attrs.push(Arc::new(Attr { name: element::IS_VISIBLE, value: UiValue::from(visible) }));
            }
            Box::new(attrs.into_iter())
        }
        fn supported_patterns(&self) -> Vec<PatternName> {
            Vec::new()
        }
        fn invalidate(&self) {}
    }

    /// Builds a chain of nodes; keeps every node alive for the test.
    #[derive(Default)]
    struct Tree {
        nodes: Vec<Arc<TestNode>>,
    }

    impl Tree {
        /// Adds a node below `parent` (or as the root) and returns its index.
        fn add(
            &mut self,
            parent: Option<usize>,
            role: &'static str,
            bounds: Option<Rect>,
            visible: Option<bool>,
        ) -> usize {
            self.add_node(parent, Namespace::Control, role, bounds, visible, false)
        }

        /// Adds an entry of a collection, a node in the `item` namespace.
        fn add_item(&mut self, parent: usize, role: &'static str, bounds: Rect, visible: bool) -> usize {
            self.add_node(Some(parent), Namespace::Item, role, Some(bounds), Some(visible), false)
        }

        /// Adds a node that is a window of its own.
        fn add_window(&mut self, parent: usize, role: &'static str, bounds: Rect, visible: bool) -> usize {
            self.add_node(Some(parent), Namespace::Control, role, Some(bounds), Some(visible), true)
        }

        fn add_node(
            &mut self,
            parent: Option<usize>,
            namespace: Namespace,
            role: &'static str,
            bounds: Option<Rect>,
            visible: Option<bool>,
            own_window: bool,
        ) -> usize {
            let parent = parent.map(|index| {
                let parent: Arc<dyn UiNode> = self.nodes[index].clone();
                Arc::downgrade(&parent)
            });
            let node = Arc::new(TestNode {
                namespace,
                role,
                rid: RuntimeId::from(format!("test-{}", self.nodes.len()).as_str()),
                bounds: Mutex::new(bounds),
                visible,
                own_window,
                parent: Mutex::new(parent),
            });
            self.nodes.push(node);
            self.nodes.len() - 1
        }

        fn visible_bounds(&self, index: usize) -> Option<Rect> {
            visible_bounds(self.nodes[index].as_ref())
        }

        /// Desktop 0,0 1920×1080 and an application without bounds.
        fn desktop_and_app() -> (Self, usize) {
            let mut tree = Self::default();
            let desktop = tree.add(None, "Desktop", Some(rect(0.0, 0.0, 1920.0, 1080.0)), Some(true));
            let app = tree.add(Some(desktop), "Application", None, None);
            (tree, app)
        }

        /// A window 0,0 800×600 holding a tab list 100,20 300×30.
        fn tab_list() -> (Self, usize) {
            let (mut tree, app) = Self::desktop_and_app();
            let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
            let list = tree.add(Some(window), "PageTabList", Some(rect(100.0, 20.0, 300.0, 30.0)), Some(true));
            (tree, list)
        }
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(x, y, width, height)
    }

    fn assert_empty(bounds: Option<Rect>) {
        let bounds = bounds.expect("an element with bounds reports VisibleBounds");
        assert!(bounds.is_empty(), "expected empty visible bounds, got {bounds:?}");
    }

    #[test]
    fn a_fully_visible_element_is_visible_in_full() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 60.0, 30.0)));
    }

    #[test]
    fn a_partly_clipped_element_reports_the_visible_part() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(50.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(tree.visible_bounds(tab), Some(rect(100.0, 20.0, 10.0, 30.0)));
    }

    #[test]
    fn an_element_scrolled_out_entirely_has_empty_visible_bounds() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(460.0, 20.0, 60.0, 30.0)), Some(true));
        assert_empty(tree.visible_bounds(tab));
    }

    #[test]
    fn the_desktop_clips_an_element_that_extends_beyond_it() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(1400.0, 900.0, 600.0, 160.0)), Some(true));
        let header = tree.add(Some(window), "ColumnHeader", Some(rect(1880.0, 950.0, 110.0, 20.0)), Some(true));
        assert_eq!(tree.visible_bounds(header), Some(rect(1880.0, 950.0, 40.0, 20.0)));
    }

    #[test]
    fn ancestors_that_do_not_overlap_leave_nothing_visible() {
        let (mut tree, app) = Tree::desktop_and_app();
        let outer = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 100.0, 100.0)), Some(true));
        let inner = tree.add(Some(outer), "Panel", Some(rect(200.0, 0.0, 100.0, 100.0)), Some(true));
        let element = tree.add(Some(inner), "Button", Some(rect(210.0, 10.0, 20.0, 20.0)), Some(true));
        assert_empty(tree.visible_bounds(element));
    }

    #[test]
    fn an_element_without_bounds_reports_no_visible_bounds() {
        let (tree, app) = Tree::desktop_and_app();
        assert_eq!(tree.visible_bounds(app), None);
    }

    #[test]
    fn content_of_a_closed_dialog_is_not_visible() {
        let (mut tree, app) = Tree::desktop_and_app();
        let dialog = tree.add(Some(app), "Dialog", Some(rect(0.0, 0.0, 0.0, 0.0)), Some(false));
        let content = tree.add(Some(dialog), "DocumentWeb", Some(rect(10.0, 100.0, 800.0, 600.0)), Some(true));
        assert_empty(tree.visible_bounds(content));
    }

    #[test]
    fn entries_of_a_closed_combo_box_are_not_visible() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let combo = tree.add(Some(window), "ComboBox", Some(rect(10.0, 10.0, 300.0, 25.0)), Some(true));
        let list = tree.add(Some(combo), "List", Some(rect(0.0, 0.0, 0.0, 0.0)), Some(false));
        let entry = tree.add(Some(list), "ListItem", Some(rect(0.0, 0.0, 300.0, 25.0)), Some(true));
        assert_empty(tree.visible_bounds(entry));
    }

    #[test]
    fn the_application_node_does_not_clip_its_windows() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(100.0, 100.0, 400.0, 300.0)), Some(true));
        assert_eq!(tree.visible_bounds(window), Some(rect(100.0, 100.0, 400.0, 300.0)));
    }

    #[test]
    fn an_entry_of_a_menu_without_geometry_is_judged_against_its_window() {
        // AccessKit hangs an open menu below the button that opened it, gives the
        // menu no bounds, and draws the entries outside the button.
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add_window(app, "Frame", rect(5.0, 24.0, 600.0, 500.0), true);
        let panel = tree.add(Some(window), "Panel", None, None);
        let button = tree.add(Some(panel), "Button", Some(rect(13.0, 26.0, 25.0, 20.0)), Some(true));
        let menu = tree.add(Some(button), "Menu", None, None);
        let entry = tree.add(Some(menu), "Button", Some(rect(20.0, 53.0, 38.0, 20.0)), Some(true));
        assert_eq!(tree.visible_bounds(entry), Some(rect(20.0, 53.0, 38.0, 20.0)));
    }

    #[test]
    fn a_container_without_bounds_keeps_the_clipping_of_its_window() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add_window(app, "Frame", rect(0.0, 0.0, 400.0, 300.0), true);
        let container = tree.add(Some(window), "Panel", None, Some(true));
        let child = tree.add(Some(container), "Label", Some(rect(350.0, 10.0, 100.0, 20.0)), Some(true));
        assert_eq!(tree.visible_bounds(child), Some(rect(350.0, 10.0, 50.0, 20.0)));
    }

    #[test]
    fn a_hidden_container_without_bounds_leaves_nothing_visible() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add_window(app, "Frame", rect(0.0, 0.0, 400.0, 300.0), true);
        let container = tree.add(Some(window), "Panel", Some(rect(0.0, 0.0, 0.0, 0.0)), Some(false));
        let child = tree.add(Some(container), "Label", Some(rect(10.0, 10.0, 100.0, 20.0)), Some(true));
        assert_empty(tree.visible_bounds(child));
    }

    #[test]
    fn a_visible_container_with_empty_bounds_does_not_clip_its_children() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 400.0, 300.0)), Some(true));
        let filler = tree.add(Some(window), "Filler", Some(rect(0.0, 0.0, 0.0, 0.0)), Some(true));
        let child = tree.add(Some(filler), "Label", Some(rect(10.0, 10.0, 50.0, 20.0)), Some(true));
        assert_eq!(tree.visible_bounds(child), Some(rect(10.0, 10.0, 50.0, 20.0)));
    }

    #[test]
    fn an_entry_of_an_open_menu_is_visible_in_full() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let bar = tree.add(Some(window), "MenuBar", Some(rect(0.0, 24.0, 800.0, 22.0)), Some(true));
        let file = tree.add(Some(bar), "MenuItem", Some(rect(0.0, 24.0, 40.0, 22.0)), Some(true));
        let menu = tree.add_window(file, "PopupMenu", rect(0.0, 46.0, 200.0, 75.0), true);
        let entry = tree.add(Some(menu), "MenuItem", Some(rect(0.0, 50.0, 200.0, 22.0)), Some(true));
        assert_eq!(tree.visible_bounds(entry), Some(rect(0.0, 50.0, 200.0, 22.0)));
        // The menu itself is judged against the desktop as well.
        assert_eq!(tree.visible_bounds(menu), Some(rect(0.0, 46.0, 200.0, 75.0)));
    }

    #[test]
    fn a_menu_that_is_not_a_window_of_its_own_is_clipped_by_its_parent_whatever_its_role() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let file = tree.add(Some(window), "MenuItem", Some(rect(0.0, 24.0, 40.0, 22.0)), Some(true));
        let menu = tree.add(Some(file), "PopupMenu", Some(rect(0.0, 46.0, 200.0, 75.0)), Some(true));
        let entry = tree.add(Some(menu), "MenuItem", Some(rect(0.0, 50.0, 200.0, 22.0)), Some(true));
        assert_empty(tree.visible_bounds(entry));
    }

    #[test]
    fn a_window_of_its_own_is_asked_for_every_ancestor_of_the_walk() {
        // A label two levels below the menu: the menu is an ancestor, not the
        // node itself, and still starts the area again from the desktop.
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let file = tree.add(Some(window), "MenuItem", Some(rect(0.0, 24.0, 40.0, 22.0)), Some(true));
        let menu = tree.add_window(file, "Menu", rect(0.0, 46.0, 200.0, 75.0), true);
        let entry = tree.add(Some(menu), "MenuItem", Some(rect(0.0, 50.0, 200.0, 22.0)), Some(true));
        let label = tree.add(Some(entry), "Label", Some(rect(20.0, 52.0, 100.0, 18.0)), Some(true));
        assert_eq!(tree.visible_bounds(label), Some(rect(20.0, 52.0, 100.0, 18.0)));
    }

    #[test]
    fn a_window_of_its_own_below_a_hidden_ancestor_is_not_visible() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(false));
        let menu = tree.add_window(window, "PopupMenu", rect(0.0, 46.0, 200.0, 75.0), true);
        let entry = tree.add(Some(menu), "MenuItem", Some(rect(0.0, 50.0, 200.0, 22.0)), Some(true));
        assert_empty(tree.visible_bounds(entry));
    }

    #[test]
    fn a_window_of_its_own_clips_its_descendants() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(300.0, 250.0, 400.0, 300.0)), Some(true));
        let combo = tree.add(Some(window), "ComboBox", Some(rect(400.0, 300.0, 50.0, 29.0)), Some(true));
        let list = tree.add_window(combo, "List", rect(400.0, 240.0, 50.0, 87.0), true);
        let entry = tree.add(Some(list), "ListItem", Some(rect(400.0, 240.0, 120.0, 29.0)), Some(true));
        assert_eq!(tree.visible_bounds(entry), Some(rect(400.0, 240.0, 50.0, 29.0)));
        assert_eq!(is_in_view(tree.nodes[entry].as_ref()), Some(true));
    }

    #[test]
    fn an_ancestor_outside_the_item_namespace_clips_whatever_its_role() {
        // A tree item role in the control namespace clips its children: the
        // namespace the provider reports decides, not the role.
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let parent = tree.add(Some(window), "TreeItem", Some(rect(10.0, 10.0, 200.0, 20.0)), Some(true));
        let child = tree.add(Some(parent), "TreeItem", Some(rect(30.0, 30.0, 180.0, 20.0)), Some(true));
        assert_empty(tree.visible_bounds(child));
    }

    /// A window 0,0 800×600 holding a tree 0,0 300×400 with one entry
    /// 10,10 200×20; returns the tree and the entry.
    fn tree_with_entry() -> (Tree, usize, usize) {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let list = tree.add(Some(window), "Tree", Some(rect(0.0, 0.0, 300.0, 400.0)), Some(true));
        let entry = tree.add_item(list, "TreeItem", rect(10.0, 10.0, 200.0, 20.0), true);
        (tree, list, entry)
    }

    #[test]
    fn a_nested_tree_item_below_its_parents_row_is_visible_in_full() {
        let (mut tree, _, entry) = tree_with_entry();
        let child = tree.add_item(entry, "TreeItem", rect(30.0, 30.0, 180.0, 20.0), true);
        assert_eq!(tree.visible_bounds(child), Some(rect(30.0, 30.0, 180.0, 20.0)));
    }

    #[test]
    fn a_nested_tree_item_scrolled_out_of_its_tree_is_not_visible() {
        let (mut tree, _, entry) = tree_with_entry();
        let child = tree.add_item(entry, "TreeItem", rect(30.0, 420.0, 180.0, 20.0), true);
        assert_empty(tree.visible_bounds(child));
    }

    #[test]
    fn a_notebook_page_below_its_tab_header_is_visible() {
        let (mut tree, app) = Tree::desktop_and_app();
        let window = tree.add(Some(app), "Frame", Some(rect(0.0, 0.0, 910.0, 758.0)), Some(true));
        let tabs = tree.add(Some(window), "PageTabList", Some(rect(209.0, 475.0, 684.0, 52.0)), Some(true));
        let header = tree.add_item(tabs, "TabItem", rect(216.0, 482.0, 45.0, 19.0), true);
        let content = tree.add(Some(header), "Label", Some(rect(209.0, 508.0, 684.0, 19.0)), Some(true));
        assert_eq!(tree.visible_bounds(content), Some(rect(209.0, 508.0, 684.0, 19.0)));
    }

    #[test]
    fn a_hidden_entry_leaves_nothing_of_its_children_visible() {
        let (mut tree, list, _) = tree_with_entry();
        let collapsed = tree.add_item(list, "TreeItem", rect(10.0, 30.0, 200.0, 20.0), false);
        let child = tree.add_item(collapsed, "TreeItem", rect(30.0, 50.0, 180.0, 20.0), true);
        assert_empty(tree.visible_bounds(child));
    }

    #[test]
    fn an_entry_itself_is_clipped_by_its_ancestors() {
        let (mut tree, list, _) = tree_with_entry();
        let entry = tree.add_item(list, "TreeItem", rect(250.0, 50.0, 100.0, 20.0), true);
        assert_eq!(tree.visible_bounds(entry), Some(rect(250.0, 50.0, 50.0, 20.0)));
    }

    #[test]
    fn the_root_reports_its_own_bounds() {
        let (tree, _) = Tree::desktop_and_app();
        assert_eq!(tree.visible_bounds(0), Some(rect(0.0, 0.0, 1920.0, 1080.0)));
    }

    #[test]
    fn a_partly_visible_element_is_in_view() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(50.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(is_in_view(tree.nodes[tab].as_ref()), Some(true));
    }

    #[test]
    fn an_element_larger_than_its_viewport_is_in_view() {
        let (mut tree, app) = Tree::desktop_and_app();
        let area = tree.add(Some(app), "ScrollPane", Some(rect(0.0, 0.0, 400.0, 300.0)), Some(true));
        let content = tree.add(Some(area), "Panel", Some(rect(0.0, -200.0, 400.0, 1000.0)), Some(true));
        assert_eq!(is_in_view(tree.nodes[content].as_ref()), Some(true));
    }

    #[test]
    fn an_element_scrolled_out_entirely_is_not_in_view() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(460.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(is_in_view(tree.nodes[tab].as_ref()), Some(false));
    }

    #[test]
    fn an_invisible_element_inside_the_visible_area_is_not_in_view() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(false));
        assert_eq!(is_in_view(tree.nodes[tab].as_ref()), Some(false));
    }

    #[test]
    fn an_element_without_bounds_has_no_in_view_value() {
        let (tree, app) = Tree::desktop_and_app();
        assert_eq!(is_in_view(tree.nodes[app].as_ref()), None);
    }

    #[test]
    fn a_fully_visible_element_is_activated_at_its_centre() {
        let bounds = rect(160.0, 20.0, 60.0, 30.0);
        assert_eq!(fallback_activation_point(bounds, bounds), Point::new(190.0, 35.0));
    }

    #[test]
    fn a_partly_visible_element_is_activated_in_its_visible_part() {
        let point = fallback_activation_point(rect(50.0, 20.0, 60.0, 30.0), rect(100.0, 20.0, 10.0, 30.0));
        assert_eq!(point, Point::new(105.0, 35.0));
    }

    #[test]
    fn an_element_without_a_visible_part_falls_back_to_the_centre_of_its_bounds() {
        let point = fallback_activation_point(rect(460.0, 20.0, 60.0, 30.0), rect(0.0, 0.0, 0.0, 0.0));
        assert_eq!(point, Point::new(490.0, 35.0));
    }

    #[test]
    fn one_query_shares_what_it_read_of_an_ancestor() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(true));
        let query = Evaluation::new();
        let _running = query.enter();
        assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 60.0, 30.0)));
        // The tab list shrinks while the query runs: the query keeps the area it read.
        *tree.nodes[list].bounds.lock().unwrap() = Some(rect(100.0, 20.0, 80.0, 30.0));
        assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 60.0, 30.0)));
    }

    #[test]
    fn the_next_query_reads_the_ancestors_anew() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(true));
        {
            let first = Evaluation::new();
            let _running = first.enter();
            assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 60.0, 30.0)));
        }
        *tree.nodes[list].bounds.lock().unwrap() = Some(rect(100.0, 20.0, 80.0, 30.0));
        let second = Evaluation::new();
        let _running = second.enter();
        assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 20.0, 30.0)));
    }

    #[test]
    fn a_read_outside_a_query_uses_the_current_geometry() {
        let (mut tree, list) = Tree::tab_list();
        let tab = tree.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 60.0, 30.0)));
        *tree.nodes[list].bounds.lock().unwrap() = Some(rect(100.0, 20.0, 80.0, 30.0));
        assert_eq!(tree.visible_bounds(tab), Some(rect(160.0, 20.0, 20.0, 30.0)));
    }

    #[test]
    fn a_freed_ancestor_is_never_taken_for_another_node() {
        let query = Evaluation::new();
        let _running = query.enter();
        let (mut first, list) = Tree::tab_list();
        let tab = first.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(first.visible_bounds(tab), Some(rect(160.0, 20.0, 60.0, 30.0)));
        drop(first);
        // A new tree in the same query, whose tab list leaves less visible.
        let (mut second, app) = Tree::desktop_and_app();
        let window = second.add(Some(app), "Frame", Some(rect(0.0, 0.0, 800.0, 600.0)), Some(true));
        let list = second.add(Some(window), "PageTabList", Some(rect(100.0, 20.0, 80.0, 30.0)), Some(true));
        let tab = second.add(Some(list), "PageTab", Some(rect(160.0, 20.0, 60.0, 30.0)), Some(true));
        assert_eq!(second.visible_bounds(tab), Some(rect(160.0, 20.0, 20.0, 30.0)));
    }
}
