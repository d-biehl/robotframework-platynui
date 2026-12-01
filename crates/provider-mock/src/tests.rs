use crate::factory::{self, MockProviderFactory};
use crate::provider::{self, MockProvider};
use crate::tree::{NodeSpec, StaticMockTree, install_mock_tree, reset_mock_tree};
use platynui_core::provider::{ProviderDescriptor, ProviderError, UiTreeProvider, provider_factories};
use platynui_core::types::{Point, Rect, Size};
use platynui_core::ui::attribute_names::{
    activation_target, common, element, focusable, maximizable, minimizable, movable, resizable,
};
use platynui_core::ui::contract::testkit::{
    AttributeExpectation, NodeExpectation, PatternExpectation, nodes_in_document_order, require_node,
    verify_common_attributes, verify_doc_order_keys, verify_id, verify_node,
};
use platynui_core::ui::{
    ActivatableAction, ActivatablePattern, CloseableAction, CloseablePattern, FocusableAction, FocusablePattern,
    MaximizableAction, MaximizablePattern, MinimizableAction, MinimizablePattern, MovableAction, MovablePattern,
    Namespace, PatternName, ResizableAction, ResizablePattern, ResponsiveAction, ResponsivePattern, RestorableAction,
    RestorablePattern, RuntimeId, UiAttribute, UiNode, UiValue, pattern_names,
};
use rstest::rstest;
use serial_test::serial;
use std::sync::{Arc, LazyLock, Weak};

const ELEMENT_EXPECTATIONS: [AttributeExpectation; 3] = [
    AttributeExpectation::required(Namespace::Control, element::BOUNDS),
    AttributeExpectation::required(Namespace::Control, element::IS_VISIBLE),
    AttributeExpectation::required(Namespace::Control, element::IS_ENABLED),
];

const TEXT_CONTENT_EXPECTATIONS: [AttributeExpectation; 1] =
    [AttributeExpectation::required(Namespace::Control, "Text")];

const ACTIVATION_TARGET_EXPECTATIONS: [AttributeExpectation; 1] =
    [AttributeExpectation::required(Namespace::Control, activation_target::ACTIVATION_POINT)];

const FOCUSABLE_EXPECTATIONS: [AttributeExpectation; 1] =
    [AttributeExpectation::required(Namespace::Control, focusable::IS_FOCUSED)];

const CANCEL_RUNTIME_ID: &str = "mock://button/cancel";

fn mock_provider() -> Arc<dyn UiTreeProvider> {
    reset_mock_tree();
    provider::instantiate_test_provider()
}

fn attr_bool(node: &Arc<dyn UiNode>, namespace: Namespace, name: &str) -> bool {
    node.attribute(namespace, name)
        .map(|attr| attr.value())
        .and_then(|value| match value {
            UiValue::Bool(v) => Some(v),
            UiValue::Integer(v) => Some(v != 0),
            UiValue::Number(v) => Some(v != 0.0),
            _ => None,
        })
        .unwrap_or(false)
}

fn attr_rect(node: &Arc<dyn UiNode>, namespace: Namespace, name: &str) -> Option<platynui_core::types::Rect> {
    node.attribute(namespace, name).map(|attr| attr.value()).and_then(|value| match value {
        UiValue::Rect(r) => Some(r),
        _ => None,
    })
}

fn find_by_runtime_id(node: Arc<dyn UiNode>, target: &str) -> Option<Arc<dyn UiNode>> {
    if node.runtime_id().as_str() == target {
        return Some(node);
    }
    for child in node.children() {
        if let Some(found) = find_by_runtime_id(child, target) {
            return Some(found);
        }
    }
    None
}

struct DesktopNode;

impl UiNode for DesktopNode {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }

    fn role(&self) -> &'static str {
        "Desktop"
    }

    fn name(&self) -> String {
        "Desktop".to_string()
    }

    fn runtime_id(&self) -> &RuntimeId {
        static ID: LazyLock<RuntimeId> = LazyLock::new(|| RuntimeId::from("mock://desktop"));
        &ID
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

#[rstest]
fn provider_not_auto_registered() {
    // Mock providers should NOT be auto-registered; they're only available via explicit handles
    let ids: Vec<_> = provider_factories().map(|factory| factory.descriptor().id).collect();
    assert!(!ids.contains(&factory::PROVIDER_ID), "Mock provider should not be auto-registered, found in: {ids:?}");
}

#[rstest]
#[serial]
fn custom_tree_overrides_defaults() {
    let tree = StaticMockTree::new(vec![
        NodeSpec::new(Namespace::App, "Application", "Custom App", "mock://app/custom")
            .with_pattern(pattern_names::APPLICATION)
            .with_child(
                NodeSpec::new(Namespace::Control, "Window", "Custom Window", "mock://window/custom")
                    .with_pattern(pattern_names::ELEMENT)
                    .with_child(
                        NodeSpec::new(Namespace::Control, "Button", "Launch", "mock://button/custom")
                            .with_pattern(pattern_names::ELEMENT),
                    ),
            ),
    ]);

    let guard = install_mock_tree(tree);
    let provider = MockProvider::new(MockProviderFactory::descriptor_static());
    drop(guard);
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let mut roots = provider.get_nodes(Arc::clone(&desktop)).expect("custom tree root").collect::<Vec<_>>();

    assert_eq!(roots.len(), 1);
    let app = roots.pop().unwrap();
    assert_eq!(app.runtime_id().as_str(), "mock://app/custom");
}

/// The mock is the one provider that keys its nodes for document order; the
/// keys have to follow document order through its whole tree.
#[rstest]
#[serial]
fn document_order_keys_follow_document_order() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let roots: Vec<Arc<dyn UiNode>> = provider.get_nodes(Arc::clone(&desktop)).unwrap().collect();

    let nodes = nodes_in_document_order(roots, 10_000);
    assert!(nodes.iter().any(|node| node.doc_order_key().is_some()), "the mock keys its nodes");
    let issues = verify_doc_order_keys(&nodes);

    assert!(issues.is_empty(), "document-order keys against document order: {issues:?}");
}

#[rstest]
#[serial]
fn root_application_is_returned_with_parent() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let mut roots = provider.get_nodes(Arc::clone(&desktop)).unwrap().collect::<Vec<_>>();
    assert!(!roots.is_empty());
    let app = roots.remove(0);
    assert_eq!(app.namespace(), Namespace::App);
    assert_eq!(app.runtime_id().as_str(), factory::APP_RUNTIME_ID);
    let parent = app.parent().and_then(|weak| weak.upgrade()).expect("desktop parent");
    assert_eq!(parent.runtime_id().as_str(), desktop.runtime_id().as_str());
}

#[rstest]
#[serial]
fn contract_expectations_for_button_hold() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");

    let button =
        find_by_runtime_id(Arc::clone(&window), factory::BUTTON_RUNTIME_ID).expect("button reachable in mock tree");

    let expectations = NodeExpectation::default()
        .with_pattern(PatternExpectation::new(PatternName::from(pattern_names::ELEMENT), &ELEMENT_EXPECTATIONS))
        .with_pattern(PatternExpectation::new(
            PatternName::from(pattern_names::TEXT_CONTENT),
            &TEXT_CONTENT_EXPECTATIONS,
        ))
        .with_pattern(PatternExpectation::new(
            PatternName::from(pattern_names::ACTIVATION_TARGET),
            &ACTIVATION_TARGET_EXPECTATIONS,
        ))
        .with_pattern(PatternExpectation::new(PatternName::from(pattern_names::FOCUSABLE), &FOCUSABLE_EXPECTATIONS));

    require_node(button.as_ref(), &expectations).expect("button contract satisfied");
    let issues = verify_node(button.as_ref(), &expectations);
    assert!(issues.is_empty(), "contract issues: {issues:?}");

    // The pattern-independent half of the contract, checked against a provider
    // that is known to conform — this is what pins the shared expectation.
    let issues = verify_common_attributes(button.as_ref());
    assert!(issues.is_empty(), "common attribute issues: {issues:?}");

    // The `Id` through every read, the application node included.
    for node in [&app, &window, &button] {
        let issues = verify_id(node.as_ref());
        assert!(issues.is_empty(), "{}: Id issues: {issues:?}", node.runtime_id().as_str());
    }
}

#[rstest]
#[serial]
fn rect_aliases_absent_and_base_present() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");

    let mut names = window.attributes().map(|attr| attr.name().to_owned()).collect::<Vec<_>>();
    names.sort();
    // Derived aliases must NOT be provided by the provider anymore.
    assert!(!names.contains(&"Bounds.X".to_owned()));
    assert!(!names.contains(&"Bounds.Y".to_owned()));
    assert!(!names.contains(&"Bounds.Width".to_owned()));
    assert!(!names.contains(&"Bounds.Height".to_owned()));
    // The base attribute remains present.
    assert!(names.contains(&element::BOUNDS.to_owned()));
}

#[rstest]
#[serial]
fn window_surface_pattern_is_exposed() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");

    let patterns = window.supported_patterns();
    assert!(patterns.contains(&PatternName::from(pattern_names::ACTIVATABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::MINIMIZABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::MAXIMIZABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::RESTORABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::CLOSEABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::MOVABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::RESIZABLE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::RESPONSIVE)));
    assert!(patterns.contains(&PatternName::from(pattern_names::FOCUSABLE)));

    let responsive = window.pattern::<ResponsiveAction>().expect("responsive pattern registered");
    assert!(responsive.accepts_user_input().unwrap().is_some());

    let focus_pattern = window.pattern::<FocusableAction>().expect("window focusable pattern available");
    focus_pattern.focus().expect("focusing window succeeds");
    let focused_attr = window.attribute(Namespace::Control, focusable::IS_FOCUSED).expect("focus attribute present");
    assert_eq!(focused_attr.value(), UiValue::from(true));
}

#[rstest]
#[serial]
// Bounds are set verbatim and read back, so exact equality is what the test means.
#[allow(clippy::float_cmp)]
fn window_surface_actions_update_state() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");

    let activatable_pat = window.pattern::<ActivatableAction>().expect("activatable pattern registered");
    let minimizable_pat = window.pattern::<MinimizableAction>().expect("minimizable pattern registered");
    let maximizable_pat = window.pattern::<MaximizableAction>().expect("maximizable pattern registered");
    let restorable_pat = window.pattern::<RestorableAction>().expect("restorable pattern registered");
    let closeable_pat = window.pattern::<CloseableAction>().expect("closeable pattern registered");
    let movable_pat = window.pattern::<MovableAction>().expect("movable pattern registered");
    let resizable_pat = window.pattern::<ResizableAction>().expect("resizable pattern registered");
    let responsive_pat = window.pattern::<ResponsiveAction>().expect("responsive pattern registered");

    activatable_pat.activate().expect("activate succeeds");
    assert!(attr_bool(&window, Namespace::Control, focusable::IS_FOCUSED));

    assert!(!attr_bool(&window, Namespace::Control, minimizable::IS_MINIMIZED));
    assert!(attr_bool(&window, Namespace::Control, movable::CAN_MOVE));
    assert!(attr_bool(&window, Namespace::Control, resizable::CAN_RESIZE));
    assert_eq!(responsive_pat.accepts_user_input().unwrap(), Some(true));

    minimizable_pat.minimize().expect("minimize succeeds");
    assert!(attr_bool(&window, Namespace::Control, minimizable::IS_MINIMIZED));
    assert_eq!(responsive_pat.accepts_user_input().unwrap(), Some(false));
    assert!(!attr_bool(&window, Namespace::Control, focusable::IS_FOCUSED));

    restorable_pat.restore().expect("restore succeeds");
    assert!(!attr_bool(&window, Namespace::Control, minimizable::IS_MINIMIZED));
    assert_eq!(responsive_pat.accepts_user_input().unwrap(), Some(true));
    assert!(attr_bool(&window, Namespace::Control, focusable::IS_FOCUSED));

    maximizable_pat.maximize().expect("maximize succeeds");
    assert!(attr_bool(&window, Namespace::Control, maximizable::IS_MAXIMIZED));

    movable_pat.move_to(Point::new(240.0, 260.0)).expect("move succeeds");
    let r = attr_rect(&window, Namespace::Control, element::BOUNDS).expect("bounds present");
    assert_eq!(r.x(), 240.0);
    assert_eq!(r.y(), 260.0);

    resizable_pat.resize(Size::new(820.0, 610.0)).expect("resize succeeds");
    let r = attr_rect(&window, Namespace::Control, element::BOUNDS).expect("bounds present");
    assert_eq!(r.width(), 820.0);
    assert_eq!(r.height(), 610.0);

    closeable_pat.close().expect("close succeeds");
    assert!(!attr_bool(&window, Namespace::Control, focusable::IS_FOCUSED));
}

#[rstest]
#[serial]
fn activation_brings_a_window_back_in_the_state_it_was_minimized_from() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");

    let activatable = window.pattern::<ActivatableAction>().expect("activatable pattern registered");
    let minimizable = window.pattern::<MinimizableAction>().expect("minimizable pattern registered");
    let maximizable = window.pattern::<MaximizableAction>().expect("maximizable pattern registered");
    let restorable = window.pattern::<RestorableAction>().expect("restorable pattern registered");
    let minimized = || attr_bool(&window, Namespace::Control, minimizable::IS_MINIMIZED);
    let maximized = || attr_bool(&window, Namespace::Control, maximizable::IS_MAXIMIZED);

    // Minimized from maximized: reported as minimized only, activation brings it back maximized.
    // Minimizing an already minimized window must not lose the remembered state.
    maximizable.maximize().expect("maximize succeeds");
    minimizable.minimize().expect("minimize succeeds");
    minimizable.minimize().expect("minimizing again succeeds");
    assert!(minimized() && !maximized());
    activatable.activate().expect("activate succeeds");
    assert!(!minimized() && maximized());

    // Restoring a window minimized from maximized brings it back normal, and a later
    // minimize/activate cycle does not resurrect the old maximized state.
    minimizable.minimize().expect("minimize succeeds");
    restorable.restore().expect("restore succeeds");
    assert!(!minimized() && !maximized());
    minimizable.minimize().expect("minimize succeeds");
    activatable.activate().expect("activate succeeds");
    assert!(!minimized() && !maximized());

    // Maximizing a window minimized from the normal state brings it back maximized.
    minimizable.minimize().expect("minimize succeeds");
    maximizable.maximize().expect("maximize succeeds");
    assert!(!minimized() && maximized());
}

#[rstest]
#[serial]
// The activation point is parsed verbatim from the XML, so exact equality is what the test means.
#[allow(clippy::float_cmp)]
fn activation_point_aliases_absent_and_value_ok() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");
    let button = find_by_runtime_id(window, factory::BUTTON_RUNTIME_ID).expect("mock ok button present");

    let activation_point = button
        .attributes()
        .find(|attr| attr.name() == activation_target::ACTIVATION_POINT)
        .expect("activation point exists")
        .value();

    assert!(matches!(activation_point, UiValue::Point(Point { .. })));

    // Provider no longer returns aliases, only the base value
    let has_alias = button.attributes().any(|attr| attr.name().starts_with("ActivationPoint."));
    assert!(!has_alias);
    // Base value matches the coordinates set in the XML (OK button: 200,636)
    match activation_point {
        UiValue::Point(p) => {
            assert_eq!(p.x(), 200.0);
            assert_eq!(p.y(), 636.0);
        }
        other => panic!("expected ActivationPoint as Point, got {other:?}"),
    }
}

#[rstest]
#[serial]
fn focusable_pattern_switches_focus() {
    let provider = mock_provider();
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let app = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let mut windows = provider.get_nodes(Arc::clone(&app)).unwrap();
    let window =
        windows.find(|node| node.runtime_id().as_str() == factory::WINDOW_RUNTIME_ID).expect("main window present");

    let button = find_by_runtime_id(window.clone(), factory::BUTTON_RUNTIME_ID).expect("ok button present");
    let cancel = find_by_runtime_id(window, CANCEL_RUNTIME_ID).expect("cancel button present");

    let focus_attr = button.attribute(Namespace::Control, focusable::IS_FOCUSED).expect("focus attribute present");
    assert_eq!(focus_attr.value(), UiValue::from(true));

    let focusable_action = button.pattern::<FocusableAction>().expect("focusable pattern available on ok button");
    focusable_action.focus().expect("focus action succeeds");

    let focused_value =
        button.attribute(Namespace::Control, focusable::IS_FOCUSED).expect("focus attribute after focus").value();
    assert_eq!(focused_value, UiValue::from(true));

    let cancel_action = cancel.pattern::<FocusableAction>().expect("focusable pattern available on cancel button");
    cancel_action.focus().expect("focus action on cancel succeeds");

    let button_focus = button
        .attribute(Namespace::Control, focusable::IS_FOCUSED)
        .expect("ok button attribute after cancel focus")
        .value();
    let cancel_focus =
        cancel.attribute(Namespace::Control, focusable::IS_FOCUSED).expect("cancel attribute after focus").value();

    assert_eq!(button_focus, UiValue::from(false));
    assert_eq!(cancel_focus, UiValue::from(true));
}

// ---------------------------------------------------------------------------
//  Description attribute (control:Description)
// ---------------------------------------------------------------------------

#[rstest]
#[serial]
fn mock_node_with_description_is_queryable() {
    let window = NodeSpec::new(Namespace::Control, "Window", "W", "mock://desc/window").with_child(
        NodeSpec::new(Namespace::Control, "Button", "OK", "mock://desc/button").with_description("Demo description"),
    );
    let guard = install_mock_tree(StaticMockTree::new(vec![window]));
    let provider = MockProvider::new(MockProviderFactory::descriptor_static());
    drop(guard);
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let root = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let button = find_by_runtime_id(root, "mock://desc/button").expect("button present");

    let attr = button.attribute(Namespace::Control, common::DESCRIPTION).expect("Description attribute present");
    assert_eq!(attr.value(), UiValue::from("Demo description".to_owned()));
    assert_eq!(button.description(), Some("Demo description".to_owned()));
}

#[rstest]
#[serial]
fn mock_node_without_description_omits_attribute() {
    let window = NodeSpec::new(Namespace::Control, "Window", "W", "mock://desc/window").with_child(NodeSpec::new(
        Namespace::Control,
        "Button",
        "OK",
        "mock://desc/button",
    ));
    let guard = install_mock_tree(StaticMockTree::new(vec![window]));
    let provider = MockProvider::new(MockProviderFactory::descriptor_static());
    drop(guard);
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    let root = provider.get_nodes(Arc::clone(&desktop)).unwrap().next().unwrap();
    let button = find_by_runtime_id(root, "mock://desc/button").expect("button present");

    assert!(button.attribute(Namespace::Control, common::DESCRIPTION).is_none());
    assert!(!button.attributes().any(|attr| attr.name() == common::DESCRIPTION));
    assert_eq!(button.description(), None);
}

// ---------------------------------------------------------------------------
//  Hit-test (element_at_point)
// ---------------------------------------------------------------------------

/// Build a mock provider from an explicit set of root specs (with bounds).
fn provider_from_roots(roots: Vec<NodeSpec>) -> MockProvider {
    let guard = install_mock_tree(StaticMockTree::new(roots));
    let provider = MockProvider::new(MockProviderFactory::descriptor_static());
    drop(guard);
    provider
}

fn with_bounds(spec: NodeSpec, rect: Rect) -> NodeSpec {
    spec.with_attribute((Namespace::Control, element::BOUNDS, UiValue::Rect(rect)))
}

#[rstest]
#[serial]
fn hit_test_returns_deepest_node() {
    let window = with_bounds(
        NodeSpec::new(Namespace::Control, "Window", "W", "mock://ht/window"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    )
    .with_child(with_bounds(
        NodeSpec::new(Namespace::Control, "Button", "B", "mock://ht/button"),
        Rect::new(10.0, 10.0, 20.0, 20.0),
    ));
    let provider = provider_from_roots(vec![window]);

    let hit = provider.element_at_point(Point::new(15.0, 15.0)).expect("supported").expect("hit");
    assert_eq!(hit.runtime_id().as_str(), "mock://ht/button", "point inside child resolves to the child");

    let hit = provider.element_at_point(Point::new(60.0, 60.0)).expect("supported").expect("hit");
    assert_eq!(
        hit.runtime_id().as_str(),
        "mock://ht/window",
        "point inside window but outside child resolves to window"
    );
}

#[rstest]
#[serial]
fn hit_test_overlapping_siblings_topmost_wins() {
    // Two overlapping siblings; the later-declared one is on top.
    let window = with_bounds(
        NodeSpec::new(Namespace::Control, "Window", "W", "mock://ht/window"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    )
    .with_child(with_bounds(
        NodeSpec::new(Namespace::Control, "Pane", "under", "mock://ht/under"),
        Rect::new(10.0, 10.0, 40.0, 40.0),
    ))
    .with_child(with_bounds(
        NodeSpec::new(Namespace::Control, "Pane", "over", "mock://ht/over"),
        Rect::new(20.0, 20.0, 40.0, 40.0),
    ));
    let provider = provider_from_roots(vec![window]);

    let hit = provider.element_at_point(Point::new(30.0, 30.0)).expect("supported").expect("hit");
    assert_eq!(hit.runtime_id().as_str(), "mock://ht/over", "the later-declared (topmost) sibling wins in the overlap");
}

/// A node of the default mock tree, reached through the provider like a client does.
fn default_tree_node(provider: &Arc<dyn UiTreeProvider>, runtime_id: &str) -> Arc<dyn UiNode> {
    let desktop: Arc<dyn UiNode> = Arc::new(DesktopNode);
    provider
        .get_nodes(desktop)
        .unwrap()
        .find_map(|app| find_by_runtime_id(app, runtime_id))
        .unwrap_or_else(|| panic!("{runtime_id} reachable in the mock tree"))
}

#[rstest]
#[serial]
fn tabs_report_the_part_of_them_their_tab_list_shows() {
    let provider = mock_provider();
    let visible = default_tree_node(&provider, "mock://tabs/visible");
    let clipped = default_tree_node(&provider, "mock://tabs/clipped");
    let scrolled_out = default_tree_node(&provider, "mock://tabs/scrolled-out");

    assert_eq!(
        attr_rect(&visible, Namespace::Control, element::VISIBLE_BOUNDS),
        Some(Rect::new(150.0, 675.0, 80.0, 30.0))
    );
    assert!(attr_bool(&visible, Namespace::Control, element::IS_IN_VIEW));
    assert_eq!(
        attr_rect(&clipped, Namespace::Control, element::VISIBLE_BOUNDS),
        Some(Rect::new(300.0, 675.0, 40.0, 30.0))
    );
    assert!(attr_bool(&clipped, Namespace::Control, element::IS_IN_VIEW));
    let gone = attr_rect(&scrolled_out, Namespace::Control, element::VISIBLE_BOUNDS).expect("visible bounds reported");
    assert!(gone.is_empty(), "a tab scrolled out entirely shows nothing, got {gone:?}");
    assert!(!attr_bool(&scrolled_out, Namespace::Control, element::IS_IN_VIEW));
}

#[rstest]
#[serial]
fn a_hidden_tab_list_leaves_nothing_of_its_tab_visible() {
    let provider = mock_provider();
    let tab = default_tree_node(&provider, "mock://tabs/hidden/tab");

    let bounds = attr_rect(&tab, Namespace::Control, element::VISIBLE_BOUNDS).expect("visible bounds reported");
    assert!(bounds.is_empty(), "expected empty visible bounds, got {bounds:?}");
    assert!(!attr_bool(&tab, Namespace::Control, element::IS_IN_VIEW));
}

#[rstest]
#[serial]
fn hit_test_returns_a_clipped_tab_in_its_visible_part() {
    let provider = mock_provider();

    let hit = provider.element_at_point(Point::new(320.0, 690.0)).expect("supported").expect("hit");

    assert_eq!(hit.runtime_id().as_str(), "mock://tabs/clipped");
}

#[rstest]
#[serial]
fn hit_test_skips_hidden_node() {
    // A child whose bounds contain the point but which is hidden
    // (Control:IsVisible = false) must not be returned; the resolver falls
    // through to the visible ancestor.
    let window = with_bounds(
        NodeSpec::new(Namespace::Control, "Window", "W", "mock://ht/window"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    )
    .with_child(
        with_bounds(
            NodeSpec::new(Namespace::Control, "Button", "hidden", "mock://ht/hidden"),
            Rect::new(10.0, 10.0, 20.0, 20.0),
        )
        .with_attribute((Namespace::Control, element::IS_VISIBLE, UiValue::from(false))),
    );
    let provider = provider_from_roots(vec![window]);

    let hit = provider.element_at_point(Point::new(15.0, 15.0)).expect("supported").expect("hit");
    assert_eq!(
        hit.runtime_id().as_str(),
        "mock://ht/window",
        "a hidden node containing the point is skipped; the visible ancestor wins"
    );
}

#[rstest]
#[serial]
fn hit_test_hidden_topmost_falls_through_to_visible_beneath() {
    // The topmost (later-declared) sibling covers the point but is hidden, so
    // the visible sibling beneath it wins instead.
    let window = with_bounds(
        NodeSpec::new(Namespace::Control, "Window", "W", "mock://ht/window"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    )
    .with_child(with_bounds(
        NodeSpec::new(Namespace::Control, "Pane", "under", "mock://ht/under"),
        Rect::new(10.0, 10.0, 40.0, 40.0),
    ))
    .with_child(
        with_bounds(
            NodeSpec::new(Namespace::Control, "Pane", "over-hidden", "mock://ht/over-hidden"),
            Rect::new(20.0, 20.0, 40.0, 40.0),
        )
        .with_attribute((Namespace::Control, element::IS_VISIBLE, UiValue::from(false))),
    );
    let provider = provider_from_roots(vec![window]);

    let hit = provider.element_at_point(Point::new(30.0, 30.0)).expect("supported").expect("hit");
    assert_eq!(
        hit.runtime_id().as_str(),
        "mock://ht/under",
        "the hidden topmost sibling is skipped; the visible sibling beneath wins"
    );
}

#[rstest]
#[serial]
fn hit_test_miss_returns_none() {
    let window = with_bounds(
        NodeSpec::new(Namespace::Control, "Window", "W", "mock://ht/window"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    );
    let provider = provider_from_roots(vec![window]);

    let result = provider.element_at_point(Point::new(500.0, 500.0)).expect("supported");
    assert!(result.is_none(), "a point outside all bounds resolves to nothing");
}

#[rstest]
#[serial]
fn hit_test_unsupported_default_is_detectable() {
    // A provider that does not override element_at_point reports it as unsupported.
    struct NoHitTestProvider;
    impl UiTreeProvider for NoHitTestProvider {
        fn descriptor(&self) -> &ProviderDescriptor {
            MockProviderFactory::descriptor_static()
        }
        fn get_nodes(
            &self,
            _parent: Arc<dyn UiNode>,
        ) -> Result<Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send>, ProviderError> {
            Ok(Box::new(std::iter::empty()))
        }
    }

    let provider = NoHitTestProvider;
    match provider.element_at_point(Point::new(1.0, 1.0)) {
        Err(ProviderError::UnsupportedOperation { operation: "element_at_point", .. }) => {}
        Ok(_) => panic!("default hit-test must not report a hit or miss"),
        Err(other) => panic!("unsupported must be a distinct, detectable signal, got: {other:?}"),
    }
}
