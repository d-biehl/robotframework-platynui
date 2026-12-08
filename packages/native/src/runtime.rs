use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use pyo3::IntoPyObject;
use pyo3::exceptions::{PyException, PyKeyError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{
    PyAny, PyAnyMethods, PyBool, PyDict, PyIterator, PyList, PyModule, PyString, PyStringMethods, PyTuple, PyType,
};
use std::str::FromStr;

use core_rs::ui::UiNodeExt;
use platynui_core as core_rs;
use platynui_core::platform::{HighlightRequest, PixelFormat, ScreenshotRequest};
use platynui_runtime as runtime_rs;

use crate::core::{PyNamespace, PyPoint, PyRect, PySize, py_namespace_from_inner};
use platynui_core::ui::FocusablePattern as _;
use platynui_core::ui::{
    ActivatablePattern as _, CloseablePattern as _, MaximizablePattern as _, MinimizablePattern as _,
    MovablePattern as _, ResizablePattern as _, ResponsivePattern as _, RestorablePattern as _,
};

use pyo3::prelude::PyRef;

// ---------------- Node wrapper ----------------

/// Represents a single UI element that was discovered through the runtime.
///
/// The object lets Python code inspect metadata (identifiers, attributes),
/// traverse the accessibility tree, and invoke supported interaction patterns
/// such as focus or window management.
#[pyclass(name = "UiNode", module = "platynui_native")]
pub struct PyNode {
    pub(crate) inner: Arc<dyn core_rs::ui::UiNode>,
    /// Instance id of the runtime whose provider connection produced this node.
    ///
    /// A node handle is only meaningful to that runtime. Nothing else identifies it:
    /// `runtime_id` is provider-stable, so two runtimes driving the same session hand
    /// out equal ids for the same element.
    pub(crate) owner: u64,
}

/// Hands out the process-unique instance ids carried by [`PyRuntime`] and stamped on
/// every node it produces. Starts at 1 so `0` never collides with a real runtime.
static NEXT_RUNTIME_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

fn next_runtime_instance_id() -> u64 {
    NEXT_RUNTIME_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)
}

#[pymethods]
impl PyNode {
    /// Returns the provider-stable identifier for this node.
    ///
    /// Stable across runtimes: two runtimes driving the same session report the same
    /// value for the same element. Use :py:attr:`owner_id` to tell them apart.
    #[getter]
    fn runtime_id(&self) -> String {
        self.inner.runtime_id().as_str().to_string()
    }

    /// Returns the ``instance_id`` of the runtime that produced this node.
    ///
    /// A node may only be used with the runtime it came from — passing it to another
    /// runtime's API is a programming error that this id makes detectable.
    #[getter]
    fn owner_id(&self) -> u64 {
        self.owner
    }
    /// Returns the identifier the element's toolkit reports for automation, the
    /// same value as ``@Id``. ``None`` when the toolkit reports none, and always
    /// ``None`` for an application, which its ``@ProcessId`` identifies.
    #[getter]
    fn id(&self) -> Option<String> {
        self.inner.id()
    }
    /// Returns the optional accessible description if the platform exposes a non-empty one.
    #[getter]
    fn description(&self) -> Option<String> {
        self.inner.description()
    }
    /// Returns the localized name announced for this node.
    #[getter]
    fn name(&self) -> String {
        self.inner.name()
    }
    /// Returns the semantic role/type of the node (for example, "Button").
    #[getter]
    fn role(&self) -> &str {
        self.inner.role()
    }
    /// Returns the attribute namespace this node lives in.
    #[getter]
    fn namespace(&self) -> PyNamespace {
        py_namespace_from_inner(self.inner.namespace())
    }

    /// Looks up an attribute and returns its value as a native Python object.
    ///
    /// The namespace parameter accepts a string such as ``"control"``; when omitted
    /// the default namespace for the node is used.
    #[pyo3(signature = (name, namespace=None), text_signature = "(self, name, namespace=None)")]
    fn attribute(&self, name: &str, namespace: Option<&str>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let ns = core_rs::ui::resolve_namespace(namespace).ok_or_else(|| {
            pyo3::exceptions::PyValueError::new_err(format!("unknown namespace: {:?}", namespace.unwrap_or("")))
        })?;
        match self.inner.attribute(ns, name) {
            Some(attr) => ui_value_to_py(py, &attr.value()),
            None => Err(AttributeNotFoundError::new_err(format!(
                "attribute not found: {}:{} on {}",
                ns.as_str(),
                name,
                self.inner.runtime_id().as_str()
            ))),
        }
    }

    /// Returns the immediate parent node, or ``None`` for the desktop root.
    fn parent(&self, py: Python<'_>) -> Option<Py<PyNode>> {
        self.inner
            .parent()
            .and_then(|w| w.upgrade())
            .and_then(|arc| Py::new(py, PyNode { inner: arc, owner: self.owner }).ok())
    }

    /// Returns a list of ancestors beginning with the closest parent.
    ///
    /// The desktop root is omitted to avoid duplicated top-level entries.
    fn ancestors(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let list = PyList::empty(py);
        for node in self.inner.ancestors() {
            list.append(Py::new(py, PyNode { inner: node, owner: self.owner })?)?;
        }
        Ok(list.unbind())
    }

    /// Returns the node followed by its ancestors (closest first).
    ///
    /// This is useful when walking upwards until a predicate is met.
    fn ancestors_including_self(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let list = PyList::empty(py);
        for node in self.inner.ancestors_including_self() {
            list.append(Py::new(py, PyNode { inner: node, owner: self.owner })?)?;
        }
        Ok(list.unbind())
    }

    /// Returns the outermost ancestor above the node.
    ///
    /// If the node already represents a top-level element, the node itself is
    /// returned.
    fn top_level_or_self(&self, py: Python<'_>) -> PyResult<Py<PyNode>> {
        let node = self.inner.top_level_or_self();
        Py::new(py, PyNode { inner: node, owner: self.owner })
    }

    /// Returns the first ancestor (including ``self``) that supports the given pattern.
    ///
    /// ``pattern`` accepts either a Reverse-DNS identifier string such as
    /// ``"org.platynui.patterns.Focusable"`` or a pattern class (e.g. ``Focusable``)
    /// exposing a ``pattern_name`` class attribute.  Returns the Python pattern object
    /// when available, ``None`` otherwise.
    fn ancestor_pattern(&self, py: Python<'_>, pattern: &Bound<'_, PyAny>) -> PyResult<Option<Py<PyAny>>> {
        let pattern_name = pattern_name_from_arg(pattern)?;
        let pid = core_rs::ui::identifiers::PatternName::from(pattern_name.as_str());
        for node in self.inner.ancestors_including_self() {
            if node.pattern_by_name(&pid).is_some() {
                return Ok(pattern_object(py, &node, &pattern_name));
            }
        }
        Ok(None)
    }

    /// Returns the requested pattern object from the top-level ancestor, if supported.
    ///
    /// ``pattern`` accepts either a Reverse-DNS identifier string or a pattern class
    /// exposing a ``pattern_name`` class attribute.
    fn top_level_pattern(&self, py: Python<'_>, pattern: &Bound<'_, PyAny>) -> PyResult<Option<Py<PyAny>>> {
        let top = self.inner.top_level_or_self();
        let pattern_name = pattern_name_from_arg(pattern)?;
        let pid = core_rs::ui::identifiers::PatternName::from(pattern_name.as_str());
        if top.pattern_by_name(&pid).is_some() {
            return Ok(pattern_object(py, &top, &pattern_name));
        }
        Ok(None)
    }

    /// Returns an iterator that yields the direct children as ``UiNode`` objects.
    fn children(&self, py: Python<'_>) -> PyResult<Py<PyNodeChildrenIterator>> {
        let iter = self.inner.children();
        Py::new(py, PyNodeChildrenIterator { iter: Mutex::new(Some(iter)), owner: self.owner })
    }

    /// Returns an iterator that yields attribute handles for the node.
    ///
    /// Each item is a ``UiAttribute`` exposing ``namespace``, ``name`` and
    /// ``value()``.
    fn attributes(&self, py: Python<'_>) -> PyResult<Py<PyNodeAttributesIterator>> {
        let iter = self.inner.attributes();
        let owner = self.inner.clone();
        Py::new(py, PyNodeAttributesIterator { iter: Mutex::new(Some(iter)), owner })
    }

    /// Returns a list of pattern identifiers supported by the node.
    fn supported_patterns(&self) -> Vec<String> {
        self.inner.supported_patterns().into_iter().map(|p| p.as_str().to_string()).collect()
    }

    /// Returns a stable ordering key when the provider assigns one.
    fn doc_order_key(&self) -> Option<u64> {
        self.inner.doc_order_key()
    }

    /// Returns ``True`` when the node still refers to a live platform element.
    fn is_valid(&self) -> bool {
        self.inner.is_valid()
    }

    /// Tells the provider to refresh any cached information for this node.
    fn invalidate(&self) {
        self.inner.invalidate();
    }

    /// Truthiness reflects whether the node still refers to a live platform element.
    ///
    /// ``bool(node)`` mirrors :py:meth:`is_valid`, so ``if node:`` and waiting on a
    /// node-valued query behave intuitively rather than being unconditionally ``True``.
    fn __bool__(&self) -> bool {
        self.inner.is_valid()
    }

    /// Two nodes are equal when the same runtime produced them and they name the same element:
    /// the same, non-empty runtime id. A node without a runtime id is equal only to itself.
    ///
    /// Asks the provider nothing, so it holds also after the element is gone. Another object
    /// than a ``UiNode`` gets ``NotImplemented``, which `PyO3` returns when ``other`` does not
    /// extract.
    fn __eq__(&self, other: &Self) -> bool {
        if self.owner != other.owner {
            return false;
        }
        let (mine, theirs) = (self.inner.runtime_id().as_str(), other.inner.runtime_id().as_str());
        if mine.is_empty() || theirs.is_empty() {
            return Arc::ptr_eq(&self.inner, &other.inner);
        }
        mine == theirs
    }

    /// Hashes what ``__eq__`` compares: the runtime and the runtime id, or the node itself when
    /// it has no runtime id.
    fn __hash__(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.owner.hash(&mut hasher);
        let runtime_id = self.inner.runtime_id().as_str();
        if runtime_id.is_empty() {
            Arc::as_ptr(&self.inner).cast::<()>().hash(&mut hasher);
        } else {
            runtime_id.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// A node is a handle to one element, not a value: a copy is the node itself.
    fn __copy__(slf: Bound<'_, Self>) -> Bound<'_, Self> {
        slf
    }

    /// A node is a handle to one element, not a value: a deep copy is the node itself.
    fn __deepcopy__<'py>(slf: Bound<'py, Self>, _memo: &Bound<'py, PyAny>) -> Bound<'py, Self> {
        slf
    }

    /// Describes the element in one line: its role, its name in double quotes
    /// and, when it has an id, ``#`` and the id — for example ``Button "OK" #ok``.
    ///
    /// The name is cut to 60 characters and escaped, so the description never
    /// spans more than one line. This asks the application for the name and
    /// the id; ``repr()`` does not, and shows the runtime id instead.
    fn describe(&self) -> String {
        core_rs::ui::describe(self.inner.as_ref())
    }

    /// Shows the node's runtime id. Asks the application for nothing, because
    /// Robot Framework converts every value it assigns to text.
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let runtime_id = PyString::new(py, self.inner.runtime_id().as_str()).repr()?;
        Ok(format!("UiNode(runtime_id={runtime_id})"))
    }

    /// Returns ``True`` when the node advertises support for the given pattern.
    ///
    /// Accepts either a Reverse-DNS pattern name string (e.g.
    /// ``"org.platynui.patterns.Focusable"``) or a pattern class (e.g. ``Focusable``)
    /// that exposes a ``pattern_name`` class attribute.
    fn has_pattern(&self, pattern: &Bound<'_, PyAny>) -> PyResult<bool> {
        let pattern_name = pattern_name_from_arg(pattern)?;
        Ok(self.inner.supported_patterns().iter().any(|p| p.as_str() == pattern_name))
    }

    /// Returns the requested pattern object.
    ///
    /// Accepts either a Reverse-DNS pattern name string (e.g.
    /// ``"org.platynui.patterns.Focusable"``) or a pattern class (e.g. ``Focusable``)
    /// that exposes a ``pattern_name`` class attribute.
    /// Raises ``PatternError`` when the node does not support the pattern.
    /// Raises ``TypeError`` when the pattern name is unknown.
    fn get_pattern(&self, py: Python<'_>, pattern: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let pattern_name = pattern_name_from_arg(pattern)?;
        if !self.inner.supported_patterns().iter().any(|p| p.as_str() == pattern_name) {
            return Err(PatternError::new_err(format!("pattern not supported: {pattern_name}")));
        }
        pattern_object(py, &self.inner, &pattern_name)
            .ok_or_else(|| PyTypeError::new_err(format!("unknown pattern: {pattern_name}")))
    }
}

// ---------------- Iterator for UiNode children ----------------

/// The lazy children of a node, as the provider hands them out.
type ChildIter = Box<dyn Iterator<Item = Arc<dyn core_rs::ui::UiNode>> + Send + 'static>;
/// The lazy attributes of a node, as the provider hands them out.
type AttributeIter = Box<dyn Iterator<Item = Arc<dyn core_rs::ui::UiAttribute>> + Send + 'static>;

/// Takes the next item of an iterator behind a `Mutex`, and drops the iterator once it is
/// exhausted. A poisoned lock still yields its iterator: a panic in another `next()` leaves
/// nothing half-done that this one would see.
fn next_or_finish<I: Iterator>(iter: &Mutex<Option<I>>) -> Option<I::Item> {
    let mut guard = iter.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let item = guard.as_mut().and_then(Iterator::next);
    if item.is_none() {
        *guard = None;
    }
    item
}

/// Iterator returned by ``UiNode.children()``.
///
/// Each iteration yields another ``UiNode`` instance.
///
/// Usable and droppable in any thread: a remote library uses it in its runner thread, but
/// Python's garbage collector may drop it in another.
#[pyclass(name = "NodeChildrenIterator", module = "platynui_native")]
pub struct PyNodeChildrenIterator {
    /// Behind a `Mutex`, so that the class is `Sync` as well as `Send`.
    iter: Mutex<Option<ChildIter>>,
    /// Carried over from the node being iterated; its children share its runtime.
    owner: u64,
}

#[pymethods]
impl PyNodeChildrenIterator {
    /// Part of the Python iterator protocol; returns ``self``.
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// Returns the next child node or ``None`` when the sequence is exhausted.
    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Py<PyNode>>> {
        let Some(child) = next_or_finish(&self.iter) else {
            return Ok(None);
        };
        Ok(Some(Py::new(py, PyNode { inner: child, owner: self.owner })?))
    }
}

// ---------------- Iterator for UiNode attributes ----------------

/// Iterator returned by ``UiNode.attributes()``.
///
/// Each iteration yields a ``UiAttribute`` bound to the originating node.
///
/// Usable and droppable in any thread, as ``NodeChildrenIterator`` is.
#[pyclass(name = "NodeAttributesIterator", module = "platynui_native")]
pub struct PyNodeAttributesIterator {
    /// Behind a `Mutex`, so that the class is `Sync` as well as `Send`.
    iter: Mutex<Option<AttributeIter>>,
    owner: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyNodeAttributesIterator {
    /// Part of the Python iterator protocol; returns ``self``.
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// Returns the next ``UiAttribute`` or ``None`` when no attributes remain.
    fn __next__(&self, py: Python<'_>) -> PyResult<Option<Py<PyAttribute>>> {
        let Some(attr) = next_or_finish(&self.iter) else {
            return Ok(None);
        };
        let ns = attr.namespace().as_str().to_string();
        let name = attr.name().to_string();
        Ok(Some(Py::new(py, PyAttribute { namespace: ns, name, owner: self.owner.clone() })?))
    }
}

// ---------------- Iterator for Runtime evaluation results ----------------

/// Iterator returned by :py:meth:`Runtime.evaluate_iter`.
///
/// Each iteration yields either a ``UiNode``, an ``EvaluatedAttribute`` or a
/// primitive value depending on the query.
#[pyclass(name = "EvaluationIterator", module = "platynui_native", unsendable)]
pub struct PyEvaluationIterator {
    iter: Option<Box<dyn Iterator<Item = Result<runtime_rs::EvaluationItem, runtime_rs::EvaluateError>>>>,
    /// Carried over from the runtime that created the stream; it produced every item.
    owner: u64,
}

#[pymethods]
impl PyEvaluationIterator {
    /// Part of the Python iterator protocol; returns ``self``.
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// Returns the next evaluation result or ``None`` when the iterator is exhausted.
    fn __next__(mut slf: PyRefMut<'_, Self>, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        if let Some(ref mut iter) = slf.iter
            && let Some(result) = iter.next()
        {
            let item = result.map_err(|e| EvaluationError::new_err(e.to_string()))?;
            let result = evaluation_item_to_py(py, &item, slf.owner)?;
            return Ok(Some(result));
        }
        slf.iter = None;
        Ok(None)
    }
}

// ---------------- Pattern wrappers ----------------

/// Provides focus-related actions for nodes that advertise the ``Focusable`` pattern.
#[pyclass(module = "platynui_native", name = "Focusable")]
pub struct PyFocusable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyFocusable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Focusable"``).
    ///
    /// Exposed as a class attribute to mirror the ``pattern_name`` convention used
    /// by Python-side pattern classes.  ``UiNode.has_pattern`` / ``UiNode.get_pattern``
    /// accept this attribute directly, so callers can pass the class itself or the
    /// string with identical semantics.
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::FOCUSABLE
    }
    /// Requests focus for the associated node.
    fn focus(&self) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::FocusableAction>()
            .ok_or_else(|| PatternError::new_err("Focusable pattern not available"))?
            .focus()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Activates a window (brings it to the foreground / makes it the active window).
#[pyclass(module = "platynui_native", name = "Activatable")]
pub struct PyActivatable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyActivatable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Activatable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::ACTIVATABLE
    }
    /// Brings the window to the foreground and activates it.
    ///
    /// A minimized window comes back in the state it was minimized from; a maximized
    /// window stays maximized.
    fn activate(&self) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::ActivatableAction>()
            .ok_or_else(|| PatternError::new_err("Activatable pattern not available"))?
            .activate()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Minimizes a window.
#[pyclass(module = "platynui_native", name = "Minimizable")]
pub struct PyMinimizable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyMinimizable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Minimizable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::MINIMIZABLE
    }
    /// Minimizes the window if the platform supports the action.
    fn minimize(&self) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::MinimizableAction>()
            .ok_or_else(|| PatternError::new_err("Minimizable pattern not available"))?
            .minimize()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Maximizes a window.
#[pyclass(module = "platynui_native", name = "Maximizable")]
pub struct PyMaximizable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyMaximizable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Maximizable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::MAXIMIZABLE
    }
    /// Maximizes the window if the platform supports the action.
    fn maximize(&self) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::MaximizableAction>()
            .ok_or_else(|| PatternError::new_err("Maximizable pattern not available"))?
            .maximize()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Restores a window from minimized or maximized state.
#[pyclass(module = "platynui_native", name = "Restorable")]
pub struct PyRestorable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyRestorable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Restorable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::RESTORABLE
    }
    /// Restores the window to its previous size/state after minimize or maximize.
    fn restore(&self) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::RestorableAction>()
            .ok_or_else(|| PatternError::new_err("Restorable pattern not available"))?
            .restore()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Closes a window.
#[pyclass(module = "platynui_native", name = "Closeable")]
pub struct PyCloseable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyCloseable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Closeable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::CLOSEABLE
    }
    /// Closes the window.
    fn close(&self) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::CloseableAction>()
            .ok_or_else(|| PatternError::new_err("Closeable pattern not available"))?
            .close()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Moves a window to a new screen position.
#[pyclass(module = "platynui_native", name = "Movable")]
pub struct PyMovable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyMovable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Movable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::MOVABLE
    }
    /// Moves the window's top-left corner to ``(x, y)`` screen coordinates.
    fn move_to(&self, x: f64, y: f64) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::MovableAction>()
            .ok_or_else(|| PatternError::new_err("Movable pattern not available"))?
            .move_to(core_rs::types::Point::new(x, y))
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Resizes a window.
#[pyclass(module = "platynui_native", name = "Resizable")]
pub struct PyResizable {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyResizable {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Resizable"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::RESIZABLE
    }
    /// Resizes the window to ``width`` x ``height``.
    fn resize(&self, width: f64, height: f64) -> PyResult<()> {
        self.node
            .pattern::<core_rs::ui::pattern::ResizableAction>()
            .ok_or_else(|| PatternError::new_err("Resizable pattern not available"))?
            .resize(core_rs::types::Size::new(width, height))
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

/// Polls whether a window is currently able to receive user input.
#[pyclass(module = "platynui_native", name = "Responsive")]
pub struct PyResponsive {
    node: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyResponsive {
    /// Reverse-DNS identifier of the pattern (``"org.platynui.patterns.Responsive"``).
    #[classattr]
    fn pattern_name() -> &'static str {
        core_rs::ui::pattern_names::RESPONSIVE
    }
    /// Returns whether the window is currently able to receive user input, if known.
    fn accepts_user_input(&self) -> PyResult<Option<bool>> {
        self.node
            .pattern::<core_rs::ui::pattern::ResponsiveAction>()
            .ok_or_else(|| PatternError::new_err("Responsive pattern not available"))?
            .accepts_user_input()
            .map_err(|e| PatternError::new_err(e.to_string()))
    }
}

// ---------------- UiAttribute wrapper ----------------

/// Represents a node attribute that can be resolved on demand.
#[pyclass(module = "platynui_native", name = "UiAttribute", subclass)]
pub struct PyAttribute {
    namespace: String,
    name: String,
    owner: Arc<dyn core_rs::ui::UiNode>,
}

#[pymethods]
impl PyAttribute {
    /// Returns the namespace label (for example ``"control"``).
    #[getter]
    fn namespace(&self) -> &str {
        &self.namespace
    }
    /// Returns the attribute name within the namespace.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }
    /// Resolves the current attribute value.
    ///
    /// ``None`` is returned when the provider reports that the attribute no longer exists.
    fn value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let ns = core_rs::ui::namespace::Namespace::from_str(self.namespace.as_str()).unwrap_or_default();
        match self.owner.attribute(ns, &self.name) {
            Some(attr) => ui_value_to_py(py, &attr.value()),
            None => Ok(py.None()),
        }
    }
    /// Returns a concise string representation useful for debugging.
    fn __repr__(&self) -> String {
        format!("Attribute(namespace='{}', name='{}')", self.namespace, self.name)
    }
}

/// What ``EvaluatedAttribute.__reduce__`` gives pickle: the class and its constructor's
/// arguments, namespace, name, value and owner.
type AttributeReduce<'py> = (Bound<'py, pyo3::types::PyType>, (String, String, Py<PyAny>, Option<Py<PyAny>>));

/// Holds an attribute that was fully evaluated during an `XPath` query.
#[pyclass(module = "platynui_native", name = "EvaluatedAttribute")]
pub struct PyEvaluatedAttribute {
    namespace: String,
    name: String,
    value: Py<PyAny>,
    /// The node the attribute belongs to, a ``UiNode`` as evaluation makes it. After pickling,
    /// whatever the pickler made of that node: a remote library puts its own stand-in there.
    owner: Option<Py<PyAny>>,
}

#[pymethods]
impl PyEvaluatedAttribute {
    #[new]
    #[pyo3(signature = (namespace, name, value, owner=None))]
    /// Creates a new evaluated attribute with a pre-resolved value.
    fn new(namespace: String, name: String, value: Py<PyAny>, owner: Option<Py<PyAny>>) -> Self {
        Self { namespace, name, value, owner }
    }
    /// Pickles the attribute as the value it is: namespace, name and value, and its owner as
    /// whatever the pickler makes of a node. A plain pickler fails on the node; a remote library
    /// keeps the node on its side and sends a reference.
    fn __reduce__<'py>(slf: &Bound<'py, Self>) -> AttributeReduce<'py> {
        let py = slf.py();
        let this = slf.borrow();
        let owner = this.owner.as_ref().map(|o| o.clone_ref(py));
        (slf.get_type(), (this.namespace.clone(), this.name.clone(), this.value.clone_ref(py), owner))
    }
    /// The JSON form of the attribute: ``{"namespace", "name", "value", "owner"}``, with the
    /// value and the owner as they are. A library that sends it as JSON encodes the value as a
    /// value and keeps the owner, a node, on its side.
    fn __json_form__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let form = PyDict::new(py);
        form.set_item("namespace", &self.namespace)?;
        form.set_item("name", &self.name)?;
        form.set_item("value", self.value.bind(py))?;
        form.set_item("owner", self.owner.as_ref().map(|owner| owner.bind(py)))?;
        Ok(form)
    }
    /// Builds the attribute from its JSON form, with whatever the form holds for the owner.
    #[classmethod]
    fn __from_json_form__(_cls: &Bound<'_, PyType>, form: &Bound<'_, PyDict>) -> PyResult<Self> {
        let part = |key: &str| form.get_item(key)?.ok_or_else(|| PyKeyError::new_err(key.to_string()));
        let owner = form.get_item("owner")?.filter(|owner| !owner.is_none()).map(Bound::unbind);
        Ok(Self::new(part("namespace")?.extract()?, part("name")?.extract()?, part("value")?.unbind(), owner))
    }
    /// Returns the namespace label of the attribute.
    #[getter]
    fn namespace(&self) -> &str {
        &self.namespace
    }
    /// Returns the attribute name within the namespace.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }
    /// Returns the captured value.
    #[getter]
    fn value(&self, py: Python<'_>) -> Py<PyAny> {
        self.value.clone_ref(py)
    }
    /// Returns the originating node if it was provided during evaluation, or what a pickler
    /// put in its place.
    fn owner(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        self.owner.as_ref().map(|o| o.clone_ref(py))
    }
    /// Truthiness reflects the captured value, so ``bool(attr)`` and waiting on an
    /// attribute-valued query behave like the value itself rather than being
    /// unconditionally ``True``.
    fn __bool__(&self, py: Python<'_>) -> PyResult<bool> {
        self.value.bind(py).is_truthy()
    }
    /// Compares by the captured value, so ``attr == x`` matches the value (and
    /// another evaluated attribute compares by its value via reflected equality).
    fn __eq__(&self, other: &Bound<'_, PyAny>, py: Python<'_>) -> PyResult<bool> {
        self.value.bind(py).eq(other)
    }
    /// Returns ``False`` when the captured value is equal to ``other``.
    fn __ne__(&self, other: &Bound<'_, PyAny>, py: Python<'_>) -> PyResult<bool> {
        self.value.bind(py).ne(other)
    }
    /// Returns the string form of the captured value.
    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(self.value.bind(py).str()?.to_string_lossy().into_owned())
    }
    /// Hashes by the captured value so equal attributes hash equally.
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        self.value.bind(py).hash()
    }
    /// Returns a concise string representation useful for debugging.
    fn __repr__(&self) -> String {
        format!("EvaluatedAttribute(namespace='{}', name='{}')", self.namespace, self.name)
    }
}

// ---------------- Runtime wrapper ----------------

// ---------------- Runtime ----------------

/// High-level automation runtime for exploring UI trees and driving input devices.
///
/// A :class:`Runtime` instance is responsible for
///
/// - discovering the available platform providers (Windows UIA, AT-SPI, mock, …),
/// - evaluating `XPath` queries into :class:`UiNode` objects or primitive values,
/// - exposing helper APIs for pointer and keyboard input, and
/// - exposing utilities such as focus, highlight overlays, and screenshots.
///
/// The binding offers an ergonomic API: call :py:meth:`evaluate` / :py:meth:`evaluate_single`
/// to obtain :class:`UiNode` objects, inspect their attributes, then invoke pointer or keyboard
/// actions using regular tuples or small helper classes (:class:`Point`, :class:`PointerOverrides`, …).
///
/// Example::
///
///     from platynui_native import Runtime
///
///     rt = Runtime()
///     button = rt.evaluate_single("//Button[@Name='Sign in']")
///     if button:
///         rt.bring_to_front(button)
///         rt.pointer_click()
///
// The docstring is reST for Python: `Example::` opens a literal block, it is no Rust path.
#[allow(clippy::doc_markdown)]
#[pyclass(name = "Runtime", module = "platynui_native")]
pub struct PyRuntime {
    inner: Mutex<runtime_rs::Runtime>,
    /// Process-unique id stamped on every node this runtime produces.
    instance_id: u64,
}

/// Exclusive access to a runtime for one Python-facing call. Dropping it
/// releases the runtime lock and then delivers the native log records the call
/// queued, so a Python log handler may call back into the same runtime.
struct RuntimeAccess<'a> {
    guard: Option<MutexGuard<'a, runtime_rs::Runtime>>,
}

impl std::ops::Deref for RuntimeAccess<'_> {
    type Target = runtime_rs::Runtime;

    fn deref(&self) -> &Self::Target {
        self.guard.as_deref().expect("the runtime lock is held until the access is dropped")
    }
}

impl std::ops::DerefMut for RuntimeAccess<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.guard.as_deref_mut().expect("the runtime lock is held until the access is dropped")
    }
}

impl Drop for RuntimeAccess<'_> {
    fn drop(&mut self) {
        drop(self.guard.take());
        crate::log_bridge::deliver_attached();
    }
}

/// Delivers the queued native log records when dropped: at the end of a call
/// that does not go through [`RuntimeAccess`], such as a constructor, whether
/// the call returns or raises.
struct DeliverOnReturn;

impl Drop for DeliverOnReturn {
    fn drop(&mut self) {
        crate::log_bridge::deliver_attached();
    }
}

/// In a test build (feature `mock-provider`), which links no real platform or
/// provider, a runtime without the mock backend can do nothing: that is
/// reported once per process, and it is the one report, so the runtime records
/// the missing backend and providers at debug.
#[cfg(feature = "mock-provider")]
fn test_build_options(config: &core_rs::config::RuntimeConfig) -> runtime_rs::RuntimeOptions {
    static REPORTED: std::sync::Once = std::sync::Once::new();
    if config.platform_backend() == Some("mock") {
        return runtime_rs::RuntimeOptions::default();
    }
    REPORTED.call_once(|| {
        tracing::warn!(
            "this build of platynui_native is a test build that links no real platform or providers; \
             a runtime without the mock backend finds only the desktop node and has no input, screenshots \
             or highlight (install the released package, or build it without the mock-provider feature)"
        );
    });
    runtime_rs::RuntimeOptions { missing_backends_reported: true }
}

#[cfg(not(feature = "mock-provider"))]
fn test_build_options(_config: &core_rs::config::RuntimeConfig) -> runtime_rs::RuntimeOptions {
    runtime_rs::RuntimeOptions::default()
}

impl PyRuntime {
    fn runtime(&self) -> PyResult<RuntimeAccess<'_>> {
        let guard = self.inner.lock().map_err(|_| PyException::new_err("runtime mutex poisoned"))?;
        Ok(RuntimeAccess { guard: Some(guard) })
    }

    fn new_from(inner: runtime_rs::Runtime) -> Self {
        Self { inner: Mutex::new(inner), instance_id: next_runtime_instance_id() }
    }
}

#[pymethods]
impl PyRuntime {
    #[new]
    #[pyo3(signature = (config=None), text_signature = "(config=None)")]
    /// Creates a runtime that discovers platform providers automatically.
    ///
    /// ``config`` is an optional construction-time session configuration: a
    /// nested dict with two buckets — ``platform`` and ``providers`` — each
    /// keyed by a backend/provider id (for example
    /// ``{'platform': {'backend': 'x11', 'x11': {'display': ':1'}},
    /// 'providers': {'atspi': {'bus_address': '...'}}}``). Absent or empty ⇒
    /// today's environment-driven behaviour. The blocks of backends and
    /// providers that do not run are ignored, so one dict can carry every
    /// operating system's settings. The backend and providers that do run warn
    /// about a key they do not know and a value of the wrong type, and apply
    /// their default; a top-level key other than ``platform`` and
    /// ``providers``, a bucket that is not a dict, and a value this binding
    /// cannot pass on are warned about as well. The configuration is fixed at
    /// construction time.
    fn new(config: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let _deliver = DeliverOnReturn;
        let cfg = match config {
            Some(dict) => parse_runtime_config(dict),
            None => core_rs::config::RuntimeConfig::default(),
        };
        let options = test_build_options(&cfg);
        runtime_rs::Runtime::new_with_config_and_options(cfg, options).map(Self::new_from).map_err(map_provider_err)
    }

    /// Returns this runtime's process-unique instance id.
    ///
    /// Every node this runtime produces reports the same value as its
    /// :py:attr:`UiNode.owner_id`, which is what makes a node from another runtime
    /// recognizable — node handles are not interchangeable between runtimes.
    #[getter]
    fn instance_id(&self) -> u64 {
        self.instance_id
    }

    // ---------------- Static builder (mock only) ----------------

    /// Creates a runtime that talks to the bundled mock provider and devices.
    ///
    /// Available only when the native extension is compiled with the
    /// ``mock-provider`` feature. Useful for unit testing on any host.
    #[staticmethod]
    fn new_with_mock() -> PyResult<Self> {
        let _deliver = DeliverOnReturn;
        #[cfg(feature = "mock-provider")]
        {
            // Link the mock platform crate so its `PlatformFactory` (id "mock")
            // is registered for the config-driven selection below.
            use platynui_platform_mock as _;
            let factories: [&'static dyn core_rs::provider::UiTreeProviderFactory; 1] =
                [&platynui_provider_mock::MOCK_PROVIDER_FACTORY];
            // `use_mock` is sugar for selecting the mock platform backend.
            let config = core_rs::config::RuntimeConfig::new(
                core_rs::config::ConfigMap::new().with("backend", "mock"),
                core_rs::config::ConfigMap::new(),
            );
            #[allow(clippy::needless_return)]
            return runtime_rs::Runtime::new_with_factories_and_config(&factories, config)
                .map(Self::new_from)
                .map_err(map_provider_err);
        }
        #[cfg(not(feature = "mock-provider"))]
        {
            Err(ProviderError::new_err("Runtime.new_with_mock() requires building with feature 'mock-provider'"))
        }
    }

    /// Evaluates an `XPath` expression and returns all matching results as a list.
    ///
    /// Items are converted into ``UiNode`` instances, ``EvaluatedAttribute``
    /// objects, or native Python values (``None``, ``bool``, ``int``, ``float``,
    /// ``str``, ``list``, ``dict``, :class:`Point`, :class:`Size`, :class:`Rect`).
    /// ``node`` restricts the search to the subtree when provided.
    #[pyo3(signature = (xpath, node=None), text_signature = "(xpath: str, node: UiNode | None = None)")]
    fn evaluate(&self, py: Python<'_>, xpath: &str, node: Option<Bound<'_, PyAny>>) -> PyResult<Py<PyList>> {
        let node_arc = match node {
            Some(obj) => match obj.extract::<PyRef<PyNode>>() {
                Ok(cellref) => Some(cellref.inner.clone()),
                Err(_) => {
                    return Err(PyTypeError::new_err("node must be platynui_native.runtime.UiNode"));
                }
            },
            None => None,
        };
        let runtime = self.runtime()?;
        let items = runtime.evaluate_runtime_cached(node_arc, xpath).map_err(map_eval_err)?;
        let out = PyList::empty(py);
        for item in items {
            out.append(evaluation_item_to_py(py, &item, self.instance_id)?)?;
        }
        Ok(out.into())
    }

    /// Evaluates an `XPath` expression and returns the first match.
    ///
    /// ``None`` is returned when the query produced no results. Items are converted
    /// in the same way as :py:meth:`Runtime.evaluate`.
    #[pyo3(signature = (xpath, node=None), text_signature = "(xpath: str, node: UiNode | None = None)")]
    fn evaluate_single(&self, py: Python<'_>, xpath: &str, node: Option<Bound<'_, PyAny>>) -> PyResult<Py<PyAny>> {
        let node_arc = match node {
            Some(obj) => match obj.extract::<PyRef<PyNode>>() {
                Ok(cellref) => Some(cellref.inner.clone()),
                Err(_) => {
                    return Err(PyTypeError::new_err("node must be platynui_native.runtime.UiNode"));
                }
            },
            None => None,
        };

        let runtime = self.runtime()?;
        let item = runtime.evaluate_single_runtime_cached(node_arc, xpath).map_err(map_eval_err)?;

        match item {
            Some(it) => evaluation_item_to_py(py, &it, self.instance_id),
            None => Ok(py.None()),
        }
    }

    /// Returns whether evaluating an `XPath` expression reads its context node.
    ///
    /// ``True`` when a relative path (``.//x``, ``child::x``), the context item (``.``) or a
    /// function that falls back to the context (``name()``, ``position()``) appears anywhere in
    /// the expression's operands, conditions, bindings or function arguments, as in
    /// ``count(.//x)``. ``False`` for absolute paths (``/x``, ``//x``) and for expressions that
    /// read the context only inside a predicate or a later step of a path, which have their own
    /// focus: ``count(//x)``, ``//x[.='y']``. Parses only; it needs no backend and resolves nothing.
    #[pyo3(signature = (xpath), text_signature = "(xpath: str)")]
    // Part of the Python `Runtime` instance API; it must stay an instance method.
    #[allow(clippy::unused_self)]
    fn is_context_dependent(&self, xpath: &str) -> PyResult<bool> {
        runtime_rs::is_context_dependent(xpath).map_err(map_eval_err)
    }

    /// Immediately releases provider resources and device handles.
    ///
    /// Calling this ensures deterministic cleanup; otherwise the runtime will
    /// dispose its resources later when Python garbage collection drops the
    /// last reference.
    fn shutdown(&self, py: Python<'_>) {
        if let Ok(mut runtime) = self.inner.lock() {
            runtime.shutdown();
        }
        // After releasing the lock, so a log handler may call back into this runtime.
        crate::log_bridge::deliver(py);
    }

    fn clear_cache(&self) {
        if let Ok(runtime) = self.runtime() {
            runtime.clear_cache();
        }
    }

    /// Evaluates an `XPath` expression and returns a lazy iterator over the results.
    #[pyo3(signature = (xpath, node=None), text_signature = "(xpath: str, node: UiNode | None = None)")]
    fn evaluate_iter(
        &self,
        py: Python<'_>,
        xpath: &str,
        node: Option<Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyEvaluationIterator>> {
        let node_arc = match node {
            Some(obj) => match obj.extract::<PyRef<PyNode>>() {
                Ok(cellref) => Some(cellref.inner.clone()),
                Err(_) => {
                    return Err(PyTypeError::new_err("node must be platynui_native.runtime.UiNode"));
                }
            },
            None => None,
        };

        let runtime = self.runtime()?;
        let stream = runtime.evaluate_iter_owned_runtime_cached(node_arc, xpath).map_err(map_eval_err)?;
        Py::new(py, PyEvaluationIterator { iter: Some(Box::new(stream)), owner: self.instance_id })
    }

    /// Returns a list of dictionaries describing the active providers.
    ///
    /// Each dictionary exposes the provider ``id``, human-readable ``display_name``,
    /// associated ``technology`` identifier, and the provider ``kind``.
    fn providers(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let list = PyList::empty(py);
        let runtime = self.runtime()?;
        for provider in runtime.providers() {
            let desc = provider.descriptor();
            let dict = PyDict::new(py);
            dict.set_item("id", desc.id)?;
            dict.set_item("display_name", desc.display_name)?;
            dict.set_item("technology", desc.technology.as_str())?;
            let kind = match desc.kind {
                core_rs::provider::ProviderKind::Native => "Native",
                core_rs::provider::ProviderKind::External => "External",
            };
            dict.set_item("kind", kind)?;
            list.append(dict)?;
        }
        Ok(list.unbind())
    }

    /// Returns the current pointer defaults as a :class:`PointerSettings` instance.
    #[pyo3(text_signature = "(self)")]
    fn pointer_settings(&self, py: Python<'_>) -> PyResult<Py<PyPointerSettings>> {
        let runtime = self.runtime()?;
        Py::new(py, PyPointerSettings::from(runtime.pointer_settings()))
    }

    /// Replaces the pointer defaults that future actions will use.
    #[pyo3(signature = (settings), text_signature = "(self, settings)")]
    fn set_pointer_settings(&self, settings: PointerSettingsLike) -> PyResult<()> {
        let runtime = self.runtime()?;
        match settings {
            PointerSettingsLike::Class(c) => {
                runtime.set_pointer_settings(c.inner.clone());
            }
            PointerSettingsLike::Dict(d) => {
                let mut merged = runtime.pointer_settings();
                d.apply_to(&mut merged);
                runtime.set_pointer_settings(merged);
            }
        }
        Ok(())
    }

    /// Returns the active pointer movement profile as :class:`PointerProfile`.
    #[pyo3(text_signature = "(self)")]
    fn pointer_profile(&self, py: Python<'_>) -> PyResult<Py<PyPointerProfile>> {
        let runtime = self.runtime()?;
        Py::new(py, PyPointerProfile::from(runtime.pointer_profile()))
    }

    /// Sets the pointer movement profile that subsequent pointer operations will use.
    #[pyo3(signature = (profile), text_signature = "(self, profile)")]
    fn set_pointer_profile(&self, profile: PointerProfileLike) -> PyResult<()> {
        let runtime = self.runtime()?;
        match profile {
            PointerProfileLike::Class(c) => {
                runtime.set_pointer_profile(c.inner.clone());
            }
            PointerProfileLike::Dict(d) => {
                let mut merged = runtime.pointer_profile();
                d.apply_to(&mut merged);
                runtime.set_pointer_profile(merged);
            }
        }
        Ok(())
    }

    /// Returns the keyboard timing profile as :class:`KeyboardProfile`.
    #[pyo3(text_signature = "(self)")]
    fn keyboard_profile(&self, py: Python<'_>) -> PyResult<Py<PyKeyboardProfile>> {
        let runtime = self.runtime()?;
        Py::new(py, PyKeyboardProfile::from(runtime.keyboard_profile()))
    }

    /// Replaces the keyboard timing profile for subsequent keyboard input.
    #[pyo3(signature = (profile), text_signature = "(self, profile)")]
    fn set_keyboard_profile(&self, profile: KeyboardProfileLike) -> PyResult<()> {
        let runtime = self.runtime()?;
        match profile {
            KeyboardProfileLike::Class(c) => {
                runtime.set_keyboard_profile(c.inner.clone());
            }
            KeyboardProfileLike::Dict(d) => {
                let mut merged = runtime.keyboard_profile();
                d.apply_to(&mut merged);
                runtime.set_keyboard_profile(merged);
            }
        }
        Ok(())
    }

    /// Returns the top-level window that contains ``node``.
    #[pyo3(signature = (node), text_signature = "(self, node)")]
    fn top_level_window_for(&self, py: Python<'_>, node: &PyNode) -> PyResult<Option<Py<PyNode>>> {
        let runtime = self.runtime()?;
        match runtime.top_level_window_for(&node.inner) {
            Some(window) => Ok(Some(Py::new(py, PyNode { inner: window, owner: self.instance_id })?)),
            None => Ok(None),
        }
    }

    // ---------------- Pointer minimal API ----------------

    /// Returns the current pointer position as a :class:`Point`.
    #[pyo3(text_signature = "(self)")]
    fn pointer_position(&self, py: Python<'_>) -> PyResult<Py<PyPoint>> {
        let runtime = self.runtime()?;
        let p = runtime.pointer_position().map_err(map_pointer_err)?;
        Py::new(py, PyPoint::from(p))
    }

    /// Resolves the deepest UI node at the given desktop point, or ``None`` when
    /// nothing is at the point. Raises if the platform cannot hit-test.
    #[pyo3(signature = (x, y), text_signature = "(self, x, y)")]
    fn element_at_point(&self, py: Python<'_>, x: f64, y: f64) -> PyResult<Option<Py<PyNode>>> {
        let runtime = self.runtime()?;
        match runtime.element_at_point(platynui_core::types::Point::new(x, y)) {
            Ok(Some(node)) => Ok(Some(Py::new(py, PyNode { inner: node, owner: self.instance_id })?)),
            Ok(None) => Ok(None),
            Err(err) => Err(pyo3::exceptions::PyRuntimeError::new_err(err.to_string())),
        }
    }

    /// Moves the pointer to ``point`` and returns the final position.
    #[pyo3(signature = (point, overrides=None), text_signature = "(self, point, overrides=None)")]
    fn pointer_move_to(
        &self,
        py: Python<'_>,
        point: PointInput,
        overrides: Option<PointerOverridesLike>,
    ) -> PyResult<Py<PyPoint>> {
        let p: core_rs::types::Point = point.0;
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        let new_pos = runtime.pointer_move_to(p, ov).map_err(map_pointer_err)?;
        Py::new(py, PyPoint::from(new_pos))
    }

    /// Performs a single click.
    ///
    /// ``point`` defaults to the current pointer location. ``button`` selects the
    /// button to use and ``overrides`` customises timing for this call.
    #[pyo3(signature = (point, button=None, overrides=None), text_signature = "(self, point, button=None, overrides=None)")]
    fn pointer_click(
        &self,
        point: Option<PointInput>,
        button: Option<PointerButtonLike>,
        overrides: Option<PointerOverridesLike>,
    ) -> PyResult<()> {
        let p: Option<core_rs::types::Point> = point.map(|r| r.0);
        let btn = button.map(std::convert::Into::into);
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.pointer_click(p, btn, ov).map_err(map_pointer_err)?;
        Ok(())
    }

    /// Performs ``clicks`` consecutive clicks at ``point``.
    #[pyo3(signature = (point=None, clicks=2, button=None, overrides=None), text_signature = "(self, point=None, clicks=2, button=None, overrides=None)")]
    fn pointer_multi_click(
        &self,
        point: Option<PointInput>,
        clicks: u32,
        button: Option<PointerButtonLike>,
        overrides: Option<PointerOverridesLike>,
    ) -> PyResult<()> {
        let p: Option<core_rs::types::Point> = point.map(|r| r.0);
        let btn = button.map(std::convert::Into::into);
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.pointer_multi_click(p, btn, clicks, ov).map_err(map_pointer_err)?;
        Ok(())
    }

    /// Performs a drag gesture from ``start`` to ``end``.
    #[pyo3(signature = (start, end, button=None, overrides=None), text_signature = "(self, start, end, button=None, overrides=None)")]
    fn pointer_drag(
        &self,
        start: PointInput,
        end: PointInput,
        button: Option<PointerButtonLike>,
        overrides: Option<PointerOverridesLike>,
    ) -> PyResult<()> {
        let s: core_rs::types::Point = start.0;
        let e: core_rs::types::Point = end.0;
        let btn = button.map(std::convert::Into::into);
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.pointer_drag(s, e, btn, ov).map_err(map_pointer_err)?;
        Ok(())
    }

    /// Presses the selected pointer button, optionally moving first.
    #[pyo3(signature = (point=None, button=None, overrides=None), text_signature = "(self, point=None, button=None, overrides=None)")]
    fn pointer_press(
        &self,
        point: Option<PointInput>,
        button: Option<PointerButtonLike>,
        overrides: Option<PointerOverridesLike>,
    ) -> PyResult<()> {
        let p = point.map(|r| r.0);
        let btn = button.map(std::convert::Into::into);
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.pointer_press(p, btn, ov).map_err(map_pointer_err)?;
        Ok(())
    }

    /// Releases the selected pointer button, optionally moving first.
    #[pyo3(signature = (point=None, button=None, overrides=None), text_signature = "(self, point=None, button=None, overrides=None)")]
    fn pointer_release(
        &self,
        point: Option<PointInput>,
        button: Option<PointerButtonLike>,
        overrides: Option<PointerOverridesLike>,
    ) -> PyResult<()> {
        let p: Option<core_rs::types::Point> = point.map(|r| r.0);
        let btn = button.map(std::convert::Into::into);
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.pointer_release(p, btn, ov).map_err(map_pointer_err)?;
        Ok(())
    }

    /// Scrolls by the horizontal/vertical deltas specified in ``delta``.
    #[pyo3(signature = (delta, overrides=None), text_signature = "(self, delta, overrides=None)")]
    fn pointer_scroll(&self, delta: ScrollLike, overrides: Option<PointerOverridesLike>) -> PyResult<()> {
        let (h, v) = match delta {
            ScrollLike::Tuple((h, v)) => (h, v),
        };
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.pointer_scroll(core_rs::platform::ScrollDelta::new(h, v), ov).map_err(map_pointer_err)?;
        Ok(())
    }

    // ---------------- Keyboard minimal API ----------------

    /// Types the provided sequence using the runtime keyboard DSL.
    ///
    /// ``sensitive=True`` keeps the sequence out of the error: it then gives
    /// only the position and the kind of failure, for a secret.
    #[pyo3(
        signature = (sequence, overrides=None, *, sensitive=false),
        text_signature = "(self, sequence, overrides=None, *, sensitive=False)"
    )]
    fn keyboard_type(&self, sequence: &str, overrides: Option<KeyboardOverridesLike>, sensitive: bool) -> PyResult<()> {
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.keyboard_type(sequence, ov).map_err(|err| map_keyboard_err(&err, sensitive))?;
        Ok(())
    }

    /// Presses all keys from ``sequence`` without releasing them.
    ///
    /// ``sensitive=True`` keeps the sequence out of the error: it then gives
    /// only the position and the kind of failure, for a secret.
    #[pyo3(
        signature = (sequence, overrides=None, *, sensitive=false),
        text_signature = "(self, sequence, overrides=None, *, sensitive=False)"
    )]
    fn keyboard_press(
        &self,
        sequence: &str,
        overrides: Option<KeyboardOverridesLike>,
        sensitive: bool,
    ) -> PyResult<()> {
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.keyboard_press(sequence, ov).map_err(|err| map_keyboard_err(&err, sensitive))?;
        Ok(())
    }

    /// Releases the keys listed in ``sequence``.
    ///
    /// ``sensitive=True`` keeps the sequence out of the error: it then gives
    /// only the position and the kind of failure, for a secret.
    #[pyo3(
        signature = (sequence, overrides=None, *, sensitive=false),
        text_signature = "(self, sequence, overrides=None, *, sensitive=False)"
    )]
    fn keyboard_release(
        &self,
        sequence: &str,
        overrides: Option<KeyboardOverridesLike>,
        sensitive: bool,
    ) -> PyResult<()> {
        let ov = overrides.map(Into::into);
        let runtime = self.runtime()?;
        runtime.keyboard_release(sequence, ov).map_err(|err| map_keyboard_err(&err, sensitive))?;
        Ok(())
    }

    /// Returns the list of key names recognised by the active keyboard device.
    #[pyo3(text_signature = "(self)")]
    fn keyboard_known_key_names(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let runtime = self.runtime()?;
        let names = runtime.keyboard_known_key_names().map_err(|e| KeyboardError::new_err(e.to_string()))?;
        let list = PyList::new(py, names)?;
        Ok(list.unbind())
    }

    // ---------------- Desktop & Focus ----------------

    /// Returns the desktop root node.
    fn desktop_node(&self, py: Python<'_>) -> PyResult<Py<PyNode>> {
        let runtime = self.runtime()?;
        let node = runtime.desktop_node();
        Py::new(py, PyNode { inner: node, owner: self.instance_id })
    }

    /// Returns a dictionary describing the desktop (bounds, monitors, platform names).
    fn desktop_info(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let runtime = self.runtime()?;
        let info = runtime.desktop_info();
        desktop_info_to_py(py, &info)
    }

    /// Sets focus to ``node``.
    fn focus(&self, node: &PyNode) -> PyResult<()> {
        let runtime = self.runtime()?;
        runtime.focus(&node.inner).map_err(map_focus_err)?;
        Ok(())
    }

    /// Brings the window associated with ``node`` to the foreground.
    ///
    /// When ``wait_ms`` is provided the call waits up to that many milliseconds
    /// for the window to become input ready if the platform reports readiness.
    #[pyo3(signature = (node, wait_ms=None), text_signature = "(self, node, wait_ms=None)")]
    fn bring_to_front(&self, node: &PyNode, wait_ms: Option<f64>) -> PyResult<()> {
        let runtime = self.runtime()?;
        match wait_ms {
            Some(ms) => {
                let dur = duration_from_millis(ms);
                runtime.bring_to_front_and_wait(&node.inner, dur).map_err(map_bring_err)?;
            }
            None => {
                runtime.bring_to_front(&node.inner).map_err(map_bring_err)?;
            }
        }
        Ok(())
    }

    // ---------------- Highlight & Screenshot ----------------

    /// Highlights one or more rectangles for ``duration_ms`` milliseconds.
    ///
    /// ``rects`` may be a single :class:`Rect` or any iterable producing rectangles.
    #[pyo3(signature = (rects, duration_ms=None), text_signature = "(self, rects, duration_ms=None)")]
    fn highlight(&self, rects: &Bound<'_, PyAny>, duration_ms: Option<f64>) -> PyResult<()> {
        let mut all: Vec<platynui_core::types::Rect> = Vec::new();
        // Fast path: single Rect passed directly
        if let Ok(inp) = rects.extract::<RectInput>() {
            all.push(inp.0);
        } else {
            // Fallback: consume any iterable of Rects
            let iter = PyIterator::from_object(rects)?;
            for item in iter {
                let any = item?;
                if let Ok(inp) = any.extract::<RectInput>() {
                    all.push(inp.0);
                } else {
                    let r: PyRef<PyRect> = any.extract()?;
                    all.push(r.as_inner());
                }
            }
        }
        let mut req = HighlightRequest::from_rects(all);
        if let Some(ms) = duration_ms {
            req = req.with_duration(duration_from_millis(ms));
        }
        let runtime = self.runtime()?;
        runtime.highlight(&req).map_err(map_platform_err)?;
        Ok(())
    }

    /// Clears a previously shown highlight overlay when supported by the platform.
    fn clear_highlight(&self) -> PyResult<()> {
        let runtime = self.runtime()?;
        runtime.clear_highlight().map_err(map_platform_err)?;
        Ok(())
    }

    /// Captures a screenshot and returns the encoded image bytes.
    ///
    /// ``rect`` limits the capture area; ``mime_type`` currently accepts only
    /// ``"image/png"``.
    #[pyo3(signature = (rect=None, mime_type=None), text_signature = "(self, rect=None, mime_type=None)")]
    fn screenshot(&self, py: Python<'_>, rect: Option<RectInput>, mime_type: Option<&str>) -> PyResult<Py<PyAny>> {
        let effective_mime = mime_type.unwrap_or("image/png");
        if !effective_mime.eq_ignore_ascii_case("image/png") {
            return Err(PyTypeError::new_err("unsupported mime_type; only 'image/png' is supported"));
        }
        let request = rect.map_or_else(ScreenshotRequest::entire_display, |r| ScreenshotRequest::with_region(r.0));
        let runtime = self.runtime()?;
        let shot = runtime.screenshot(&request).map_err(map_platform_err)?;
        let encoded = encode_png(&shot)?;
        let pybytes = pyo3::types::PyBytes::new(py, &encoded);
        Ok(pybytes.into_pyobject(py)?.unbind().into_any())
    }
}

// ---------------- Conversions ----------------

fn ui_value_to_py(py: Python<'_>, value: &core_rs::ui::value::UiValue) -> PyResult<Py<PyAny>> {
    use core_rs::ui::value::UiValue as V;
    Ok(match value {
        V::Null => py.None(),
        V::Bool(b) => pyo3::types::PyBool::new(py, *b).to_owned().into(),
        V::Integer(i) => i.into_pyobject(py)?.unbind().into_any(),
        V::Number(n) => n.into_pyobject(py)?.unbind().into_any(),
        V::String(s) => s.clone().into_pyobject(py)?.unbind().into_any(),
        V::Array(items) => {
            let list = PyList::empty(py);
            for it in items {
                list.append(ui_value_to_py(py, it)?)?;
            }
            list.into_pyobject(py)?.unbind().into_any()
        }
        V::Object(map) => {
            let dict = PyDict::new(py);
            for (k, v) in map {
                dict.set_item(k, ui_value_to_py(py, v)?)?;
            }
            dict.into_pyobject(py)?.unbind().into_any()
        }
        V::Point(p) => Py::new(py, PyPoint::from(*p))?.into_any(),
        V::Size(s) => Py::new(py, PySize::from(*s))?.into_any(),
        V::Rect(r) => Py::new(py, PyRect::from(*r))?.into_any(),
    })
}

/// Convert a runtime `EvaluationItem` into its Python representation.
/// - Node      -> `platynui_native.UiNode`
/// - Attribute -> `platynui_native.EvaluatedAttribute`
/// - Value     -> native Python value via `ui_value_to_py`
fn evaluation_item_to_py(py: Python<'_>, item: &runtime_rs::EvaluationItem, owner_id: u64) -> PyResult<Py<PyAny>> {
    Ok(match item {
        runtime_rs::EvaluationItem::Node(n) => {
            // Clone Arc to create a Python-visible node wrapper
            let py_node = PyNode { inner: n.clone(), owner: owner_id };
            Py::new(py, py_node)?.into_any()
        }
        runtime_rs::EvaluationItem::Attribute(a) => {
            let ns = a.namespace.as_str().to_string();
            let name = a.name.clone();
            let value = ui_value_to_py(py, &a.value)?;
            let owner = Py::new(py, PyNode { inner: a.owner.clone(), owner: owner_id })?;
            Py::new(py, PyEvaluatedAttribute::new(ns, name, value, Some(owner.into_any())))?.into_any()
        }
        runtime_rs::EvaluationItem::Value(v) => ui_value_to_py(py, v)?,
    })
}

fn rect_to_py(py: Python<'_>, r: &core_rs::types::Rect) -> PyResult<Py<PyAny>> {
    Py::new(py, PyRect::from(*r)).map(pyo3::Py::into_any)
}

fn desktop_info_to_py(py: Python<'_>, info: &core_rs::platform::DesktopInfo) -> PyResult<Py<PyAny>> {
    let dict = PyDict::new(py);
    dict.set_item("runtime_id", info.runtime_id.as_str())?;
    dict.set_item("name", &info.name)?;
    dict.set_item("technology", info.technology.as_str())?;
    dict.set_item("bounds", rect_to_py(py, &info.bounds)?)?;
    dict.set_item("os_name", &info.os_name)?;
    dict.set_item("os_version", &info.os_version)?;

    let monitors = PyList::empty(py);
    for m in &info.monitors {
        let md = PyDict::new(py);
        md.set_item("id", &m.id)?;
        if let Some(name) = &m.name {
            md.set_item("name", name)?;
        } else {
            md.set_item("name", py.None())?;
        }
        md.set_item("bounds", rect_to_py(py, &m.bounds)?)?;
        md.set_item("is_primary", m.is_primary)?;
        if let Some(scale) = m.scale_factor {
            md.set_item("scale_factor", scale)?;
        } else {
            md.set_item("scale_factor", py.None())?;
        }
        monitors.append(md)?;
    }
    dict.set_item("monitors", monitors)?;
    Ok(dict.into_pyobject(py)?.unbind().into_any())
}

fn to_rgba_bytes(shot: &core_rs::platform::Screenshot) -> Vec<u8> {
    match shot.format {
        PixelFormat::Rgba8 => shot.pixels.clone(),
        PixelFormat::Bgra8 => {
            let mut converted = shot.pixels.clone();
            for chunk in converted.as_chunks_mut::<4>().0 {
                chunk.swap(0, 2);
            }
            converted
        }
    }
}

fn encode_png(shot: &core_rs::platform::Screenshot) -> PyResult<Vec<u8>> {
    use png::{BitDepth, ColorType, Encoder};
    let mut data = Vec::new();
    let mut encoder = Encoder::new(&mut data, shot.width, shot.height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| PyTypeError::new_err(format!("png header error: {e}")))?;
    let rgba = to_rgba_bytes(shot);
    writer.write_image_data(&rgba).map_err(|e| PyTypeError::new_err(format!("png encode error: {e}")))?;
    drop(writer);
    Ok(data)
}

// ---------------- RuntimeConfig parsing ----------------

/// The top-level buckets of the construction-time ``config`` dict.
const CONFIG_BUCKETS: [&str; 2] = ["platform", "providers"];

/// Parse the construction-time ``config`` dict into a [`RuntimeConfig`].
///
/// Reads the two top-level buckets ``platform`` and ``providers``. What it
/// cannot pass on to the components is dropped with a warning: another
/// top-level key, a bucket that is not a dict, a key that is not a string and
/// a value of an unsupported type. An absent bucket yields an empty section,
/// so an empty (or `None`) dict is equivalent to [`RuntimeConfig::default`] —
/// the environment-driven behaviour.
fn parse_runtime_config(config: &Bound<'_, PyDict>) -> core_rs::config::RuntimeConfig {
    for key in config.keys() {
        match key.extract::<String>() {
            Ok(name) if CONFIG_BUCKETS.contains(&name.as_str()) => {}
            Ok(name) => tracing::warn!(
                key = %name,
                "unknown top-level configuration key; it is ignored (the buckets are platform and providers)"
            ),
            Err(_) => warn_non_string_config_key(None, &key),
        }
    }
    let [platform, providers] = CONFIG_BUCKETS.map(|bucket| config_section(config, bucket));
    core_rs::config::RuntimeConfig::new(platform, providers)
}

/// Read one top-level bucket (`platform` / `providers`) as a [`ConfigMap`].
/// A missing bucket, or one whose value is not a dict, yields an empty map.
fn config_section(config: &Bound<'_, PyDict>, bucket: &str) -> core_rs::config::ConfigMap {
    match config.get_item(bucket) {
        Ok(Some(value)) => {
            if let Ok(dict) = value.cast::<PyDict>() {
                pydict_to_config_map(dict, bucket)
            } else {
                tracing::warn!(
                    key = %bucket,
                    expected = "dict",
                    found = %py_type_name(&value),
                    "configuration bucket is not a dict; it is ignored"
                );
                core_rs::config::ConfigMap::new()
            }
        }
        _ => core_rs::config::ConfigMap::new(),
    }
}

/// Convert a Python `dict` found at the dotted `path` into a [`ConfigMap`],
/// recursively.
///
/// Non-string keys and values of an unsupported type are skipped with a
/// warning that names their dotted path and Python type, never an error.
fn pydict_to_config_map(dict: &Bound<'_, PyDict>, path: &str) -> core_rs::config::ConfigMap {
    let mut map = core_rs::config::ConfigMap::new();
    for (key, value) in dict.iter() {
        let Ok(key) = key.extract::<String>() else {
            warn_non_string_config_key(Some(path), &key);
            continue;
        };
        let key_path = format!("{path}.{key}");
        if let Some(parsed) = py_to_config_value(&value, &key_path) {
            map.insert(key, parsed);
        } else {
            warn_unsupported_config_value(&key_path, &value);
        }
    }
    map
}

/// The name of a Python value's type, as `type(value).__name__` gives it.
fn py_type_name(value: &Bound<'_, PyAny>) -> String {
    value.get_type().name().map_or_else(|_| "?".to_owned(), |name| name.to_string())
}

/// A Python value's `repr()`, for messages.
fn py_repr(value: &Bound<'_, PyAny>) -> String {
    value.repr().map_or_else(|_| "?".to_owned(), |text| text.to_string())
}

fn warn_non_string_config_key(parent: Option<&str>, key: &Bound<'_, PyAny>) {
    let shown = py_repr(key);
    let path = parent.map_or_else(|| shown.clone(), |parent| format!("{parent}.{shown}"));
    tracing::warn!(
        key = %path,
        found = %py_type_name(key),
        "configuration key is not a string; its setting is ignored"
    );
}

fn warn_unsupported_config_value(path: &str, value: &Bound<'_, PyAny>) {
    tracing::warn!(
        key = %path,
        found = %py_type_name(value),
        "configuration value has an unsupported type; the setting is ignored"
    );
}

/// Convert a single Python value found at the dotted `path` into a
/// [`ConfigValue`], or `None` when the type is not representable.
fn py_to_config_value(value: &Bound<'_, PyAny>, path: &str) -> Option<core_rs::config::ConfigValue> {
    use core_rs::config::ConfigValue;
    // `str`
    if let Ok(text) = value.cast::<PyString>() {
        return Some(ConfigValue::Str(text.to_string_lossy().into_owned()));
    }
    // `bool` MUST be checked before `int`: Python `bool` is a subclass of `int`,
    // so an `int` extraction would otherwise capture `True`/`False` as `1`/`0`.
    if value.is_instance_of::<PyBool>() {
        return value.extract::<bool>().ok().map(ConfigValue::Bool);
    }
    // `int`
    if let Ok(int) = value.extract::<i64>() {
        return Some(ConfigValue::Int(int));
    }
    // `float`
    if let Ok(float) = value.extract::<f64>() {
        return Some(ConfigValue::Float(float));
    }
    // nested `dict`
    if let Ok(dict) = value.cast::<PyDict>() {
        return Some(ConfigValue::Map(pydict_to_config_map(dict, path)));
    }
    // `list` / `tuple`
    if let Ok(list) = value.cast::<PyList>() {
        return Some(ConfigValue::List(py_sequence_to_config_values(list.iter(), path)));
    }
    if let Ok(tuple) = value.cast::<PyTuple>() {
        return Some(ConfigValue::List(py_sequence_to_config_values(tuple.iter(), path)));
    }
    None
}

/// Convert the elements of the sequence at the dotted `path` into a
/// `Vec<ConfigValue>`, skipping elements of an unsupported type with a warning
/// that names `path[index]` and the Python type.
fn py_sequence_to_config_values<'py>(
    items: impl Iterator<Item = Bound<'py, PyAny>>,
    path: &str,
) -> Vec<core_rs::config::ConfigValue> {
    items
        .enumerate()
        .filter_map(|(index, item)| {
            let item_path = format!("{path}[{index}]");
            let parsed = py_to_config_value(&item, &item_path);
            if parsed.is_none() {
                warn_unsupported_config_value(&item_path, &item);
            }
            parsed
        })
        .collect()
}

// ---------------- Error mapping ----------------

// `map_err` callback; it receives the error by value.
#[allow(clippy::needless_pass_by_value)]
fn map_provider_err(err: core_rs::provider::ProviderError) -> PyErr {
    ProviderError::new_err(err.to_string())
}
// `map_err` callback; it receives the error by value.
#[allow(clippy::needless_pass_by_value)]
fn map_eval_err(err: runtime_rs::EvaluateError) -> PyErr {
    EvaluationError::new_err(err.to_string())
}
// `map_err` callback; it receives the error by value.
#[allow(clippy::needless_pass_by_value)]
fn map_pointer_err(err: runtime_rs::PointerError) -> PyErr {
    PointerError::new_err(err.to_string())
}
/// A keyboard failure as a Python `KeyboardError`: with the character or key
/// and the device's reason, or, for a secret (`sensitive`), only the position
/// and the kind of failure.
fn map_keyboard_err(err: &runtime_rs::runtime::KeyboardActionError, sensitive: bool) -> PyErr {
    if sensitive {
        KeyboardError::new_err(err.sensitive().to_string())
    } else {
        KeyboardError::new_err(err.to_string())
    }
}

// `map_err` callback; it receives the error by value.
#[allow(clippy::needless_pass_by_value)]
fn map_focus_err(err: runtime_rs::runtime::FocusError) -> PyErr {
    PatternError::new_err(err.to_string())
}

// `map_err` callback; it receives the error by value.
#[allow(clippy::needless_pass_by_value)]
fn map_platform_err(err: core_rs::platform::PlatformError) -> PyErr {
    ProviderError::new_err(err.to_string())
}

// `map_err` callback; it receives the error by value.
#[allow(clippy::needless_pass_by_value)]
fn map_bring_err(err: runtime_rs::runtime::BringToFrontError) -> PyErr {
    // Reuse PatternError for simplicity; include the runtime id and message
    PatternError::new_err(err.to_string())
}

// ---------------- Internal helpers ----------------

/// Extracts a pattern name string from either a ``str`` or a pattern ``type`` argument.
///
/// For pattern classes, reads the ``pattern_name`` class attribute (Reverse-DNS
/// identifier such as ``"org.platynui.patterns.Focusable"``).
fn pattern_name_from_arg(arg: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(s) = arg.extract::<String>() {
        return Ok(s);
    }
    if let Ok(ty) = arg.cast::<PyType>() {
        let attr = ty.getattr("pattern_name").map_err(|_| {
            PyTypeError::new_err(format!(
                "pattern type {} is missing the `pattern_name` class attribute",
                ty.name().map_or_else(|_| "<unknown>".to_string(), |n| n.to_string())
            ))
        })?;
        return attr.extract::<String>();
    }
    Err(PyTypeError::new_err("expected a pattern name string or pattern type"))
}

fn pattern_object(py: Python<'_>, node: &Arc<dyn core_rs::ui::UiNode>, pattern_name: &str) -> Option<Py<PyAny>> {
    match pattern_name {
        core_rs::ui::pattern_names::FOCUSABLE => {
            Py::new(py, PyFocusable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::ACTIVATABLE => {
            Py::new(py, PyActivatable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::MINIMIZABLE => {
            Py::new(py, PyMinimizable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::MAXIMIZABLE => {
            Py::new(py, PyMaximizable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::RESTORABLE => {
            Py::new(py, PyRestorable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::CLOSEABLE => {
            Py::new(py, PyCloseable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::MOVABLE => {
            Py::new(py, PyMovable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::RESIZABLE => {
            Py::new(py, PyResizable { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        core_rs::ui::pattern_names::RESPONSIVE => {
            Py::new(py, PyResponsive { node: node.clone() }).ok().map(pyo3::Py::into_any)
        }
        _ => None,
    }
}

// ---------------- Module init ----------------

// ---------------- Exceptions ----------------

// Base error for all PlatynUI-related exceptions
pyo3::create_exception!(runtime, PlatynUiError, PyException);
// Specific errors deriving from PlatynUiError for finer-grained handling
pyo3::create_exception!(runtime, EvaluationError, PlatynUiError);
pyo3::create_exception!(runtime, ProviderError, PlatynUiError);
pyo3::create_exception!(runtime, PointerError, PlatynUiError);
pyo3::create_exception!(runtime, KeyboardError, PlatynUiError);
pyo3::create_exception!(runtime, PatternError, PlatynUiError);
pyo3::create_exception!(runtime, AttributeNotFoundError, PlatynUiError);

/// Register all runtime types and functions directly into the module (no submodule).
pub fn register_types(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRuntime>()?;
    m.add_class::<PyNode>()?;
    m.add_class::<PyNodeChildrenIterator>()?;
    m.add_class::<PyNodeAttributesIterator>()?;
    m.add_class::<PyEvaluationIterator>()?;
    m.add_class::<PyAttribute>()?;
    m.add_class::<PyEvaluatedAttribute>()?;
    m.add_class::<PyFocusable>()?;
    m.add_class::<PyActivatable>()?;
    m.add_class::<PyMinimizable>()?;
    m.add_class::<PyMaximizable>()?;
    m.add_class::<PyRestorable>()?;
    m.add_class::<PyCloseable>()?;
    m.add_class::<PyMovable>()?;
    m.add_class::<PyResizable>()?;
    m.add_class::<PyResponsive>()?;
    m.add_class::<PyPointerOverrides>()?;
    m.add_class::<PyPointerSettings>()?;
    m.add_class::<PyPointerProfile>()?;
    m.add_class::<PyKeyboardOverrides>()?;
    m.add_class::<PyKeyboardProfile>()?;
    // Pointer motion mode enum (IntEnum)
    {
        let enum_mod = PyModule::import(py, "enum")?;
        let int_enum = enum_mod.getattr("IntEnum")?;
        let dict = PyDict::new(py);
        dict.set_item("DIRECT", 0)?;
        dict.set_item("LINEAR", 1)?;
        dict.set_item("BEZIER", 2)?;
        dict.set_item("OVERSHOOT", 3)?;
        dict.set_item("JITTER", 4)?;
        let args = ("PointerMotionMode", dict);
        let py_enum = int_enum.call1(args)?;
        m.add("PointerMotionMode", py_enum)?;
    }
    {
        let enum_mod = PyModule::import(py, "enum")?;
        let int_enum = enum_mod.getattr("IntEnum")?;
        let dict = PyDict::new(py);
        dict.set_item("CONSTANT", 0)?;
        dict.set_item("EASE_IN", 1)?;
        dict.set_item("EASE_OUT", 2)?;
        dict.set_item("SMOOTH_STEP", 3)?;
        let args = ("PointerAccelerationProfile", dict);
        let py_enum = int_enum.call1(args)?;
        m.add("PointerAccelerationProfile", py_enum)?;
    }
    // Create a Python IntEnum for pointer buttons: 1=LEFT, 2=MIDDLE, 3=RIGHT
    {
        let enum_mod = PyModule::import(py, "enum")?;
        let int_enum = enum_mod.getattr("IntEnum")?;
        let dict = PyDict::new(py);
        dict.set_item("LEFT", 1)?;
        dict.set_item("MIDDLE", 2)?;
        dict.set_item("RIGHT", 3)?;
        let args = ("PointerButton", dict);
        let py_enum = int_enum.call1(args)?;
        m.add("PointerButton", py_enum)?;
    }
    // exceptions
    m.add("EvaluationError", py.get_type::<EvaluationError>())?;
    m.add("ProviderError", py.get_type::<ProviderError>())?;
    m.add("PointerError", py.get_type::<PointerError>())?;
    m.add("KeyboardError", py.get_type::<KeyboardError>())?;
    m.add("PatternError", py.get_type::<PatternError>())?;
    m.add("PlatynUiError", py.get_type::<PlatynUiError>())?;
    m.add("AttributeNotFoundError", py.get_type::<AttributeNotFoundError>())?;

    Ok(())
}

#[derive(FromPyObject)]
pub enum RectLike<'py> {
    Tuple((f64, f64, f64, f64)),
    Rect(PyRef<'py, PyRect>),
}

impl From<RectLike<'_>> for core_rs::types::Rect {
    fn from(like: RectLike<'_>) -> Self {
        match like {
            RectLike::Tuple((x, y, w, h)) => core_rs::types::Rect::new(x, y, w, h),
            RectLike::Rect(rect) => rect.as_inner(),
        }
    }
}

// ---------------- Helpers ----------------

fn dict_get<'py>(d: &Bound<'py, PyDict>, key: &str) -> Option<Bound<'py, PyAny>> {
    d.get_item(key).ok().flatten()
}

/// Reads the values of a profile, settings or overrides dict.
///
/// Each read names its key. A value of the wrong type raises `TypeError`
/// naming the key and the expected type; `None` counts as absent.
/// [`ProfileDict::unknown_keys`] lists the keys no read named.
struct ProfileDict<'a, 'py> {
    dict: &'a Bound<'py, PyDict>,
    read: Vec<&'static str>,
}

impl<'a, 'py> ProfileDict<'a, 'py> {
    fn new(dict: &'a Bound<'py, PyDict>) -> Self {
        Self { dict, read: Vec::new() }
    }

    /// The value under `key`; `None` when it is absent or `None`.
    fn get(&mut self, key: &'static str) -> Option<Bound<'py, PyAny>> {
        self.read.push(key);
        dict_get(self.dict, key).filter(|value| !value.is_none())
    }

    /// The value under `key` as a `T`, described to the user as `expected`.
    fn typed<T>(&mut self, key: &'static str, expected: &str) -> PyResult<Option<T>>
    where
        T: for<'b> FromPyObject<'b, 'py>,
    {
        self.get(key)
            .map(|value| {
                value.extract::<T>().map_err(|_| {
                    PyTypeError::new_err(format!(
                        "{key} must be {expected}, got {} {}",
                        py_type_name(&value),
                        py_repr(&value)
                    ))
                })
            })
            .transpose()
    }

    fn number(&mut self, key: &'static str) -> PyResult<Option<f64>> {
        self.typed(key, "a number")
    }

    fn flag(&mut self, key: &'static str) -> PyResult<Option<bool>> {
        self.typed(key, "a bool")
    }

    fn count(&mut self, key: &'static str) -> PyResult<Option<u32>> {
        self.typed(key, "a non-negative integer")
    }

    fn pair(&mut self, key: &'static str) -> PyResult<Option<(f64, f64)>> {
        self.typed(key, "a tuple of two numbers")
    }

    /// The keys no read named, as given; a key that is not a string in its
    /// `repr()` form.
    fn unknown_keys(&self) -> Vec<String> {
        self.dict
            .keys()
            .iter()
            .filter_map(|key| match key.extract::<String>() {
                Ok(name) if self.read.contains(&name.as_str()) => None,
                Ok(name) => Some(name),
                Err(_) => Some(py_repr(&key)),
            })
            .collect()
    }
}

/// Warns for each key of a [`ProfileDict`] that no read named, and delivers the
/// warnings at once, from the call that received the dict.
macro_rules! warn_unknown_profile_keys {
    ($reader:expr, $message:literal) => {{
        let unknown = $reader.unknown_keys();
        for key in &unknown {
            tracing::warn!(key = %key, $message);
        }
        if !unknown.is_empty() {
            crate::log_bridge::deliver($reader.dict.py());
        }
    }};
}

/// Extracts a `*Like` argument: a dict through its reader, whose errors name
/// the key, and anything else as the class.
macro_rules! dict_or_class {
    ($like:ident, $input:ty) => {
        impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for $like<'py> {
            type Error = PyErr;
            fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
                if ob.is_instance_of::<PyDict>() {
                    <$input as pyo3::FromPyObject<'a, 'py>>::extract(ob).map(Self::Dict)
                } else {
                    ob.extract().map(Self::Class).map_err(Into::into)
                }
            }
        }
    };
}

// -------- Like helpers for Point/Rect (tuple/list/dict/instances) --------

// Negative and NaN inputs become 0, huge ones saturate and the fraction is truncated;
// that `as` behaviour is the intended conversion of Python millisecond values.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn duration_from_millis(ms: f64) -> std::time::Duration {
    std::time::Duration::from_millis(ms.max(0.0) as u64)
}

// Negative and NaN inputs become 0, huge ones saturate and the fraction is truncated;
// that `as` behaviour is the intended conversion of Python microsecond values.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn duration_from_micros(us: f64) -> std::time::Duration {
    std::time::Duration::from_micros(us.max(0.0) as u64)
}

// Whole milliseconds as a Python float; durations beyond 2^53 ms (about 285,000 years)
// round, which is irrelevant for input timings.
#[allow(clippy::cast_precision_loss)]
fn duration_as_millis_f64(duration: std::time::Duration) -> f64 {
    duration.as_millis() as f64
}

// Whole microseconds as a Python float; durations beyond 2^53 us (about 285 years)
// round, which is irrelevant for input timings.
#[allow(clippy::cast_precision_loss)]
fn duration_as_micros_f64(duration: std::time::Duration) -> f64 {
    duration.as_micros() as f64
}

fn pointer_button_to_int(button: core_rs::platform::PointerButton) -> u16 {
    match button {
        core_rs::platform::PointerButton::Left => 1,
        core_rs::platform::PointerButton::Middle => 2,
        core_rs::platform::PointerButton::Right => 3,
        core_rs::platform::PointerButton::Other(code) => code,
    }
}

fn pointer_motion_mode_from_int(value: i32) -> Option<core_rs::platform::PointerMotionMode> {
    match value {
        0 => Some(core_rs::platform::PointerMotionMode::Direct),
        1 => Some(core_rs::platform::PointerMotionMode::Linear),
        2 => Some(core_rs::platform::PointerMotionMode::Bezier),
        3 => Some(core_rs::platform::PointerMotionMode::Overshoot),
        4 => Some(core_rs::platform::PointerMotionMode::Jitter),
        _ => None,
    }
}

fn pointer_motion_mode_to_str(mode: core_rs::platform::PointerMotionMode) -> &'static str {
    match mode {
        core_rs::platform::PointerMotionMode::Direct => "direct",
        core_rs::platform::PointerMotionMode::Linear => "linear",
        core_rs::platform::PointerMotionMode::Bezier => "bezier",
        core_rs::platform::PointerMotionMode::Overshoot => "overshoot",
        core_rs::platform::PointerMotionMode::Jitter => "jitter",
    }
}

fn pointer_motion_mode_to_int(mode: core_rs::platform::PointerMotionMode) -> i32 {
    match mode {
        core_rs::platform::PointerMotionMode::Direct => 0,
        core_rs::platform::PointerMotionMode::Linear => 1,
        core_rs::platform::PointerMotionMode::Bezier => 2,
        core_rs::platform::PointerMotionMode::Overshoot => 3,
        core_rs::platform::PointerMotionMode::Jitter => 4,
    }
}

fn pointer_motion_mode_to_py(py: Python<'_>, mode: core_rs::platform::PointerMotionMode) -> PyResult<Py<PyAny>> {
    let module = PyModule::import(py, "platynui_native")?;
    let enum_cls = module.getattr("PointerMotionMode")?;
    let value = pointer_motion_mode_to_int(mode);
    Ok(enum_cls.call1((value,))?.unbind().into_any())
}

fn pointer_acceleration_from_int(value: i32) -> Option<core_rs::platform::PointerAccelerationProfile> {
    match value {
        0 => Some(core_rs::platform::PointerAccelerationProfile::Constant),
        1 => Some(core_rs::platform::PointerAccelerationProfile::EaseIn),
        2 => Some(core_rs::platform::PointerAccelerationProfile::EaseOut),
        3 => Some(core_rs::platform::PointerAccelerationProfile::SmoothStep),
        _ => None,
    }
}

fn pointer_acceleration_to_int(profile: core_rs::platform::PointerAccelerationProfile) -> i32 {
    match profile {
        core_rs::platform::PointerAccelerationProfile::Constant => 0,
        core_rs::platform::PointerAccelerationProfile::EaseIn => 1,
        core_rs::platform::PointerAccelerationProfile::EaseOut => 2,
        core_rs::platform::PointerAccelerationProfile::SmoothStep => 3,
    }
}

fn pointer_acceleration_to_py(
    py: Python<'_>,
    profile: core_rs::platform::PointerAccelerationProfile,
) -> PyResult<Py<PyAny>> {
    let module = PyModule::import(py, "platynui_native")?;
    let enum_cls = module.getattr("PointerAccelerationProfile")?;
    let value = pointer_acceleration_to_int(profile);
    Ok(enum_cls.call1((value,))?.unbind().into_any())
}

fn ci_get<'py>(d: &Bound<'py, PyDict>, k: &str) -> Option<Bound<'py, PyAny>> {
    if let Some(v) = dict_get(d, k) {
        return Some(v);
    }
    let k2 = k.to_ascii_uppercase();
    dict_get(d, k2.as_str())
}

#[derive(Clone, Copy)]
pub struct PointInput(pub core_rs::types::Point);

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for PointInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(p) = ob.extract::<PyRef<PyPoint>>() {
            return Ok(PointInput(p.as_inner()));
        }
        if let Ok((x, y)) = ob.extract::<(f64, f64)>() {
            return Ok(PointInput(core_rs::types::Point::new(x, y)));
        }
        if let Ok(seq) = ob.extract::<Vec<f64>>()
            && seq.len() == 2
        {
            return Ok(PointInput(core_rs::types::Point::new(seq[0], seq[1])));
        }
        if let Ok(d) = ob.cast::<PyDict>() {
            let x = ci_get(&d, "x").and_then(|v| v.extract::<f64>().ok());
            let y = ci_get(&d, "y").and_then(|v| v.extract::<f64>().ok());
            if let (Some(x), Some(y)) = (x, y) {
                return Ok(PointInput(core_rs::types::Point::new(x, y)));
            }
        }
        Err(PyTypeError::new_err("invalid point: expected Point | (x, y) | {x, y}"))
    }
}

pub struct RectInput(pub core_rs::types::Rect);

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for RectInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(r) = ob.extract::<PyRef<PyRect>>() {
            return Ok(RectInput(r.as_inner()));
        }
        if let Ok((x, y, w, h)) = ob.extract::<(f64, f64, f64, f64)>() {
            return Ok(RectInput(core_rs::types::Rect::new(x, y, w, h)));
        }
        if let Ok(seq) = ob.extract::<Vec<f64>>()
            && seq.len() == 4
        {
            return Ok(RectInput(core_rs::types::Rect::new(seq[0], seq[1], seq[2], seq[3])));
        }
        if let Ok(d) = ob.cast::<PyDict>() {
            let x = ci_get(&d, "x").and_then(|v| v.extract::<f64>().ok());
            let y = ci_get(&d, "y").and_then(|v| v.extract::<f64>().ok());
            let w = ci_get(&d, "width").and_then(|v| v.extract::<f64>().ok());
            let h = ci_get(&d, "height").and_then(|v| v.extract::<f64>().ok());
            if let (Some(x), Some(y), Some(w), Some(h)) = (x, y, w, h) {
                return Ok(RectInput(core_rs::types::Rect::new(x, y, w, h)));
            }
        }
        Err(PyTypeError::new_err("invalid rect: expected Rect | (x, y, w, h) | {x, y, width, height}"))
    }
}

#[derive(Clone, Copy)]
pub struct SizeInput(pub core_rs::types::Size);

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for SizeInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(s) = ob.extract::<PyRef<PySize>>() {
            return Ok(SizeInput(s.as_inner()));
        }
        if let Ok((w, h)) = ob.extract::<(f64, f64)>() {
            return Ok(SizeInput(core_rs::types::Size::new(w, h)));
        }
        if let Ok(seq) = ob.extract::<Vec<f64>>()
            && seq.len() == 2
        {
            return Ok(SizeInput(core_rs::types::Size::new(seq[0], seq[1])));
        }
        if let Ok(d) = ob.cast::<PyDict>() {
            let w = ci_get(&d, "width").or_else(|| ci_get(&d, "w")).and_then(|v| v.extract::<f64>().ok());
            let h = ci_get(&d, "height").or_else(|| ci_get(&d, "h")).and_then(|v| v.extract::<f64>().ok());
            if let (Some(w), Some(h)) = (w, h) {
                return Ok(SizeInput(core_rs::types::Size::new(w, h)));
            }
        }
        Err(PyTypeError::new_err("invalid size: expected Size | (width, height) | {width, height}"))
    }
}

// ---------------- FromPyObject-friendly wrappers ----------------

#[derive(FromPyObject)]
pub enum PointerButtonLike {
    Int(u16),
}

impl From<PointerButtonLike> for core_rs::platform::PointerButton {
    fn from(v: PointerButtonLike) -> Self {
        match v {
            // Ints map 1=Left, 2=Middle, 3=Right, else Other(n). This also covers IntEnum instances.
            PointerButtonLike::Int(n) => match n {
                1 => Self::Left,
                2 => Self::Middle,
                3 => Self::Right,
                _ => Self::Other(n),
            },
        }
    }
}

#[derive(Clone, Copy, FromPyObject)]
pub enum ScrollLike {
    Tuple((f64, f64)),
}

#[derive(Clone, Copy)]
pub struct PointerMotionModeInput(pub core_rs::platform::PointerMotionMode);

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for PointerMotionModeInput {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(value) = ob.extract::<i32>() {
            return pointer_motion_mode_from_int(value)
                .map(PointerMotionModeInput)
                .ok_or_else(|| PyTypeError::new_err(format!("unknown pointer motion mode value {value}")));
        }

        if let Ok(attr) = ob.getattr("value")
            && let Ok(value) = attr.extract::<i32>()
        {
            return pointer_motion_mode_from_int(value)
                .map(PointerMotionModeInput)
                .ok_or_else(|| PyTypeError::new_err(format!("unknown pointer motion mode value {value}")));
        }

        Err(PyTypeError::new_err("pointer motion mode must be PointerMotionMode enum value"))
    }
}

impl From<PointerMotionModeInput> for core_rs::platform::PointerMotionMode {
    fn from(value: PointerMotionModeInput) -> Self {
        value.0
    }
}

#[derive(Clone, Copy)]
pub struct PointerAccelerationInput(pub core_rs::platform::PointerAccelerationProfile);

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for PointerAccelerationInput {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(value) = ob.extract::<i32>() {
            return pointer_acceleration_from_int(value)
                .map(PointerAccelerationInput)
                .ok_or_else(|| PyTypeError::new_err(format!("unknown pointer acceleration value {value}")));
        }

        if let Ok(attr) = ob.getattr("value")
            && let Ok(value) = attr.extract::<i32>()
        {
            return pointer_acceleration_from_int(value)
                .map(PointerAccelerationInput)
                .ok_or_else(|| PyTypeError::new_err(format!("unknown pointer acceleration value {value}")));
        }

        Err(PyTypeError::new_err("pointer acceleration profile must be PointerAccelerationProfile enum value"))
    }
}

impl From<PointerAccelerationInput> for core_rs::platform::PointerAccelerationProfile {
    fn from(value: PointerAccelerationInput) -> Self {
        value.0
    }
}

// ---------------- Concrete overrides classes (Python-visible) ----------------

/// Per-action pointer overrides used to adjust movement, timing, and behaviour.
#[pyclass(module = "platynui_native", name = "PointerOverrides")]
pub struct PyPointerOverrides {
    pub(crate) inner: runtime_rs::PointerOverrides,
}

#[pymethods]
impl PyPointerOverrides {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (*,
        origin=None,
        motion=None,
        steps_per_pixel=None,
        speed_factor=None,
        acceleration_profile=None,
        max_move_duration_ms=None,
        move_time_per_pixel_us=None,
        after_move_delay_ms=None,
        after_input_delay_ms=None,
        press_release_delay_ms=None,
        after_click_delay_ms=None,
        before_next_click_delay_ms=None,
        multi_click_delay_ms=None,
        overshoot_ratio=None,
        overshoot_settle_steps=None,
        curve_amplitude=None,
        jitter_amplitude=None,
        jitter_frequency=None,
        ensure_move_position=None,
        ensure_move_threshold=None,
        ensure_move_timeout_ms=None,
        scroll_step=None,
        scroll_delay_ms=None,
        approach_steps=None,
        approach_interval_ms=None,
    ))]
    /// Creates overrides that can be passed to pointer-related runtime calls.
    fn new(
        origin: Option<OriginInput>,
        motion: Option<PointerMotionModeInput>,
        steps_per_pixel: Option<f64>,
        speed_factor: Option<f64>,
        acceleration_profile: Option<PointerAccelerationInput>,
        max_move_duration_ms: Option<f64>,
        move_time_per_pixel_us: Option<f64>,
        after_move_delay_ms: Option<f64>,
        after_input_delay_ms: Option<f64>,
        press_release_delay_ms: Option<f64>,
        after_click_delay_ms: Option<f64>,
        before_next_click_delay_ms: Option<f64>,
        multi_click_delay_ms: Option<f64>,
        overshoot_ratio: Option<f64>,
        overshoot_settle_steps: Option<u32>,
        curve_amplitude: Option<f64>,
        jitter_amplitude: Option<f64>,
        jitter_frequency: Option<f64>,
        ensure_move_position: Option<bool>,
        ensure_move_threshold: Option<f64>,
        ensure_move_timeout_ms: Option<f64>,
        scroll_step: Option<(f64, f64)>,
        scroll_delay_ms: Option<f64>,
        approach_steps: Option<u32>,
        approach_interval_ms: Option<f64>,
    ) -> Self {
        let input = PointerOverridesInput {
            origin,
            motion,
            steps_per_pixel,
            speed_factor,
            acceleration_profile,
            max_move_duration_ms,
            move_time_per_pixel_us,
            after_move_delay_ms,
            after_input_delay_ms,
            press_release_delay_ms,
            after_click_delay_ms,
            before_next_click_delay_ms,
            multi_click_delay_ms,
            overshoot_ratio,
            overshoot_settle_steps,
            curve_amplitude,
            jitter_amplitude,
            jitter_frequency,
            ensure_move_position,
            ensure_move_threshold,
            ensure_move_timeout_ms,
            scroll_step,
            scroll_delay_ms,
            approach_steps,
            approach_interval_ms,
        };
        Self { inner: input.into() }
    }

    /// Returns a readable representation for debugging.
    // Python's `__repr__` protocol requires an instance method.
    #[allow(clippy::unused_self)]
    fn __repr__(&self) -> String {
        "PointerOverrides(...)".to_string()
    }

    #[classmethod]
    /// Accepts any object recognised by the ``PointerOverridesLike`` helper and creates overrides.
    fn from_like(_cls: &Bound<'_, PyType>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let like = value.extract::<PointerOverridesLike>()?;
        Ok(Self { inner: like.into() })
    }

    // ----- getters (read-only properties) -----
    #[getter]
    /// Returns the origin reference used when interpreting pointer coordinates.
    fn origin(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        use core_rs::platform::PointOrigin as O;
        self.inner.origin.as_ref().and_then(|o| match o {
            O::Desktop => "desktop".into_pyobject(py).ok().map(|v| v.unbind().into_any()),
            O::Absolute(p) => Py::new(py, PyPoint::from(*p)).ok().map(pyo3::Py::into_any),
            O::Bounds(r) => Py::new(py, PyRect::from(*r)).ok().map(pyo3::Py::into_any),
        })
    }
    #[getter]
    /// Returns the motion profile used for pointer moves when provided.
    fn motion(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        self.inner.motion_mode.map(|m| pointer_motion_mode_to_py(py, m)).transpose()
    }
    #[getter]
    /// Returns the number of motion steps performed per pixel moved.
    fn steps_per_pixel(&self) -> Option<f64> {
        self.inner.steps_per_pixel
    }
    #[getter]
    /// Returns the multiplier applied to pointer speed.
    fn speed_factor(&self) -> Option<f64> {
        self.inner.speed_factor
    }
    #[getter]
    /// Returns the acceleration profile used for pointer moves when set.
    fn acceleration_profile(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        self.inner.acceleration_profile.map(|p| pointer_acceleration_to_py(py, p)).transpose()
    }
    #[getter]
    /// Returns the maximum duration, in milliseconds, of a pointer move.
    fn max_move_duration_ms(&self) -> Option<f64> {
        self.inner.max_move_duration.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the microseconds spent per pixel when timing is based on distance.
    fn move_time_per_pixel_us(&self) -> Option<f64> {
        self.inner.move_time_per_pixel.map(duration_as_micros_f64)
    }
    #[getter]
    /// Returns the delay after completing a pointer move in milliseconds.
    fn after_move_delay_ms(&self) -> Option<f64> {
        self.inner.after_move_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the delay applied after any pointer input action in milliseconds.
    fn after_input_delay_ms(&self) -> Option<f64> {
        self.inner.after_input_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the press/release delay in milliseconds when both happen together.
    fn press_release_delay_ms(&self) -> Option<f64> {
        self.inner.press_release_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the pause after completing a click, in milliseconds.
    fn after_click_delay_ms(&self) -> Option<f64> {
        self.inner.after_click_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the pause inserted before moving on to the next click.
    fn before_next_click_delay_ms(&self) -> Option<f64> {
        self.inner.before_next_click_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the time window used to group a sequence of clicks.
    fn multi_click_delay_ms(&self) -> Option<f64> {
        self.inner.multi_click_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the overshoot ratio applied to pointer moves.
    fn overshoot_ratio(&self) -> Option<f64> {
        self.inner.overshoot_ratio
    }
    #[getter]
    /// Returns the number of easing steps used to settle after overshooting.
    fn overshoot_settle_steps(&self) -> Option<u32> {
        self.inner.overshoot_settle_steps
    }
    #[getter]
    /// Returns the amplitude for curve-based motion shapes.
    fn curve_amplitude(&self) -> Option<f64> {
        self.inner.curve_amplitude
    }
    #[getter]
    /// Returns the amplitude of random jitter applied during motion.
    fn jitter_amplitude(&self) -> Option<f64> {
        self.inner.jitter_amplitude
    }
    #[getter]
    /// Returns the number of full sine-wave cycles during jitter motion.
    fn jitter_frequency(&self) -> Option<f64> {
        self.inner.jitter_frequency
    }
    #[getter]
    /// Returns whether the runtime verifies that pointer moves end at the requested position.
    fn ensure_move_position(&self) -> Option<bool> {
        self.inner.ensure_move_position
    }
    #[getter]
    /// Returns the acceptable error threshold, in pixels, when verifying pointer moves.
    fn ensure_move_threshold(&self) -> Option<f64> {
        self.inner.ensure_move_threshold
    }
    #[getter]
    /// Returns the timeout used when verifying pointer moves.
    fn ensure_move_timeout_ms(&self) -> Option<f64> {
        self.inner.ensure_move_timeout.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the scroll delta that is applied per scroll step when set.
    fn scroll_step(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        self.inner
            .scroll_step
            .and_then(|d| PyTuple::new(py, [d.horizontal, d.vertical]).ok().map(|t| t.unbind().into_any()))
    }
    #[getter]
    /// Returns the delay between scroll steps in milliseconds.
    fn scroll_delay_ms(&self) -> Option<f64> {
        self.inner.scroll_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns how many steps at the end of a path move are paced, when set.
    fn approach_steps(&self) -> Option<u32> {
        self.inner.approach_steps
    }
    #[getter]
    /// Returns the minimum time between the paced steps in milliseconds, when set.
    fn approach_interval_ms(&self) -> Option<f64> {
        self.inner.approach_interval.map(duration_as_millis_f64)
    }
}

/// Temporary keyboard timing overrides applied to individual actions.
#[pyclass(module = "platynui_native", name = "KeyboardOverrides")]
pub struct PyKeyboardOverrides {
    pub(crate) inner: core_rs::platform::KeyboardOverrides,
}

#[pymethods]
impl PyKeyboardOverrides {
    #[new]
    #[pyo3(signature = (*,
        press_delay_ms=None,
        release_delay_ms=None,
        between_keys_delay_ms=None,
        chord_press_delay_ms=None,
        chord_release_delay_ms=None,
        after_sequence_delay_ms=None,
        after_text_delay_ms=None,
    ))]
    /// Creates overrides that can be supplied to keyboard-related runtime calls.
    fn new(
        press_delay_ms: Option<f64>,
        release_delay_ms: Option<f64>,
        between_keys_delay_ms: Option<f64>,
        chord_press_delay_ms: Option<f64>,
        chord_release_delay_ms: Option<f64>,
        after_sequence_delay_ms: Option<f64>,
        after_text_delay_ms: Option<f64>,
    ) -> Self {
        let input = KeyboardOverridesInput {
            press_delay_ms,
            release_delay_ms,
            between_keys_delay_ms,
            chord_press_delay_ms,
            chord_release_delay_ms,
            after_sequence_delay_ms,
            after_text_delay_ms,
        };
        Self { inner: input.into() }
    }

    /// Returns a readable representation for debugging.
    // Python's `__repr__` protocol requires an instance method.
    #[allow(clippy::unused_self)]
    fn __repr__(&self) -> String {
        "KeyboardOverrides(...)".to_string()
    }

    #[classmethod]
    /// Accepts any object recognised by ``KeyboardOverridesLike`` and creates overrides.
    fn from_like(_cls: &Bound<'_, PyType>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let like = value.extract::<KeyboardOverridesLike>()?;
        Ok(Self { inner: like.into() })
    }

    // ----- getters (read-only properties) -----
    #[getter]
    /// Returns the delay between key press and release.
    fn press_delay_ms(&self) -> Option<f64> {
        self.inner.press_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the delay after releasing a key.
    fn release_delay_ms(&self) -> Option<f64> {
        self.inner.release_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the delay inserted between consecutive keys.
    fn between_keys_delay_ms(&self) -> Option<f64> {
        self.inner.between_keys_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the delay between pressing keys in a chord.
    fn chord_press_delay_ms(&self) -> Option<f64> {
        self.inner.chord_press_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the delay between releasing keys in a chord.
    fn chord_release_delay_ms(&self) -> Option<f64> {
        self.inner.chord_release_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the pause applied after finishing a sequence.
    fn after_sequence_delay_ms(&self) -> Option<f64> {
        self.inner.after_sequence_delay.map(duration_as_millis_f64)
    }
    #[getter]
    /// Returns the pause applied after text input operations.
    fn after_text_delay_ms(&self) -> Option<f64> {
        self.inner.after_text_delay.map(duration_as_millis_f64)
    }
}

/// Persistent pointer defaults fetched from or applied to the active runtime.
#[pyclass(module = "platynui_native", name = "PointerSettings")]
pub struct PyPointerSettings {
    pub(crate) inner: runtime_rs::PointerSettings,
}

#[pymethods]
impl PyPointerSettings {
    #[new]
    #[pyo3(signature = (*, double_click_time_ms=None, double_click_size=None, default_button=None))]
    /// Creates a settings object that can be applied to the runtime.
    fn new(
        double_click_time_ms: Option<f64>,
        double_click_size: Option<SizeInput>,
        default_button: Option<PointerButtonLike>,
    ) -> Self {
        let mut inner = runtime_rs::PointerSettings::default();
        if let Some(ms) = double_click_time_ms {
            inner.double_click_time = duration_from_millis(ms);
        }
        if let Some(SizeInput(size)) = double_click_size {
            inner.double_click_size = size;
        }
        if let Some(button) = default_button {
            inner.default_button = button.into();
        }
        Self { inner }
    }

    /// Returns a readable representation for debugging.
    fn __repr__(&self) -> String {
        format!(
            "PointerSettings(double_click_time_ms={}, default_button={})",
            self.double_click_time_ms(),
            self.default_button()
        )
    }

    #[classmethod]
    /// Accepts any object recognised by ``PointerSettingsLike`` and returns settings.
    fn from_like(_cls: &Bound<'_, PyType>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let like = value.extract::<PointerSettingsLike>()?;
        Ok(Self { inner: like.into() })
    }

    #[getter]
    /// Returns the double-click time in milliseconds.
    fn double_click_time_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.double_click_time)
    }

    #[getter]
    /// Returns the double-click bounding box as :class:`Size`.
    fn double_click_size(&self, py: Python<'_>) -> PyResult<Py<PySize>> {
        Py::new(py, PySize::from(self.inner.double_click_size))
    }

    #[getter]
    /// Returns the default pointer button as the numeric button id.
    fn default_button(&self) -> u16 {
        pointer_button_to_int(self.inner.default_button)
    }
}

impl From<runtime_rs::PointerSettings> for PyPointerSettings {
    fn from(inner: runtime_rs::PointerSettings) -> Self {
        Self { inner }
    }
}

/// Named pointer movement profile that can be swapped at runtime.
#[pyclass(module = "platynui_native", name = "PointerProfile")]
pub struct PyPointerProfile {
    pub(crate) inner: runtime_rs::PointerProfile,
}

#[pymethods]
impl PyPointerProfile {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (*,
        motion=None,
        steps_per_pixel=None,
        max_move_duration_ms=None,
        speed_factor=None,
        acceleration_profile=None,
        overshoot_ratio=None,
        overshoot_settle_steps=None,
        curve_amplitude=None,
        jitter_amplitude=None,
        jitter_frequency=None,
        after_move_delay_ms=None,
        after_input_delay_ms=None,
        press_release_delay_ms=None,
        after_click_delay_ms=None,
        before_next_click_delay_ms=None,
        multi_click_delay_ms=None,
        ensure_move_position=None,
        ensure_move_threshold=None,
        ensure_move_timeout_ms=None,
        scroll_step=None,
        scroll_delay_ms=None,
        move_time_per_pixel_us=None,
        approach_steps=None,
        approach_interval_ms=None,
    ))]
    /// Creates a profile describing long-lived pointer behaviour.
    fn new(
        motion: Option<PointerMotionModeInput>,
        steps_per_pixel: Option<f64>,
        max_move_duration_ms: Option<f64>,
        speed_factor: Option<f64>,
        acceleration_profile: Option<PointerAccelerationInput>,
        overshoot_ratio: Option<f64>,
        overshoot_settle_steps: Option<u32>,
        curve_amplitude: Option<f64>,
        jitter_amplitude: Option<f64>,
        jitter_frequency: Option<f64>,
        after_move_delay_ms: Option<f64>,
        after_input_delay_ms: Option<f64>,
        press_release_delay_ms: Option<f64>,
        after_click_delay_ms: Option<f64>,
        before_next_click_delay_ms: Option<f64>,
        multi_click_delay_ms: Option<f64>,
        ensure_move_position: Option<bool>,
        ensure_move_threshold: Option<f64>,
        ensure_move_timeout_ms: Option<f64>,
        scroll_step: Option<(f64, f64)>,
        scroll_delay_ms: Option<f64>,
        move_time_per_pixel_us: Option<f64>,
        approach_steps: Option<u32>,
        approach_interval_ms: Option<f64>,
    ) -> Self {
        let mut inner = runtime_rs::PointerProfile::named_default();
        if let Some(mode) = motion {
            inner.mode = mode.into();
        }
        if let Some(v) = steps_per_pixel {
            inner.steps_per_pixel = v;
        }
        if let Some(ms) = max_move_duration_ms {
            inner.max_move_duration = duration_from_millis(ms);
        }
        if let Some(v) = speed_factor {
            inner.speed_factor = v;
        }
        if let Some(accel) = acceleration_profile {
            inner.acceleration_profile = accel.into();
        }
        if let Some(v) = overshoot_ratio {
            inner.overshoot_ratio = v;
        }
        if let Some(v) = overshoot_settle_steps {
            inner.overshoot_settle_steps = v;
        }
        if let Some(v) = curve_amplitude {
            inner.curve_amplitude = v;
        }
        if let Some(v) = jitter_amplitude {
            inner.jitter_amplitude = v;
        }
        if let Some(v) = jitter_frequency {
            inner.jitter_frequency = v;
        }
        if let Some(ms) = after_move_delay_ms {
            inner.after_move_delay = duration_from_millis(ms);
        }
        if let Some(ms) = after_input_delay_ms {
            inner.after_input_delay = duration_from_millis(ms);
        }
        if let Some(ms) = press_release_delay_ms {
            inner.press_release_delay = duration_from_millis(ms);
        }
        if let Some(ms) = after_click_delay_ms {
            inner.after_click_delay = duration_from_millis(ms);
        }
        if let Some(ms) = before_next_click_delay_ms {
            inner.before_next_click_delay = duration_from_millis(ms);
        }
        if let Some(ms) = multi_click_delay_ms {
            inner.multi_click_delay = duration_from_millis(ms);
        }
        if let Some(flag) = ensure_move_position {
            inner.ensure_move_position = flag;
        }
        if let Some(v) = ensure_move_threshold {
            inner.ensure_move_threshold = v;
        }
        if let Some(ms) = ensure_move_timeout_ms {
            inner.ensure_move_timeout = duration_from_millis(ms);
        }
        if let Some((h, v)) = scroll_step {
            inner.scroll_step = core_rs::platform::ScrollDelta::new(h, v);
        }
        if let Some(ms) = scroll_delay_ms {
            inner.scroll_delay = duration_from_millis(ms);
        }
        if let Some(us) = move_time_per_pixel_us {
            inner.move_time_per_pixel = duration_from_micros(us);
        }
        if let Some(v) = approach_steps {
            inner.approach_steps = v;
        }
        if let Some(ms) = approach_interval_ms {
            inner.approach_interval = duration_from_millis(ms);
        }
        Self { inner }
    }

    /// Returns a readable representation for debugging.
    fn __repr__(&self) -> String {
        format!(
            "PointerProfile(mode='{}', speed_factor={})",
            pointer_motion_mode_to_str(self.inner.mode),
            self.inner.speed_factor
        )
    }

    #[classmethod]
    /// Accepts any object recognised by ``PointerProfileLike`` and creates a profile.
    fn from_like(_cls: &Bound<'_, PyType>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let like = value.extract::<PointerProfileLike>()?;
        Ok(Self { inner: like.into() })
    }

    #[getter]
    /// Returns the pointer motion mode as a Python enum instance.
    fn motion(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        pointer_motion_mode_to_py(py, self.inner.mode)
    }

    #[getter]
    /// Returns the number of movement steps performed per pixel.
    fn steps_per_pixel(&self) -> f64 {
        self.inner.steps_per_pixel
    }

    #[getter]
    /// Returns the maximum pointer move duration in milliseconds.
    fn max_move_duration_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.max_move_duration)
    }

    #[getter]
    /// Returns the pointer speed multiplier.
    fn speed_factor(&self) -> f64 {
        self.inner.speed_factor
    }

    #[getter]
    /// Returns the acceleration profile used for pointer moves.
    fn acceleration_profile(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        pointer_acceleration_to_py(py, self.inner.acceleration_profile)
    }

    #[getter]
    /// Returns the overshoot ratio applied to pointer motion targets.
    fn overshoot_ratio(&self) -> f64 {
        self.inner.overshoot_ratio
    }

    #[getter]
    /// Returns the number of easing steps performed after overshooting.
    fn overshoot_settle_steps(&self) -> u32 {
        self.inner.overshoot_settle_steps
    }

    #[getter]
    /// Returns the amplitude for curved pointer paths.
    fn curve_amplitude(&self) -> f64 {
        self.inner.curve_amplitude
    }

    #[getter]
    /// Returns the amplitude of random jitter during motion.
    fn jitter_amplitude(&self) -> f64 {
        self.inner.jitter_amplitude
    }

    #[getter]
    /// Returns the number of full sine-wave cycles during jitter motion.
    fn jitter_frequency(&self) -> f64 {
        self.inner.jitter_frequency
    }

    #[getter]
    /// Returns the delay after finishing a pointer move, in milliseconds.
    fn after_move_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.after_move_delay)
    }

    #[getter]
    /// Returns the delay after any pointer input, in milliseconds.
    fn after_input_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.after_input_delay)
    }

    #[getter]
    /// Returns the delay between press and release actions, in milliseconds.
    fn press_release_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.press_release_delay)
    }

    #[getter]
    /// Returns the pause after a click, in milliseconds.
    fn after_click_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.after_click_delay)
    }

    #[getter]
    /// Returns the pause before the next click, in milliseconds.
    fn before_next_click_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.before_next_click_delay)
    }

    #[getter]
    /// Returns the multi-click grouping timeout, in milliseconds.
    fn multi_click_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.multi_click_delay)
    }

    #[getter]
    /// Returns whether pointer moves must end at the requested position.
    fn ensure_move_position(&self) -> bool {
        self.inner.ensure_move_position
    }

    #[getter]
    /// Returns the allowed deviation, in pixels, when verifying pointer moves.
    fn ensure_move_threshold(&self) -> f64 {
        self.inner.ensure_move_threshold
    }

    #[getter]
    /// Returns the verification timeout, in milliseconds, for pointer moves.
    fn ensure_move_timeout_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.ensure_move_timeout)
    }

    #[getter]
    /// Returns the scroll delta applied per step as ``(horizontal, vertical)``.
    fn scroll_step(&self) -> (f64, f64) {
        (self.inner.scroll_step.horizontal, self.inner.scroll_step.vertical)
    }

    #[getter]
    /// Returns the delay between scroll steps, in milliseconds.
    fn scroll_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.scroll_delay)
    }

    #[getter]
    /// Returns the microseconds spent per pixel during pointer moves.
    fn move_time_per_pixel_us(&self) -> f64 {
        duration_as_micros_f64(self.inner.move_time_per_pixel)
    }

    #[getter]
    /// Returns how many steps at the end of a path move are paced (0 = no approach).
    fn approach_steps(&self) -> u32 {
        self.inner.approach_steps
    }

    #[getter]
    /// Returns the minimum time between the paced steps, in milliseconds (0 = no approach).
    fn approach_interval_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.approach_interval)
    }
}

impl From<runtime_rs::PointerProfile> for PyPointerProfile {
    fn from(inner: runtime_rs::PointerProfile) -> Self {
        Self { inner }
    }
}

/// Runtime keyboard timing profile such as key press durations and delays.
#[pyclass(module = "platynui_native", name = "KeyboardProfile")]
pub struct PyKeyboardProfile {
    pub(crate) inner: core_rs::platform::KeyboardProfile,
}

#[pymethods]
impl PyKeyboardProfile {
    #[new]
    #[pyo3(signature = (*,
        press_delay_ms=None,
        release_delay_ms=None,
        between_keys_delay_ms=None,
        chord_press_delay_ms=None,
        chord_release_delay_ms=None,
        after_sequence_delay_ms=None,
        after_text_delay_ms=None,
    ))]
    /// Creates a keyboard timing profile that can be applied to the runtime.
    fn new(
        press_delay_ms: Option<f64>,
        release_delay_ms: Option<f64>,
        between_keys_delay_ms: Option<f64>,
        chord_press_delay_ms: Option<f64>,
        chord_release_delay_ms: Option<f64>,
        after_sequence_delay_ms: Option<f64>,
        after_text_delay_ms: Option<f64>,
    ) -> Self {
        let mut inner = core_rs::platform::KeyboardProfile::default();
        if let Some(ms) = press_delay_ms {
            inner.press_delay = duration_from_millis(ms);
        }
        if let Some(ms) = release_delay_ms {
            inner.release_delay = duration_from_millis(ms);
        }
        if let Some(ms) = between_keys_delay_ms {
            inner.between_keys_delay = duration_from_millis(ms);
        }
        if let Some(ms) = chord_press_delay_ms {
            inner.chord_press_delay = duration_from_millis(ms);
        }
        if let Some(ms) = chord_release_delay_ms {
            inner.chord_release_delay = duration_from_millis(ms);
        }
        if let Some(ms) = after_sequence_delay_ms {
            inner.after_sequence_delay = duration_from_millis(ms);
        }
        if let Some(ms) = after_text_delay_ms {
            inner.after_text_delay = duration_from_millis(ms);
        }
        Self { inner }
    }

    /// Returns a readable representation for debugging.
    // Python's `__repr__` protocol requires an instance method.
    #[allow(clippy::unused_self)]
    fn __repr__(&self) -> String {
        "KeyboardProfile(...)".to_string()
    }

    #[classmethod]
    /// Accepts any object recognised by ``KeyboardProfileLike`` and returns a profile.
    fn from_like(_cls: &Bound<'_, PyType>, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let like = value.extract::<KeyboardProfileLike>()?;
        Ok(Self { inner: like.into() })
    }

    #[getter]
    /// Returns the key press duration in milliseconds.
    fn press_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.press_delay)
    }

    #[getter]
    /// Returns the key release duration in milliseconds.
    fn release_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.release_delay)
    }

    #[getter]
    /// Returns the delay between consecutive key strokes.
    fn between_keys_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.between_keys_delay)
    }

    #[getter]
    /// Returns the delay between pressing keys in a chord.
    fn chord_press_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.chord_press_delay)
    }

    #[getter]
    /// Returns the delay between releasing keys in a chord.
    fn chord_release_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.chord_release_delay)
    }

    #[getter]
    /// Returns the pause applied after a key sequence completes.
    fn after_sequence_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.after_sequence_delay)
    }

    #[getter]
    /// Returns the pause after typing text content.
    fn after_text_delay_ms(&self) -> f64 {
        duration_as_millis_f64(self.inner.after_text_delay)
    }
}

impl From<core_rs::platform::KeyboardProfile> for PyKeyboardProfile {
    fn from(inner: core_rs::platform::KeyboardProfile) -> Self {
        Self { inner }
    }
}

pub struct PointerOverridesInput {
    pub origin: Option<OriginInput>,
    pub motion: Option<PointerMotionModeInput>,
    pub steps_per_pixel: Option<f64>,
    pub speed_factor: Option<f64>,
    pub acceleration_profile: Option<PointerAccelerationInput>,
    pub max_move_duration_ms: Option<f64>,
    pub move_time_per_pixel_us: Option<f64>,
    pub after_move_delay_ms: Option<f64>,
    pub after_input_delay_ms: Option<f64>,
    pub press_release_delay_ms: Option<f64>,
    pub after_click_delay_ms: Option<f64>,
    pub before_next_click_delay_ms: Option<f64>,
    pub multi_click_delay_ms: Option<f64>,
    pub overshoot_ratio: Option<f64>,
    pub overshoot_settle_steps: Option<u32>,
    pub curve_amplitude: Option<f64>,
    pub jitter_amplitude: Option<f64>,
    pub jitter_frequency: Option<f64>,
    pub ensure_move_position: Option<bool>,
    pub ensure_move_threshold: Option<f64>,
    pub ensure_move_timeout_ms: Option<f64>,
    pub scroll_step: Option<(f64, f64)>,
    pub scroll_delay_ms: Option<f64>,
    pub approach_steps: Option<u32>,
    pub approach_interval_ms: Option<f64>,
}

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for PointerOverridesInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let d_borrowed = ob.cast::<PyDict>()?;
        let mut d = ProfileDict::new(&d_borrowed);
        let input = Self {
            origin: d.get("origin").map(|v| OriginInput::extract((&v).into())).transpose()?,
            motion: d.get("motion").map(|v| PointerMotionModeInput::extract((&v).into())).transpose()?,
            steps_per_pixel: d.number("steps_per_pixel")?,
            speed_factor: d.number("speed_factor")?,
            acceleration_profile: d
                .get("acceleration_profile")
                .map(|v| PointerAccelerationInput::extract((&v).into()))
                .transpose()?,
            max_move_duration_ms: d.number("max_move_duration_ms")?,
            move_time_per_pixel_us: d.number("move_time_per_pixel_us")?,
            after_move_delay_ms: d.number("after_move_delay_ms")?,
            after_input_delay_ms: d.number("after_input_delay_ms")?,
            press_release_delay_ms: d.number("press_release_delay_ms")?,
            after_click_delay_ms: d.number("after_click_delay_ms")?,
            before_next_click_delay_ms: d.number("before_next_click_delay_ms")?,
            multi_click_delay_ms: d.number("multi_click_delay_ms")?,
            overshoot_ratio: d.number("overshoot_ratio")?,
            overshoot_settle_steps: d.count("overshoot_settle_steps")?,
            curve_amplitude: d.number("curve_amplitude")?,
            jitter_amplitude: d.number("jitter_amplitude")?,
            jitter_frequency: d.number("jitter_frequency")?,
            ensure_move_position: d.flag("ensure_move_position")?,
            ensure_move_threshold: d.number("ensure_move_threshold")?,
            ensure_move_timeout_ms: d.number("ensure_move_timeout_ms")?,
            scroll_step: d.pair("scroll_step")?,
            scroll_delay_ms: d.number("scroll_delay_ms")?,
            approach_steps: d.count("approach_steps")?,
            approach_interval_ms: d.number("approach_interval_ms")?,
        };
        warn_unknown_profile_keys!(d, "unknown pointer overrides key; it is ignored");
        Ok(input)
    }
}

impl From<PointerOverridesInput> for runtime_rs::PointerOverrides {
    fn from(s: PointerOverridesInput) -> Self {
        let mut ov = runtime_rs::PointerOverrides::new();
        if let Some(origin) = s.origin {
            ov = ov.origin(origin.into());
        }
        if let Some(mode) = s.motion {
            ov = ov.motion_mode(mode.into());
        }
        if let Some(steps) = s.steps_per_pixel {
            ov = ov.steps_per_pixel(steps);
        }
        if let Some(v) = s.speed_factor {
            ov = ov.speed_factor(v);
        }
        if let Some(ms) = s.after_move_delay_ms {
            ov = ov.after_move_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.after_input_delay_ms {
            ov = ov.after_input_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.press_release_delay_ms {
            ov = ov.press_release_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.after_click_delay_ms {
            ov = ov.after_click_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.before_next_click_delay_ms {
            ov = ov.before_next_click_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.multi_click_delay_ms {
            ov = ov.multi_click_delay(duration_from_millis(ms));
        }
        if let Some(ratio) = s.overshoot_ratio {
            ov = ov.overshoot_ratio(ratio);
        }
        if let Some(steps) = s.overshoot_settle_steps {
            ov = ov.overshoot_settle_steps(steps);
        }
        if let Some(amplitude) = s.curve_amplitude {
            ov = ov.curve_amplitude(amplitude);
        }
        if let Some(amplitude) = s.jitter_amplitude {
            ov = ov.jitter_amplitude(amplitude);
        }
        if let Some(frequency) = s.jitter_frequency {
            ov = ov.jitter_frequency(frequency);
        }
        if let Some(flag) = s.ensure_move_position {
            ov = ov.ensure_move_position(flag);
        }
        if let Some(v) = s.ensure_move_threshold {
            ov = ov.ensure_move_threshold(v);
        }
        if let Some(ms) = s.ensure_move_timeout_ms {
            ov = ov.ensure_move_timeout(duration_from_millis(ms));
        }
        if let Some((h, v)) = s.scroll_step {
            ov = ov.scroll_step(core_rs::platform::ScrollDelta::new(h, v));
        }
        if let Some(ms) = s.scroll_delay_ms {
            ov = ov.scroll_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.max_move_duration_ms {
            ov = ov.move_duration(duration_from_millis(ms));
        }
        if let Some(us) = s.move_time_per_pixel_us {
            ov = ov.move_time_per_pixel(duration_from_micros(us));
        }
        if let Some(ap) = s.acceleration_profile {
            ov = ov.acceleration_profile(ap.into());
        }
        if let Some(steps) = s.approach_steps {
            ov = ov.approach_steps(steps);
        }
        if let Some(ms) = s.approach_interval_ms {
            ov = ov.approach_interval(duration_from_millis(ms));
        }
        ov
    }
}

#[allow(clippy::large_enum_variant)]
pub enum PointerOverridesLike<'py> {
    Dict(PointerOverridesInput),
    Class(PyRef<'py, PyPointerOverrides>),
}

dict_or_class!(PointerOverridesLike, PointerOverridesInput);

impl From<PointerOverridesLike<'_>> for runtime_rs::PointerOverrides {
    fn from(v: PointerOverridesLike<'_>) -> Self {
        match v {
            PointerOverridesLike::Dict(d) => d.into(),
            PointerOverridesLike::Class(c) => (*c).inner.clone(),
        }
    }
}

#[derive(Default)]
pub struct PointerSettingsInput {
    pub double_click_time_ms: Option<f64>,
    pub double_click_size: Option<SizeInput>,
    pub default_button: Option<PointerButtonLike>,
}

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for PointerSettingsInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let d_borrowed = ob.cast::<PyDict>()?;
        let mut d = ProfileDict::new(&d_borrowed);
        let input = Self {
            double_click_time_ms: d.number("double_click_time_ms")?,
            double_click_size: d.get("double_click_size").map(|v| SizeInput::extract((&v).into())).transpose()?,
            default_button: d.typed("default_button", "a PointerButton or a button number")?,
        };
        warn_unknown_profile_keys!(d, "unknown pointer settings key; it is ignored");
        Ok(input)
    }
}

impl From<PointerSettingsInput> for runtime_rs::PointerSettings {
    fn from(input: PointerSettingsInput) -> Self {
        let mut settings = runtime_rs::PointerSettings::default();
        input.apply_to(&mut settings);
        settings
    }
}

impl PointerSettingsInput {
    fn apply_to(self, settings: &mut runtime_rs::PointerSettings) {
        if let Some(ms) = self.double_click_time_ms {
            settings.double_click_time = duration_from_millis(ms);
        }
        if let Some(SizeInput(size)) = self.double_click_size {
            settings.double_click_size = size;
        }
        if let Some(button) = self.default_button {
            settings.default_button = button.into();
        }
    }
}

pub enum PointerSettingsLike<'py> {
    Dict(PointerSettingsInput),
    Class(PyRef<'py, PyPointerSettings>),
}

dict_or_class!(PointerSettingsLike, PointerSettingsInput);

impl From<PointerSettingsLike<'_>> for runtime_rs::PointerSettings {
    fn from(value: PointerSettingsLike<'_>) -> Self {
        match value {
            PointerSettingsLike::Dict(d) => d.into(),
            PointerSettingsLike::Class(c) => (*c).inner.clone(),
        }
    }
}

#[derive(Default)]
pub struct PointerProfileInput {
    pub motion: Option<PointerMotionModeInput>,
    pub steps_per_pixel: Option<f64>,
    pub max_move_duration_ms: Option<f64>,
    pub speed_factor: Option<f64>,
    pub acceleration_profile: Option<PointerAccelerationInput>,
    pub overshoot_ratio: Option<f64>,
    pub overshoot_settle_steps: Option<u32>,
    pub curve_amplitude: Option<f64>,
    pub jitter_amplitude: Option<f64>,
    pub jitter_frequency: Option<f64>,
    pub after_move_delay_ms: Option<f64>,
    pub after_input_delay_ms: Option<f64>,
    pub press_release_delay_ms: Option<f64>,
    pub after_click_delay_ms: Option<f64>,
    pub before_next_click_delay_ms: Option<f64>,
    pub multi_click_delay_ms: Option<f64>,
    pub ensure_move_position: Option<bool>,
    pub ensure_move_threshold: Option<f64>,
    pub ensure_move_timeout_ms: Option<f64>,
    pub scroll_step: Option<(f64, f64)>,
    pub scroll_delay_ms: Option<f64>,
    pub move_time_per_pixel_us: Option<f64>,
    pub approach_steps: Option<u32>,
    pub approach_interval_ms: Option<f64>,
}

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for PointerProfileInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let d_borrowed = ob.cast::<PyDict>()?;
        let mut d = ProfileDict::new(&d_borrowed);
        let input = Self {
            motion: d.get("motion").map(|v| PointerMotionModeInput::extract((&v).into())).transpose()?,
            steps_per_pixel: d.number("steps_per_pixel")?,
            max_move_duration_ms: d.number("max_move_duration_ms")?,
            speed_factor: d.number("speed_factor")?,
            acceleration_profile: d
                .get("acceleration_profile")
                .map(|v| PointerAccelerationInput::extract((&v).into()))
                .transpose()?,
            overshoot_ratio: d.number("overshoot_ratio")?,
            overshoot_settle_steps: d.count("overshoot_settle_steps")?,
            curve_amplitude: d.number("curve_amplitude")?,
            jitter_amplitude: d.number("jitter_amplitude")?,
            jitter_frequency: d.number("jitter_frequency")?,
            after_move_delay_ms: d.number("after_move_delay_ms")?,
            after_input_delay_ms: d.number("after_input_delay_ms")?,
            press_release_delay_ms: d.number("press_release_delay_ms")?,
            after_click_delay_ms: d.number("after_click_delay_ms")?,
            before_next_click_delay_ms: d.number("before_next_click_delay_ms")?,
            multi_click_delay_ms: d.number("multi_click_delay_ms")?,
            ensure_move_position: d.flag("ensure_move_position")?,
            ensure_move_threshold: d.number("ensure_move_threshold")?,
            ensure_move_timeout_ms: d.number("ensure_move_timeout_ms")?,
            scroll_step: d.pair("scroll_step")?,
            scroll_delay_ms: d.number("scroll_delay_ms")?,
            move_time_per_pixel_us: d.number("move_time_per_pixel_us")?,
            approach_steps: d.count("approach_steps")?,
            approach_interval_ms: d.number("approach_interval_ms")?,
        };
        warn_unknown_profile_keys!(d, "unknown pointer profile key; it is ignored");
        Ok(input)
    }
}

impl From<PointerProfileInput> for runtime_rs::PointerProfile {
    fn from(input: PointerProfileInput) -> Self {
        let mut profile = runtime_rs::PointerProfile::named_default();
        input.apply_to(&mut profile);
        profile
    }
}

impl PointerProfileInput {
    fn apply_to(self, profile: &mut runtime_rs::PointerProfile) {
        if let Some(mode) = self.motion {
            profile.mode = mode.into();
        }
        if let Some(v) = self.steps_per_pixel {
            profile.steps_per_pixel = v;
        }
        if let Some(ms) = self.max_move_duration_ms {
            profile.max_move_duration = duration_from_millis(ms);
        }
        if let Some(v) = self.speed_factor {
            profile.speed_factor = v;
        }
        if let Some(accel) = self.acceleration_profile {
            profile.acceleration_profile = accel.into();
        }
        if let Some(v) = self.overshoot_ratio {
            profile.overshoot_ratio = v;
        }
        if let Some(v) = self.overshoot_settle_steps {
            profile.overshoot_settle_steps = v;
        }
        if let Some(v) = self.curve_amplitude {
            profile.curve_amplitude = v;
        }
        if let Some(v) = self.jitter_amplitude {
            profile.jitter_amplitude = v;
        }
        if let Some(v) = self.jitter_frequency {
            profile.jitter_frequency = v;
        }
        if let Some(ms) = self.after_move_delay_ms {
            profile.after_move_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.after_input_delay_ms {
            profile.after_input_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.press_release_delay_ms {
            profile.press_release_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.after_click_delay_ms {
            profile.after_click_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.before_next_click_delay_ms {
            profile.before_next_click_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.multi_click_delay_ms {
            profile.multi_click_delay = duration_from_millis(ms);
        }
        if let Some(flag) = self.ensure_move_position {
            profile.ensure_move_position = flag;
        }
        if let Some(v) = self.ensure_move_threshold {
            profile.ensure_move_threshold = v;
        }
        if let Some(ms) = self.ensure_move_timeout_ms {
            profile.ensure_move_timeout = duration_from_millis(ms);
        }
        if let Some((h, v)) = self.scroll_step {
            profile.scroll_step = core_rs::platform::ScrollDelta::new(h, v);
        }
        if let Some(ms) = self.scroll_delay_ms {
            profile.scroll_delay = duration_from_millis(ms);
        }
        if let Some(us) = self.move_time_per_pixel_us {
            profile.move_time_per_pixel = duration_from_micros(us);
        }
        if let Some(v) = self.approach_steps {
            profile.approach_steps = v;
        }
        if let Some(ms) = self.approach_interval_ms {
            profile.approach_interval = duration_from_millis(ms);
        }
    }
}

#[allow(clippy::large_enum_variant)]
pub enum PointerProfileLike<'py> {
    Dict(PointerProfileInput),
    Class(PyRef<'py, PyPointerProfile>),
}

dict_or_class!(PointerProfileLike, PointerProfileInput);

impl From<PointerProfileLike<'_>> for runtime_rs::PointerProfile {
    fn from(value: PointerProfileLike<'_>) -> Self {
        match value {
            PointerProfileLike::Dict(d) => d.into(),
            PointerProfileLike::Class(c) => (*c).inner.clone(),
        }
    }
}

// Field names mirror the Python keyword/dict keys (`*_delay_ms`) one to one.
#[allow(clippy::struct_field_names)]
#[derive(Default)]
pub struct KeyboardProfileInput {
    pub press_delay_ms: Option<f64>,
    pub release_delay_ms: Option<f64>,
    pub between_keys_delay_ms: Option<f64>,
    pub chord_press_delay_ms: Option<f64>,
    pub chord_release_delay_ms: Option<f64>,
    pub after_sequence_delay_ms: Option<f64>,
    pub after_text_delay_ms: Option<f64>,
}

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for KeyboardProfileInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let dict = ob.cast::<PyDict>()?;
        let mut d = ProfileDict::new(&dict);
        let input = Self {
            press_delay_ms: d.number("press_delay_ms")?,
            release_delay_ms: d.number("release_delay_ms")?,
            between_keys_delay_ms: d.number("between_keys_delay_ms")?,
            chord_press_delay_ms: d.number("chord_press_delay_ms")?,
            chord_release_delay_ms: d.number("chord_release_delay_ms")?,
            after_sequence_delay_ms: d.number("after_sequence_delay_ms")?,
            after_text_delay_ms: d.number("after_text_delay_ms")?,
        };
        warn_unknown_profile_keys!(d, "unknown keyboard profile key; it is ignored");
        Ok(input)
    }
}

impl From<KeyboardProfileInput> for core_rs::platform::KeyboardProfile {
    fn from(input: KeyboardProfileInput) -> Self {
        let mut profile = core_rs::platform::KeyboardProfile::default();
        input.apply_to(&mut profile);
        profile
    }
}

impl KeyboardProfileInput {
    fn apply_to(self, profile: &mut core_rs::platform::KeyboardProfile) {
        if let Some(ms) = self.press_delay_ms {
            profile.press_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.release_delay_ms {
            profile.release_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.between_keys_delay_ms {
            profile.between_keys_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.chord_press_delay_ms {
            profile.chord_press_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.chord_release_delay_ms {
            profile.chord_release_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.after_sequence_delay_ms {
            profile.after_sequence_delay = duration_from_millis(ms);
        }
        if let Some(ms) = self.after_text_delay_ms {
            profile.after_text_delay = duration_from_millis(ms);
        }
    }
}

pub enum KeyboardProfileLike<'py> {
    Dict(KeyboardProfileInput),
    Class(PyRef<'py, PyKeyboardProfile>),
}

dict_or_class!(KeyboardProfileLike, KeyboardProfileInput);

impl From<KeyboardProfileLike<'_>> for core_rs::platform::KeyboardProfile {
    fn from(value: KeyboardProfileLike<'_>) -> Self {
        match value {
            KeyboardProfileLike::Dict(d) => d.into(),
            KeyboardProfileLike::Class(c) => (*c).inner.clone(),
        }
    }
}

pub enum OriginInput {
    Desktop,
    Absolute((f64, f64)),
    Bounds((f64, f64, f64, f64)),
}

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for OriginInput {
    type Error = PyErr;
    fn extract(obj: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(s) = obj.extract::<String>()
            && s.eq_ignore_ascii_case("desktop")
        {
            return Ok(OriginInput::Desktop);
        }
        if let Ok(p) = obj.extract::<PyRef<PyPoint>>() {
            let pi = p.as_inner();
            return Ok(OriginInput::Absolute((pi.x(), pi.y())));
        }
        if let Ok(r) = obj.extract::<PyRef<PyRect>>() {
            let ri = r.as_inner();
            return Ok(OriginInput::Bounds((ri.x(), ri.y(), ri.width(), ri.height())));
        }
        Err(pyo3::exceptions::PyTypeError::new_err("invalid origin: expected 'desktop', core.Point or core.Rect"))
    }
}

impl From<OriginInput> for core_rs::platform::PointOrigin {
    fn from(origin: OriginInput) -> Self {
        match origin {
            OriginInput::Desktop => Self::Desktop,
            OriginInput::Absolute((x, y)) => Self::Absolute(core_rs::types::Point::new(x, y)),
            OriginInput::Bounds((x, y, w, h)) => Self::Bounds(core_rs::types::Rect::new(x, y, w, h)),
        }
    }
}

// Field names mirror the Python keyword/dict keys (`*_delay_ms`) one to one.
#[allow(clippy::struct_field_names)]
pub struct KeyboardOverridesInput {
    pub press_delay_ms: Option<f64>,
    pub release_delay_ms: Option<f64>,
    pub between_keys_delay_ms: Option<f64>,
    pub chord_press_delay_ms: Option<f64>,
    pub chord_release_delay_ms: Option<f64>,
    pub after_sequence_delay_ms: Option<f64>,
    pub after_text_delay_ms: Option<f64>,
}

impl<'a, 'py> pyo3::FromPyObject<'a, 'py> for KeyboardOverridesInput {
    type Error = PyErr;
    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let d_borrowed = ob.cast::<PyDict>()?;
        let mut d = ProfileDict::new(&d_borrowed);
        let input = Self {
            press_delay_ms: d.number("press_delay_ms")?,
            release_delay_ms: d.number("release_delay_ms")?,
            between_keys_delay_ms: d.number("between_keys_delay_ms")?,
            chord_press_delay_ms: d.number("chord_press_delay_ms")?,
            chord_release_delay_ms: d.number("chord_release_delay_ms")?,
            after_sequence_delay_ms: d.number("after_sequence_delay_ms")?,
            after_text_delay_ms: d.number("after_text_delay_ms")?,
        };
        warn_unknown_profile_keys!(d, "unknown keyboard overrides key; it is ignored");
        Ok(input)
    }
}

impl From<KeyboardOverridesInput> for core_rs::platform::KeyboardOverrides {
    fn from(s: KeyboardOverridesInput) -> Self {
        use core_rs::platform::KeyboardOverrides as KO;
        let mut ov = KO::new();
        if let Some(ms) = s.press_delay_ms {
            ov = ov.press_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.release_delay_ms {
            ov = ov.release_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.between_keys_delay_ms {
            ov = ov.between_keys_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.chord_press_delay_ms {
            ov = ov.chord_press_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.chord_release_delay_ms {
            ov = ov.chord_release_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.after_sequence_delay_ms {
            ov = ov.after_sequence_delay(duration_from_millis(ms));
        }
        if let Some(ms) = s.after_text_delay_ms {
            ov = ov.after_text_delay(duration_from_millis(ms));
        }
        ov
    }
}

pub enum KeyboardOverridesLike<'py> {
    Dict(KeyboardOverridesInput),
    Class(PyRef<'py, PyKeyboardOverrides>),
}

dict_or_class!(KeyboardOverridesLike, KeyboardOverridesInput);

impl From<KeyboardOverridesLike<'_>> for core_rs::platform::KeyboardOverrides {
    fn from(v: KeyboardOverridesLike<'_>) -> Self {
        match v {
            KeyboardOverridesLike::Dict(d) => d.into(),
            KeyboardOverridesLike::Class(c) => (*c).inner.clone(),
        }
    }
}
