use platynui_core::ui::attribute_names::common;
use platynui_core::ui::{
    Namespace, PatternName, PatternRegistry, RuntimeId, UiAttribute, UiNode, UiPattern, UiValue,
    supported_patterns_value,
};
use std::sync::{Arc, Mutex, Weak};

pub(crate) struct MockNode {
    namespace: Namespace,
    role: String,
    name: String,
    runtime_id: RuntimeId,
    attributes: Vec<Arc<dyn UiAttribute>>,
    runtime_patterns: PatternRegistry,
    declared_patterns: Vec<PatternName>,
    order_key: Option<u64>,
    parent: Mutex<Option<Weak<dyn UiNode>>>,
    children: Mutex<Vec<Arc<MockNode>>>,
    /// This node, for the attributes it derives from its place in the tree.
    self_weak: Weak<MockNode>,
}

pub(crate) struct NodePatternContext {
    pub runtime_patterns: PatternRegistry,
    pub declared_patterns: Vec<PatternName>,
    pub order_key: Option<u64>,
}

impl MockNode {
    pub(crate) fn new(
        namespace: Namespace,
        role: impl Into<String>,
        name: impl Into<String>,
        runtime_id: &str,
        technology: &str,
        mut additional_attributes: Vec<Arc<dyn UiAttribute>>,
        pattern_context: NodePatternContext,
    ) -> Arc<Self> {
        let runtime_id = RuntimeId::from(runtime_id);
        let role_string = role.into();
        let name_string = name.into();
        let mut attributes = vec![
            attr(namespace, common::ROLE, UiValue::from(role_string.clone())),
            attr(namespace, common::NAME, UiValue::from(name_string.clone())),
            attr(namespace, common::RUNTIME_ID, UiValue::from(runtime_id.as_str().to_owned())),
            attr(namespace, common::TECHNOLOGY, UiValue::from(technology.to_owned())),
        ];

        let NodePatternContext { runtime_patterns, declared_patterns, order_key } = pattern_context;
        attributes.append(&mut additional_attributes);

        Arc::new_cyclic(|self_weak| Self {
            namespace,
            role: role_string,
            name: name_string,
            runtime_id,
            attributes,
            runtime_patterns,
            declared_patterns,
            order_key,
            parent: Mutex::new(None),
            children: Mutex::new(Vec::new()),
            self_weak: self_weak.clone(),
        })
    }

    /// `VisibleBounds` and `IsInView` computed from the tree like a real
    /// provider does (spec `element-visible-area`), for a node with
    /// `Control:Bounds` whose fixture does not declare them itself. They are
    /// computed when read, so they follow the tree as it is at that moment.
    fn derived_visibility_attributes(&self) -> Vec<Arc<dyn UiAttribute>> {
        use platynui_core::ui::attribute_names::element;
        let declared = |name: &str| {
            self.attributes.iter().any(|attr| attr.namespace() == Namespace::Control && attr.name() == name)
        };
        if !declared(element::BOUNDS) {
            return Vec::new();
        }
        let mut derived: Vec<Arc<dyn UiAttribute>> = Vec::new();
        if !declared(element::VISIBLE_BOUNDS) {
            derived.push(Arc::new(DerivedVisibility { node: self.self_weak.clone(), kind: Visibility::Bounds }));
        }
        if !declared(element::IS_IN_VIEW) {
            derived.push(Arc::new(DerivedVisibility { node: self.self_weak.clone(), kind: Visibility::InView }));
        }
        derived
    }

    pub(crate) fn children_snapshot(&self) -> Vec<Arc<MockNode>> {
        self.children.lock().unwrap().clone()
    }

    /// The node's screen bounds from its `Control:Bounds` attribute, if present.
    pub(crate) fn bounds(&self) -> Option<platynui_core::types::Rect> {
        use platynui_core::ui::attribute_names::element;
        self.attribute(Namespace::Control, element::BOUNDS).and_then(|attr| match attr.value() {
            UiValue::Rect(rect) => Some(rect),
            _ => None,
        })
    }

    /// Whether this node may be *selected* as a hit-test result. Excluded when
    /// it explicitly reports `Control:IsVisible` (or `Control:IsInView`) as
    /// false, so a laid-out but hidden node is never returned even if its bounds
    /// contain the point. Mirrors the AT-SPI provider's pickability gate.
    pub(crate) fn is_pickable(&self) -> bool {
        use platynui_core::ui::attribute_names::element;
        let is_false = |name| {
            matches!(self.attribute(Namespace::Control, name).map(|attr| attr.value()), Some(UiValue::Bool(false)))
        };
        !is_false(element::IS_VISIBLE) && !is_false(element::IS_IN_VIEW)
    }

    pub(crate) fn set_parent(&self, parent: &Arc<dyn UiNode>) {
        *self.parent.lock().unwrap() = Some(Arc::downgrade(parent));
    }

    pub(crate) fn add_child(parent: &Arc<Self>, child: Arc<Self>) {
        let parent_clone = Arc::clone(parent);
        let parent_trait: Arc<dyn UiNode> = parent_clone;
        child.set_parent(&parent_trait);
        parent.children.lock().unwrap().push(child);
    }
}

impl UiNode for MockNode {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn role(&self) -> &str {
        &self.role
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn runtime_id(&self) -> &RuntimeId {
        &self.runtime_id
    }

    fn description(&self) -> Option<String> {
        match self.attribute(self.namespace, common::DESCRIPTION).map(|attr| attr.value()) {
            Some(UiValue::String(value)) if !value.is_empty() => Some(value),
            _ => None,
        }
    }

    fn parent(&self) -> Option<Weak<dyn UiNode>> {
        self.parent.lock().unwrap().clone()
    }

    fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
        let snapshot = self.children.lock().unwrap().clone();
        Box::new(snapshot.into_iter().map(|child| -> Arc<dyn UiNode> { child }))
    }

    fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
        let mut attributes = self.attributes.clone();
        attributes.extend(self.derived_visibility_attributes());
        let patterns = self.supported_patterns();
        attributes.push(attr(self.namespace, common::SUPPORTED_PATTERNS, supported_patterns_value(&patterns)));
        Box::new(attributes.into_iter())
    }

    fn supported_patterns(&self) -> Vec<PatternName> {
        let mut patterns = self.declared_patterns.clone();
        for id in self.runtime_patterns.supported() {
            if !patterns.contains(&id) {
                patterns.push(id);
            }
        }
        patterns
    }

    fn pattern_by_name(&self, pattern: &PatternName) -> Option<Arc<dyn UiPattern>> {
        self.runtime_patterns.get(pattern)
    }

    fn doc_order_key(&self) -> Option<u64> {
        self.order_key
    }

    fn invalidate(&self) {}
}

#[derive(Clone)]
struct StaticAttribute {
    namespace: Namespace,
    name: String,
    value: UiValue,
}

impl UiAttribute for StaticAttribute {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn value(&self) -> UiValue {
        self.value.clone()
    }
}

pub(crate) fn attr(namespace: Namespace, name: impl Into<String>, value: UiValue) -> Arc<dyn UiAttribute> {
    Arc::new(StaticAttribute { namespace, name: name.into(), value })
}

/// Which visibility value a [`DerivedVisibility`] reports.
#[derive(Clone, Copy)]
enum Visibility {
    Bounds,
    InView,
}

/// `Control:VisibleBounds` or `Control:IsInView` of a mock node, computed by
/// the shared core function when the value is read.
struct DerivedVisibility {
    node: Weak<MockNode>,
    kind: Visibility,
}

impl UiAttribute for DerivedVisibility {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }

    fn name(&self) -> &'static str {
        use platynui_core::ui::attribute_names::element;
        match self.kind {
            Visibility::Bounds => element::VISIBLE_BOUNDS,
            Visibility::InView => element::IS_IN_VIEW,
        }
    }

    fn value(&self) -> UiValue {
        let Some(node) = self.node.upgrade() else {
            return match self.kind {
                Visibility::Bounds => UiValue::Rect(platynui_core::ui::visible_area::empty_rect()),
                Visibility::InView => UiValue::from(false),
            };
        };
        match self.kind {
            Visibility::Bounds => platynui_core::ui::visible_bounds(node.as_ref()).map_or(UiValue::Null, UiValue::Rect),
            Visibility::InView => UiValue::from(platynui_core::ui::is_in_view(node.as_ref()).unwrap_or(false)),
        }
    }
}
