use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use platynui_core::diagnostics::{Episode, Transitions};
use platynui_core::platform::{DesktopInfo, DesktopInfoProvider, MonitorInfo};
use platynui_core::provider::UiTreeProvider;
use platynui_core::ui::attribute_names;
use platynui_core::ui::{
    DESKTOP_RUNTIME_ID, Namespace, PatternName, RuntimeId, UiAttribute, UiNode, UiValue, pattern_names,
    supported_patterns_value,
};

pub(super) struct DesktopNode {
    source: Arc<DesktopSource>,
    name: String,
    runtime_id: RuntimeId,
    attributes: Vec<Arc<dyn UiAttribute>>,
    supported: Vec<PatternName>,
    providers: Vec<Arc<dyn UiTreeProvider>>,
    /// Providers whose listing of top-level elements is failing, keyed by
    /// provider id; an episode ends when the provider lists them again.
    failures: Arc<Transitions<String>>,
    self_weak: OnceLock<Weak<dyn UiNode>>,
}

impl DesktopNode {
    /// The desktop element, starting from `info`. With a `provider`, its geometry is read from
    /// the platform each time it is needed (design D4); without one (the fallback desktop), `info`
    /// stays as it is. The element does not keep the provider alive: once the runtime has shut
    /// its platform down, the last info read stays.
    pub(super) fn new(
        info: DesktopInfo,
        provider: Option<&Arc<dyn DesktopInfoProvider>>,
        providers: Vec<Arc<dyn UiTreeProvider>>,
    ) -> Arc<Self> {
        let mut info = info;
        info.runtime_id = RuntimeId::from(DESKTOP_RUNTIME_ID);
        let namespace = Namespace::Control;
        let mut attributes: Vec<Arc<dyn UiAttribute>> = Vec::new();
        let supported = vec![PatternName::from(pattern_names::DESKTOP)];
        let source = Arc::new(DesktopSource { provider: provider.map(Arc::downgrade), last: Mutex::new(info.clone()) });
        let geometry = |name: &str, read: fn(&DesktopInfo) -> UiValue| -> Arc<dyn UiAttribute> {
            Arc::new(GeometryAttribute { namespace, name: name.to_owned(), source: Arc::clone(&source), read })
        };

        attributes.push(attr(namespace, attribute_names::common::ROLE, UiValue::from("Desktop")));
        attributes.push(attr(namespace, attribute_names::common::NAME, UiValue::from(info.name.clone())));
        attributes.push(attr(
            namespace,
            attribute_names::common::RUNTIME_ID,
            UiValue::from(info.runtime_id.as_str().to_owned()),
        ));
        attributes.push(attr(
            namespace,
            attribute_names::common::TECHNOLOGY,
            UiValue::from(info.technology.as_str().to_owned()),
        ));
        attributes.push(attr(
            namespace,
            attribute_names::common::SUPPORTED_PATTERNS,
            supported_patterns_value(&supported),
        ));

        attributes.push(geometry(attribute_names::element::BOUNDS, |info| UiValue::from(info.bounds)));
        attributes.push(attr(namespace, attribute_names::element::IS_VISIBLE, UiValue::from(true)));
        attributes.push(attr(namespace, attribute_names::element::IS_ENABLED, UiValue::from(true)));
        attributes.push(attr(namespace, attribute_names::element::IS_IN_VIEW, UiValue::from(true)));
        // The desktop is the root of the visible area: all of it can be seen.
        attributes.push(geometry(attribute_names::element::VISIBLE_BOUNDS, |info| UiValue::from(info.bounds)));

        attributes.push(geometry(attribute_names::desktop::DISPLAY_COUNT, |info| {
            // The display count is a `Vec` length (at most `isize::MAX`), so it always fits in i64.
            #[allow(clippy::cast_possible_wrap)]
            let display_count = info.display_count() as i64;
            UiValue::from(display_count)
        }));
        attributes.push(attr(namespace, attribute_names::desktop::OS_NAME, UiValue::from(info.os_name.clone())));
        attributes.push(attr(namespace, attribute_names::desktop::OS_VERSION, UiValue::from(info.os_version.clone())));
        attributes.push(geometry(attribute_names::desktop::MONITORS, |info| {
            UiValue::Array(info.monitors.iter().map(monitor_to_value).collect())
        }));

        Arc::new(Self {
            source,
            name: info.name,
            runtime_id: info.runtime_id,
            attributes,
            supported,
            providers,
            failures: Arc::new(Transitions::new()),
            self_weak: OnceLock::new(),
        })
    }

    /// The desktop info as the platform reports it now; the last known info when the read fails.
    pub(super) fn info(&self) -> DesktopInfo {
        self.source.read()
    }

    pub(super) fn as_ui_node(self: &Arc<Self>) -> Arc<dyn UiNode> {
        Arc::clone(self) as Arc<dyn UiNode>
    }

    pub(super) fn init_self(this: &Arc<Self>) {
        let arc: Arc<dyn UiNode> = this.clone();
        let _ = this.self_weak.set(Arc::downgrade(&arc));
    }

    // children are provided on-demand from providers; no replacement snapshot
}

impl UiNode for DesktopNode {
    fn namespace(&self) -> Namespace {
        Namespace::Control
    }

    fn role(&self) -> &'static str {
        "Desktop"
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn runtime_id(&self) -> &RuntimeId {
        &self.runtime_id
    }

    fn parent(&self) -> Option<std::sync::Weak<dyn UiNode>> {
        None
    }

    fn has_children(&self) -> bool {
        !self.providers.is_empty()
    }

    fn children(&self) -> Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send + 'static> {
        struct DesktopChildrenIter {
            providers: Vec<Arc<dyn UiTreeProvider>>,
            failures: Arc<Transitions<String>>,
            idx: usize,
            parent: Arc<dyn UiNode>,
            current: Option<Box<dyn Iterator<Item = Arc<dyn UiNode>> + Send>>,
        }
        impl Iterator for DesktopChildrenIter {
            type Item = Arc<dyn UiNode>;
            fn next(&mut self) -> Option<Self::Item> {
                loop {
                    if let Some(it) = self.current.as_mut() {
                        if let Some(next) = it.next() {
                            return Some(next);
                        }
                        self.current = None;
                    }
                    if self.idx >= self.providers.len() {
                        return None;
                    }
                    let prov = &self.providers[self.idx];
                    self.idx += 1;
                    let provider = prov.descriptor().id;
                    match prov.get_nodes(Arc::clone(&self.parent)) {
                        Ok(iter) => {
                            if self.failures.recovered(provider) {
                                tracing::debug!(provider, "provider lists its top-level elements again");
                            }
                            self.current = Some(iter);
                        }
                        // Swallowed here, so reported here: once per episode.
                        Err(err) => match self.failures.failed(provider) {
                            Episode::Started => tracing::error!(
                                provider,
                                error = %err,
                                "provider failed to list its top-level elements; its elements are missing from query results"
                            ),
                            Episode::Continuing => tracing::debug!(
                                provider,
                                error = %err,
                                "provider still fails to list its top-level elements"
                            ),
                        },
                    }
                }
            }
        }
        let parent = self.self_weak.get().and_then(std::sync::Weak::upgrade).expect("desktop self weak set");
        let providers = self.providers.clone();
        let failures = Arc::clone(&self.failures);
        Box::new(DesktopChildrenIter { providers, failures, idx: 0, parent, current: None })
    }

    fn attributes(&self) -> Box<dyn Iterator<Item = Arc<dyn UiAttribute>> + Send + 'static> {
        Box::new(self.attributes.clone().into_iter())
    }

    fn supported_patterns(&self) -> Vec<PatternName> {
        self.supported.clone()
    }

    fn invalidate(&self) {}
}

fn attr(namespace: Namespace, name: impl Into<String>, value: UiValue) -> Arc<dyn UiAttribute> {
    Arc::new(DesktopAttribute { namespace, name: name.into(), value })
}

fn monitor_to_value(info: &MonitorInfo) -> UiValue {
    let mut map = BTreeMap::new();
    map.insert("Id".to_string(), UiValue::from(info.id.clone()));
    if let Some(name) = &info.name {
        map.insert("Name".to_string(), UiValue::from(name.clone()));
    }
    map.insert("Bounds".to_string(), UiValue::from(info.bounds));
    map.insert("IsPrimary".to_string(), UiValue::from(info.is_primary));
    if let Some(scale) = info.scale_factor {
        map.insert("ScaleFactor".to_string(), UiValue::from(scale));
    }
    UiValue::Object(map)
}

/// Where the desktop's geometry comes from: the platform, if there is one, and the last info read.
/// The provider is held weakly, so a desktop element that outlives its runtime does not keep the
/// platform connection open.
struct DesktopSource {
    provider: Option<Weak<dyn DesktopInfoProvider>>,
    last: Mutex<DesktopInfo>,
}

impl DesktopSource {
    /// Reads the desktop info from the platform and keeps it as the last known info; a failed
    /// read returns the last known info and is recorded at debug level.
    fn read(&self) -> DesktopInfo {
        let read = self.provider.as_ref().and_then(Weak::upgrade).map(|provider| provider.desktop_info());
        let mut last = self.last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match read {
            None => last.clone(),
            Some(Ok(mut info)) => {
                info.runtime_id = RuntimeId::from(DESKTOP_RUNTIME_ID);
                last.clone_from(&info);
                info
            }
            Some(Err(err)) => {
                tracing::debug!(error = %err, "desktop info could not be read; the last known layout is used");
                last.clone()
            }
        }
    }
}

/// A desktop attribute that follows the platform's layout: read on every access.
struct GeometryAttribute {
    namespace: Namespace,
    name: String,
    source: Arc<DesktopSource>,
    read: fn(&DesktopInfo) -> UiValue,
}

impl UiAttribute for GeometryAttribute {
    fn namespace(&self) -> Namespace {
        self.namespace
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn value(&self) -> UiValue {
        (self.read)(&self.source.read())
    }
}

struct DesktopAttribute {
    namespace: Namespace,
    name: String,
    value: UiValue,
}

impl UiAttribute for DesktopAttribute {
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
