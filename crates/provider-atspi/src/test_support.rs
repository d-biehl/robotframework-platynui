//! Stand-ins shared by the unit tests of several modules.

use platynui_core::ui::{Namespace, PatternName, RuntimeId, UiAttribute, UiNode};
use std::sync::{Arc, LazyLock, Weak};

/// The node a stub window manager is handed to look a window up. It answers
/// nothing but its identity, which is all a stub needs.
pub(crate) struct StubNode;

static STUB_RUNTIME_ID: LazyLock<RuntimeId> = LazyLock::new(|| RuntimeId::from("stub"));

impl UiNode for StubNode {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }
    fn role(&self) -> &'static str {
        "Frame"
    }
    fn name(&self) -> String {
        "Sidecar App".into()
    }
    fn runtime_id(&self) -> &RuntimeId {
        &STUB_RUNTIME_ID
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
