import base64
import logging
import re
import time
from collections.abc import Callable
from dataclasses import dataclass, replace
from functools import cached_property
from pathlib import Path
from typing import TYPE_CHECKING, Any, Literal, NoReturn, SupportsIndex, TypeAlias, TypedDict, cast

from assertionengine import AssertionOperator, verify_assertion
from platynui_native import (
    Activatable,
    AttributeNotFoundError,
    Closeable,
    EvaluatedAttribute,
    EvaluationError,
    KeyboardError,
    KeyboardOverridesLike,
    KeyboardProfileLike,
    Maximizable,
    Minimizable,
    Movable,
    Namespace,
    Point,
    PointerButton,
    PointerButtonLike,
    PointerOverridesLike,
    PointerProfileLike,
    PointerSettingsLike,
    Rect,
    RectLike,
    Resizable,
    Restorable,
    Runtime,
    UiNode,
)
from robot.api import logger
from robot.api.deco import library
from robot.libraries.BuiltIn import BuiltIn
from robot.running.context import EXECUTION_CONTEXTS
from robot.utils import ErrorDetails

from ..__version__ import __version__
from .._assertable import assertable
from .._our_libcore import OurDynamicCore, keyword
from ..core.native_logging import NativeLogScope, flush_native_logs, native_log_levels

if TYPE_CHECKING:
    from robot.api.types import Secret

    KeyboardText: TypeAlias = str | Secret
else:
    # ``Secret`` exists since Robot Framework 7.4; earlier versions type plain strings only.
    try:
        from robot.api.types import Secret
    except ImportError:
        KeyboardText = str
    else:
        KeyboardText = str | Secret

# The library's own records; Robot Framework shows them in the keyword's log at their level.
_LOG = logging.getLogger('platynui.baremetal')


class BareMetalError(Exception):
    """Base exception for BareMetal library errors."""


class ElementNotFoundError(BareMetalError):
    """Raised when a UiNode cannot be found for a given query within the specified timeout."""


class RootNotFoundError(ElementNotFoundError):
    """Raised when the root set by `Set Root` is not found, so a query relative to it was not evaluated."""

    def __init__(
        self,
        root_query: str | None,
        timeout: float,
        query: str | None = None,
        *,
        last_error: Exception | None = None,
    ) -> None:
        self.root_query = root_query
        self.timeout = timeout
        # The error the root's own lookup raised last, when the root's settings ignore errors.
        self.last_error = last_error
        message = f'The root set by Set Root, {root_query!r}, was not found within timeout of {timeout} seconds'
        message = f'{message}; {query!r} was not evaluated.' if query is not None else f'{message}.'
        super().__init__(_with_last_error(message, last_error))


class ResultTypeError(BareMetalError):
    """Raised when a query result cannot be interpreted as the expected type (e.g., UiNode)."""


class NoQueryError(BareMetalError):
    """Raised when a UiNodeDescriptor is called without a query to resolve the node."""


class InvalidSelectorError(BareMetalError):
    """Raised when a selector passed to Set Root cannot be parsed as a valid XPath expression."""


class ElementStillPresentError(BareMetalError):
    """Raised when an element is still present/valid after a `Wait Until Gone` timeout elapses."""


class ForeignNodeError(BareMetalError):
    """Raised when an element from one library import is used with another.

    Element handles are not interchangeable: each belongs to the runtime whose provider
    connection produced it (``UiNode.owner_id``). Using one with a different import would
    evaluate against a connection that never created it.
    """


class PinnedElementGoneError(BareMetalError):
    """Raised when a reference pins an element that no longer exists and cannot be looked up again.

    A captured element names one concrete element and carries no selector, so when the provider
    reports it as gone there is nothing left to re-evaluate. Query it again, or use a selector —
    which is what a reference re-evaluated on every use is for.
    """


class PointOutsideVisiblePartError(BareMetalError):
    """Raised when a pointer keyword aimed at an element would act on a point that cannot be seen.

    The point is checked against the element's ``VisibleBounds``, the part of the element its
    containers and the screen leave visible. A point in the clipped part would land on whatever
    lies there instead, so the keyword fails before the pointer moves. Content that the application
    draws past the edge of its container counts as clipped too, although it can be seen; the message
    says how to act on such a point anyway.
    """

    def __init__(self, point: Point, element: str, visible: Rect) -> None:
        self.point = point
        self.visible = visible
        where = (
            'nothing of it can be seen'
            if visible.is_empty()
            else f'its visible part is {visible.x:g},{visible.y:g} {visible.width:g}x{visible.height:g}'
        )
        super().__init__(
            f'The point ({point.x:g}, {point.y:g}) lies outside the visible part of {element}: {where}. '
            'If the element is drawn there, past the edge of its container, give the point as screen '
            'coordinates without the element.'
        )


class UnsharableRootError(BareMetalError):
    """Raised when a root pinning an element is set at a scope that outlives its runtime.

    ``SUITES`` and ``GLOBAL`` hand the value to suites that get their own library instance,
    and therefore their own runtime, in which a pinned element means nothing and cannot be
    re-found. A selector can be shared at those scopes; an element cannot.
    """


# Scope names and their mapping to Robot Framework's variable scopes, mirroring the `VAR`
# syntax (`robot/running/model.py`, `Var._get_scope`) so the vocabulary is RF's, not ours:
# `TASK` is an alias of `TEST`, and `SUITES` is the suite scope extended to child suites.
Scope = Literal['LOCAL', 'TEST', 'TASK', 'SUITE', 'SUITES', 'GLOBAL']

# Scopes that reach suites other than the one setting the value — those suites have their own
# library instance and runtime, so only re-resolvable data (a selector) may travel there.
_CROSS_SUITE_SCOPES: tuple[Scope, ...] = ('SUITES', 'GLOBAL')


PLATYNUI_QUERY_SETTINGS = (
    'PLATYNUI_QUERY_SETTINGS'  # Variable name for storing the current query settings in Robot Framework variables
)


@dataclass(frozen=True, slots=True, kw_only=True)
class QuerySettings:
    """Fully resolved settings for the query wait/retry loop.

    These are the values `_poll` consults on every wait: how long to keep retrying (``timeout``),
    how long to pause between attempts (``retry_interval``) and whether to swallow the errors an
    attempt raises instead of failing on them (``ignore_exceptions``).
    """

    timeout: float = 30.0
    retry_interval: float = 0.1
    ignore_exceptions: bool = False


class QuerySettingsDict(TypedDict, total=False):
    """Partial override of `QuerySettings`; any omitted key inherits the layer below.

    This is the shape callers pass — at import (``query_settings=``), per keyword call
    (``query_overrides=``) or through `Set Query Settings` — as a plain dict, e.g. ``{'timeout': 10}``.
    """

    timeout: float
    retry_interval: float
    ignore_exceptions: bool


# The errors that waiting cannot fix: a wait ends at once on them, whatever ``ignore_exceptions``
# says. A `RuntimeError` comes from AssertionEngine, for an operator it does not know, or from
# Robot Framework, for a ``validate`` expression that cannot be evaluated; like `SystemExit`, it
# ends the wait.
_UNWAITABLE_ERRORS: tuple[type[Exception], ...] = (
    ResultTypeError,
    NoQueryError,
    ForeignNodeError,
    PinnedElementGoneError,
    RootNotFoundError,
    RuntimeError,
)


def _with_last_error(message: str, last_error: Exception | None) -> str:
    """``message``, followed by the error the last attempt raised, the way Robot Framework quotes one.

    ``Wait Until Keyword Succeeds`` ends its failure the same way, and the error reads as it would
    had it failed the keyword itself: its type, then its message, with the type left out where Robot
    Framework leaves it out, as for an ``AssertionError``.
    """
    if last_error is None:
        return message
    return f'{message} The last error was: {ErrorDetails(last_error).message}'


class _NotYet:
    """What an attempt returns when it did not satisfy its wait."""


_NOT_YET = _NotYet()

# A step that the attempt did not reach.
_UNSEEN: Any = object()


@dataclass(slots=True)
class _Attempt:
    """How far one attempt of a wait got, for the failure at the deadline.

    The attempt fills it in step by step, so an attempt that raises still tells how far it got:
    ``result`` is what the selector or expression gave (for `Wait Until Attribute Value` the element,
    or ``None``), ``value`` the attribute's value, and ``mismatch`` why the check did not hold. A
    step the attempt did not reach stays `_UNSEEN`.
    """

    result: Any = _UNSEEN
    value: Any = _UNSEEN
    mismatch: AssertionError | TypeError | None = None


def _poll[R](
    library: 'BareMetal',
    settings: QuerySettings,
    context: Callable[[], 'UiNode | None'],
    attempt: Callable[['UiNode | None', _Attempt], R | _NotYet],
    failure: Callable[[_Attempt, Exception | None], Exception],
    *,
    discard_first: bool,
) -> R:
    """Wait until an attempt satisfies the wait, or fail once ``settings.timeout`` has elapsed.

    Every wait of the library runs here: the element lookup of every keyword and of a root, and
    `Wait Until Gone`, `Wait Until Query` and `Wait Until Attribute Value`. So they agree on this:

    - ``context`` runs first in every attempt and yields the element to evaluate against. It looks
      up the root, and nothing it raises is swallowed: a root that cannot be found ends the wait,
      whatever ``ignore_exceptions`` says.
    - ``attempt`` returns its result, or `_NOT_YET`. An error of `_UNWAITABLE_ERRORS` ends the
      wait. Any other error ends it too, unless ``ignore_exceptions`` is on: then the attempt did
      not satisfy the wait, and its error is the last error, until an attempt completes.
    - The elapsed time is compared with the timeout after each attempt. So there is at least one,
      and nothing is evaluated after the deadline: ``failure`` gets what the last attempt saw and
      the error it raised, and its exception is raised chained to that error.
    - The clock starts after the first ``context``: finding the root takes the root's own timeout,
      not the wait's. A root looked up again during the wait counts, as the attempt it belongs to.

    ``discard_first`` discards the runtime's snapshot before the first attempt as well as before
    every later one. The element lookup keeps it for its first attempt, so that an action right
    after another reuses what that one read. `SystemExit`, `KeyboardInterrupt` and Robot
    Framework's own timeout pass through, since only an `Exception` is caught.
    """
    start: float | None = None
    while True:
        if discard_first or start is not None:
            library.runtime.clear_cache()
        node = context()
        if start is None:
            start = time.monotonic()
        seen = _Attempt()
        last_error: Exception | None = None
        try:
            result = attempt(node, seen)
        except _UNWAITABLE_ERRORS:
            raise
        except Exception as error:
            if not settings.ignore_exceptions:
                raise
            last_error = error
        else:
            if not isinstance(result, _NotYet):
                return result
        if (time.monotonic() - start) > settings.timeout:
            raise failure(seen, last_error) from last_error
        time.sleep(settings.retry_interval)


class UiNodeDescriptor:
    """An element reference: either a selector or a captured element.

    The two forms are deliberately distinct, because they answer different questions:

    - A *selector* (``query`` set) says "whatever matches this path right now". It is pure
      data — the path plus, for a stored root, the root chain it was set under — and is
      re-evaluated on every use. It holds no resolved element between calls, so it always
      follows the current root and the current state of the tree.
    - A *capture* (``node`` set) names one concrete element. It is pinned to that element
      and to the runtime whose provider connection produced it, and is never re-resolved.

    Everything about the *call* — which library resolves it, with which query settings and
    per-call overrides — is supplied by the caller, never stored here. That is what makes a
    reference safe to hand between library imports: it is resolved by whoever is running,
    against that instance's root and runtime.

    One exception to "holds no resolved element": a selector used **as a root** keeps the element
    it resolved to, reused while that element is still live and still belongs to the resolving
    instance. A root is looked up on every attempt of a keyword's wait, on top of the keyword's own
    target, so it is repetition the suite never asked for — and unlike a target selector, whose
    re-evaluation *is* the observation the keyword makes, a root names a container that was pinned
    on purpose. The element is dropped as soon as it stops being valid, so a root still survives its
    window closing and reopening, even in the middle of a wait. Note what this rests on:
    `platynui_native.UiNode.is_valid` is a provider-side liveness check whose trait default is
    ``True`` — a provider that does not implement it gets a root that is never looked up again.
    """

    def __init__(
        self,
        node: UiNode | None,
        query: str | None,
        parent: 'UiNodeDescriptor | None' = None,
        is_root_binding: bool = False,
    ) -> None:
        self.node = node
        self.query = query
        # When this descriptor is used as a stored root, ``parent`` is the root that was effective
        # when it was set; a relative query then drills into it. ``is_root_binding`` marks a
        # descriptor created by ``set_root`` so that restoring a saved root keeps its chain as-is
        # instead of being re-parented.
        self.parent = parent
        self.is_root_binding = is_root_binding
        # Whether the query needs a context node at all. A function of the query string alone, so
        # it is safe to remember on a shared selector; ``None`` until first asked.
        self._context_dependent: bool | None = None
        # The element this selector last resolved to *as a root* (see the class docs). Safe here and
        # nowhere else: `set_root` builds a fresh binding per call, so the object identity is the
        # invalidation — unlike the shared per-query descriptors handed out by
        # `descriptor_from_query`, where a cached element outlived the root it was found under.
        self._root_node: UiNode | None = None

    # A reference is a handle, not a value, as a `UiNode` is: `set_root` restores a root binding
    # by identity, and a binding caches the element of its root. So a copy is the reference
    # itself, and it refuses to pickle; a remote library then keeps it behind a reference on its
    # server, whether pickles are agreed or not, and gives `Set Root` back the very object.

    def __copy__(self) -> 'UiNodeDescriptor':
        return self

    def __deepcopy__(self, memo: dict[int, Any]) -> 'UiNodeDescriptor':
        return self

    def __reduce_ex__(self, protocol: SupportsIndex) -> NoReturn:
        raise TypeError(f'cannot pickle {type(self).__name__!r} object')

    def needs_root(self, library: 'BareMetal') -> bool:
        """Whether resolving this selector has to resolve the library's root first.

        An absolute selector (``/`` or ``//``) starts at the document root and ignores the context
        node, so resolving the root for it is not just wasted work — it makes the lookup fail when
        the root itself has vanished, for a query that never needed it. The runtime's check looks
        into function arguments and operands too: ``count(.//x)`` needs the root, ``count(//x)``
        does not.
        """
        if self.query is None:
            return False
        if self._context_dependent is None:
            try:
                self._context_dependent = library.runtime.is_context_dependent(self.query)
            except EvaluationError:
                # Undecidable here; resolve the root and let the real evaluation report the error.
                self._context_dependent = True
        return self._context_dependent

    @property
    def owner_id(self) -> int | None:
        """The runtime that produced this reference's element, or ``None`` for a selector."""
        return self.node.owner_id if isinstance(self.node, UiNode) else None

    def context_node(self, library: 'BareMetal') -> UiNode | None:
        """The element a keyword evaluates this selector against: the library's root, or ``None``.

        ``None`` is the desktop. Only a selector that needs the root looks it up (see `needs_root`),
        through `BareMetal.root_for`.
        """
        return library.root_for(self.query) if self.needs_root(library) else None

    def resolve(
        self,
        library: 'BareMetal',
        overrides: 'QuerySettingsDict | None' = None,
        as_root: bool = False,
    ) -> UiNode:
        """Resolve to an element for ``library``, waiting per its effective query settings."""
        if isinstance(self.node, UiNode):
            library.require_own_node(self.node)
            if self.node.is_valid():
                return self.node
            if self.query is None:
                raise _pinned_element_gone(self.node)

        query = self.query
        if query is None:
            raise NoQueryError('This element reference has no selector to look the element up with.')

        # A root is looked up on every attempt of a keyword's wait *in addition* to the keyword's own
        # target, so it is the one repetition the suite did not ask for. Reuse it while it is live: a
        # root names a container that was pinned deliberately, and skipping its lookup skips a
        # descendant search with an attribute read per visited node — on a deep tree (Electron, WPF)
        # that is the dominant cost, and `is_valid()` is a single provider call. Target selectors are
        # never cached: re-evaluating them *is* what the keyword is for (see the class docs).
        if as_root and self._root_node is not None:
            cached = self._root_node
            # A selector root may legitimately be handed to another import, which then shares this
            # object — so the owner is part of the question, not just liveness. Foreign or stale
            # means: look it up again, which a selector can always do.
            if cached.owner_id == library.runtime.instance_id and cached.is_valid():
                return cached
            self._root_node = None

        # Effective settings for this resolution: the scoped/default base, with this call's partial
        # override applied on top. Computed once — neither layer changes during a synchronous resolve.
        base = library.query_settings
        settings = replace(base, **overrides) if overrides else base

        def context() -> UiNode | None:
            # A stored root (as_root=True) evaluates against the captured parent chain, so a relative
            # root drills into the enclosing root while an absolute query ignores it. A query target
            # evaluates against the library's current root.
            if as_root:
                return self.parent.resolve(library, as_root=True) if self.parent is not None else None
            return self.context_node(library)

        def attempt(context: UiNode | None, seen: _Attempt) -> UiNode | _NotYet:
            result = library.runtime.evaluate_single(query, context)
            if result is None:
                return _NOT_YET
            if not isinstance(result, UiNode):
                raise ResultTypeError(f'Query {query!r} did not return an element, got: {result!r}')
            return result

        def failure(seen: _Attempt, last_error: Exception | None) -> Exception:
            if as_root:
                return RootNotFoundError(query, settings.timeout, last_error=last_error)
            return ElementNotFoundError(
                _with_last_error(
                    f'No element matched {query!r} within timeout of {settings.timeout} seconds.', last_error
                )
            )

        # The snapshot is kept for the first attempt: an action right after another reuses what that
        # one read. It is discarded before every retry, to resolve transient UI states.
        node = _poll(library, settings, context, attempt, failure, discard_first=False)
        if as_root:
            self._root_node = node
        return node

    @staticmethod
    def convert(value: str | UiNode, library: 'BareMetal') -> 'UiNodeDescriptor':
        """An element, given as a selector or as an element that `Query` returned.

        A selector is an XPath 2.0 expression (see `Finding elements`). It is evaluated again on
        every use, so it finds what matches at that moment, inside the current root when it is
        relative (see `Scoping queries to a container`). An element from `Query` stays that one
        element: it has to come from the same library import, and a keyword fails when it no
        longer exists.
        """
        if isinstance(value, UiNode):
            return UiNodeDescriptor(value, None)
        return library.descriptor_from_query(value)


PLATYNUI_ROOT_DESCRIPTOR = (
    'PLATYNUI_ROOT_DESCRIPTOR'  # Variable name for storing the current root descriptor in Robot Framework variables
)

# Robot Framework's own library identity — the name an unaliased import is registered under.
# It maps to the unsuffixed variable names, so the documented spelling keeps working.
_DEFAULT_LIBRARY_NAME = 'PlatynUI.BareMetal'


def _variable_suffix(library_name: str | None) -> str:
    """Suffix identifying which import a scoped variable belongs to.

    The registered library name is the identity Robot Framework itself uses: within a namespace it
    maps one-to-one to an import (RF rejects a duplicate name), and unlike the instance — which is
    rebuilt for every suite, the library being suite-scoped — it is readable in the variable table.
    """
    if library_name is None or library_name == _DEFAULT_LIBRARY_NAME:
        return ''
    # Anything outside [A-Z0-9_] would collide with Robot's extended variable syntax (``${a.b}``
    # means attribute access), so a dotted or spaced alias has to be folded down.
    return '_' + re.sub(r'[^A-Z0-9_]', '_', library_name.upper())


def _assertion_value(result: Any) -> Any:
    """Unwrap an evaluated query result to the value an assertion should apply to.

    ``evaluate_single`` for a ``.../@X`` step returns an `EvaluatedAttribute`; assertions
    must run against its typed ``.value`` so that the AssertionEngine operators which need
    the native value — ``contains``, ``matches`` and the order operators — work. ``UiNode``
    and native values pass through unchanged.
    """
    if isinstance(result, EvaluatedAttribute):
        return result.value
    return result


def _result_text(result: Any) -> str:
    """How a failure of `Wait Until Query` names what its last attempt got: ``was 0``, ``matched nothing``.

    An attribute is named by its value, since its own representation shows only which attribute it
    is, and an element in the one form in which PlatynUI describes elements.
    """
    if result is None:
        return 'matched nothing'
    if isinstance(result, UiNode):
        return f'was {_element_text(result)}'
    return f'was {_assertion_value(result)!r}'


def _pinned_element_gone(node: UiNode) -> PinnedElementGoneError:
    """The error for a captured element that no longer exists and has no selector to be found again."""
    return PinnedElementGoneError(
        f'The pinned element {node.runtime_id!r} is no longer available, and this reference holds no '
        f'selector to look it up again. Query it again to get a current element, or use a selector, '
        f'which is re-evaluated on every use.'
    )


def _gone_wait_error(target: str, state: str, timeout: float, last_error: Exception | None) -> ElementStillPresentError:
    """The error `Wait Until Gone` raises at its deadline, for ``target`` as its message names it.

    ``state`` says what the last attempt saw when it completed: the target still present, or still
    valid. When the last attempt raised, the target could not be confirmed gone, and its error follows.
    """
    within = f'within timeout of {timeout} seconds.'
    if last_error is not None:
        return ElementStillPresentError(_with_last_error(f'{target} could not be confirmed gone {within}', last_error))
    return ElementStillPresentError(f'{target} {state} {within}')


# The namespace prefixes an attribute name can carry: the runtime's four namespaces.
_ATTRIBUTE_PREFIXES = tuple(ns.as_str() for ns in (Namespace.Control, Namespace.Item, Namespace.App, Namespace.Native))


def _split_attribute_name(attribute_name: str) -> tuple[str | None, str]:
    """Split ``prefix:Name`` into its namespace and its name, as `Get Attribute Value` reads it.

    A prefix that names no namespace is rejected here, before any element is read, so that a wait
    fails at once on it, even when the element has not appeared yet or errors are being ignored.
    """
    if ':' not in attribute_name:
        return None, attribute_name
    namespace, name = attribute_name.split(':', 1)
    if namespace and namespace not in _ATTRIBUTE_PREFIXES:
        raise ValueError(
            f'Unknown namespace prefix {namespace!r} in attribute {attribute_name!r}; '
            f'the prefixes are {", ".join(_ATTRIBUTE_PREFIXES)}.'
        )
    return namespace, name


def _attribute_wait_error(
    seen: _Attempt,
    last_error: Exception | None,
    query: str | None,
    attribute_name: str,
    custom_message: bool,
    timeout: float,
) -> Exception:
    """The error `Wait Until Attribute Value` raises at its deadline, reporting what its last attempt saw.

    When that attempt completed, the error says what it saw: no element, no such attribute, or the
    value and why it did not satisfy the condition. When it raised, the error says how far it got —
    no element, the attribute not read, the value not checked — and quotes its error. With a
    ``custom_message`` the check's error already starts with it, so the element is not named in
    front of it.
    """
    within = f'within timeout of {timeout} seconds'
    node = seen.result if isinstance(seen.result, UiNode) else None
    if node is None:
        return ElementNotFoundError(_with_last_error(f'No element matched {query!r} {within}.', last_error))
    element = _element_text(node)
    if seen.value is _UNSEEN:
        if last_error is not None:
            message = f'Attribute {attribute_name!r} of {element} could not be read {within}.'
            return AttributeNotFoundError(_with_last_error(message, last_error))
        return AttributeNotFoundError(f'Attribute {attribute_name!r} did not appear on {element} {within}.')
    if last_error is not None:
        message = f'Attribute {attribute_name!r} of {element} was {seen.value!r} and could not be checked {within}.'
        return AssertionError(_with_last_error(message, last_error))
    if seen.mismatch is None:
        return AssertionError(
            f'Attribute {attribute_name!r} of {element} was {seen.value!r} and did not become truthy {within}.'
        )
    if isinstance(seen.mismatch, TypeError):
        return TypeError(f'Attribute {attribute_name!r} of {element}: {seen.mismatch} ({within})')
    text = str(seen.mismatch) if custom_message else f'Attribute {attribute_name!r} of {element}: {seen.mismatch}'
    return AssertionError(f'{text} ({within})')


ScrollDirection = Literal['UP', 'DOWN', 'LEFT', 'RIGHT']
"""The visually intended direction for `Pointer Scroll`."""

# One mouse-wheel notch in scroll-delta units. Win32's ``WHEEL_DELTA`` and Wayland's
# ``axis_value120`` both use 120 units per notch, so it is the cross-platform wheel step.
_WHEEL_DELTA = 120.0

# Per-direction unit sign for the native ``(horizontal, vertical)`` scroll delta. A *negative*
# component scrolls the content the visually intended way on each axis, so both ``DOWN`` and
# ``RIGHT`` are negative: vertical ``DOWN`` is the platform's natural negative step (``scroll_step``
# defaults to ``(0, -120)``; X11 wheel button 5), and horizontal ``RIGHT`` matches it (X11 wheel
# button 7). The keyword owns this sign so callers never write signed deltas; flip a row here if a
# platform ever disagrees (the egui acceptance suite asserts the visible direction).
_SCROLL_AXIS_SIGN: dict[ScrollDirection, tuple[float, float]] = {
    'UP': (0.0, 1.0),
    'DOWN': (0.0, -1.0),
    'LEFT': (1.0, 0.0),
    'RIGHT': (-1.0, 0.0),
}


def _scroll_delta(direction: ScrollDirection, ticks: int) -> tuple[float, float]:
    """Map a `Pointer Scroll` ``direction`` and notch count to a native ``(horizontal, vertical)`` delta.

    One notch is `_WHEEL_DELTA` units. The keyword owns the sign so the requested direction is the
    one that becomes visible, freeing callers from the signed-delta convention.
    """
    signs = _SCROLL_AXIS_SIGN.get(direction)
    if signs is None:
        raise ValueError(f'Invalid scroll direction {direction!r}; expected one of UP, DOWN, LEFT, RIGHT')
    magnitude = _WHEEL_DELTA * ticks
    return (signs[0] * magnitude, signs[1] * magnitude)


# Where a pointer keyword's point came from, as its action line names it.
_FROM_ACTIVATION_POINT = 'its activation point'
_FROM_BOUNDS_CENTER = 'the center of its bounds'
_FROM_VISIBLE_CENTER = 'the center of its visible part'
_FROM_OFFSET = 'an offset from its top-left corner'
_FROM_ABSOLUTE = 'absolute coordinates'
_AT_POINTER = 'the current pointer position'


def _visible_bounds(node: UiNode) -> Rect | None:
    """The element's ``VisibleBounds``, or ``None`` when its provider does not report them."""
    try:
        value = node.attribute('VisibleBounds')
    except AttributeNotFoundError:
        return None
    return value if isinstance(value, Rect) else None


def _ensure_in_visible_part(node: UiNode, point: Point) -> None:
    """Refuse a point that lies outside the element's visible part (spec ``pointer-element-targeting``).

    The left and top edges belong to the visible part, the right and bottom edges do not. An
    element whose provider reports no ``VisibleBounds`` is not checked.
    """
    visible = _visible_bounds(node)
    if visible is not None and not visible.contains(point):
        raise PointOutsideVisiblePartError(point, _element_text(node), visible)


def _describe(node: UiNode | None) -> str | None:
    """The element's one-line description, or ``None`` when the action line is off.

    Describing asks the provider for the element's name and id, so it happens only when the
    ``platynui.baremetal`` logger lets DEBUG through, and before the action, which may remove
    the element. A description never makes the keyword fail.
    """
    if node is None or not _LOG.isEnabledFor(logging.DEBUG):
        return None
    return _element_text(node)


def _element_text(node: UiNode) -> str:
    """The element's one-line description, falling back to its runtime id when the provider cannot answer.

    Describing asks the provider, and the element may be gone by then; a message about the element
    must not fail because of that.
    """
    try:
        return node.describe()
    except Exception:  # noqa: BLE001 (a description must not fail the keyword)
        return f'element {node.runtime_id!r}'


def _number(value: float) -> str:
    return str(int(value)) if float(value).is_integer() else f'{value:.2f}'.rstrip('0')


def _point_text(point: Point) -> str:
    return f'({_number(point.x)}, {_number(point.y)})'


def _rect_text(rect: Rect) -> str:
    return f'({_number(rect.x)}, {_number(rect.y)}, {_number(rect.width)}, {_number(rect.height)})'


def _button_name(button: PointerButtonLike) -> str:
    try:
        return PointerButton(button).name
    except ValueError:
        return str(button)


def _plural(count: int, word: str) -> str:
    return f'{count} {word}' if count == 1 else f'{count} {word}s'


def _pointer_target(description: str | None, point: Point | None, source: str) -> str:
    """What a pointer keyword acted on: ``Button "OK" at (412, 305), its activation point``."""
    where = f'at {_point_text(point)}, {source}' if point is not None else f'at {source}'
    return f'{description} {where}' if description is not None else where


def _log_action(verb: str, target: str, details: str | None = None) -> None:
    """Log a keyword's action line at DEBUG, after the native records of the same action.

    ``target`` is text built from descriptions, never an element: the element may be gone.
    """
    if not _LOG.isEnabledFor(logging.DEBUG):
        return
    flush_native_logs()
    if details is None:
        _LOG.debug('%s %s', verb, target)
    else:
        _LOG.debug('%s %s; %s', verb, target, details)


def _typed_length(text: 'KeyboardText') -> str:
    """How a keyboard keyword's line gives its input: the length of a string, or only ``secret``."""
    return _plural(len(text), 'character') if isinstance(text, str) else 'secret'


def _keyboard_target(description: str | None) -> str:
    return description if description is not None else 'the focused element'


def _test_data_hint(message: str) -> str | None:
    """How the runtime's escape hint is written in Robot Framework test data, if it gives one.

    Robot Framework removes a backslash before an unknown character before the keyword runs, so
    the sequence ``\\<`` reaches the keyword only when the test data says ``\\\\<``.
    """
    if '\\<' in message or '\\>' in message:
        return 'In Robot Framework test data, a literal < is written \\\\< (and > as \\\\>).'
    if '\\\\' in message:
        return 'In Robot Framework test data, a backslash is written \\\\\\\\.'
    return None


@library(
    scope='SUITE',
    version=__version__,
    converters={UiNodeDescriptor: UiNodeDescriptor.convert},
    doc_format='ROBOT',
)
class BareMetal(OurDynamicCore):
    """Robot Framework library for automating native desktop applications with PlatynUI.

    BareMetal drives real applications through the operating system's accessibility services — UI
    Automation on Windows, AT-SPI2 on Linux — and presents the whole desktop as one tree of UI
    elements you query with XPath, the same way on every platform. You address an element by what it
    is, not where it is, so a selector keeps matching when a window moves or is resized.

    == Table of contents ==

    %TOC%

    = Elements and attributes =

    Everything you automate is an *element* — a window, a button, a list, a single row in that list,
    a text box. PlatynUI presents the whole desktop as one tree of these elements: each running
    application is a branch, and the elements inside it are the branches below. The tree follows the
    screen: as an application opens a window, loads content or closes a dialog, elements appear in
    and vanish from the tree with it.

    To stay fast, a keyword may reuse what an earlier keyword read of the tree, as long as the
    elements it read still exist. The library reads the screen again after a lookup that found
    nothing (so an action keyword or `Wait Until Exists` keeps retrying against the current UI
    until the element appears), before every `Query`, and on every attempt of `Wait Until Gone`,
    `Wait Until Query` and `Wait Until Attribute Value`. So when a step changes the UI, wait for
    what it brings to appear, or, with `Wait Until Gone`, `Wait Until Query` or `Wait Until
    Attribute Value`, for what it removes to go or what it changes to take effect.

    Every element has a *role* and a set of *attributes*.

    An element's *role* is the kind of thing it is — ``Button``, ``Window``, ``List``, ``ListItem``
    — and it is the name you write for the element in a path. The role is what makes a selector
    portable: a confirmation button is a ``Button`` whether it sits in a toolbar or a dialog, on
    Windows or on Linux, so the same path keeps matching it across applications and platforms.

    An element's *attributes* are the facts about it — what it is called, whether it can be used,
    where it sits on screen. You use them two ways: you *filter* on an attribute to single out the
    element you mean (two buttons that differ only by their ``@Name``), and you *read* an attribute
    to check the application's state (is this checkbox enabled, what does that label say). An
    attribute is always written with a leading ``@``. The ones you reach for most often:

    | = Attribute = | = Meaning = |
    | ``@Name`` | the visible label or caption |
    | ``@Id`` | a stable, language-independent identifier — prefer it when it is set |
    | ``@Role`` | the element's kind, the same name you use for it in a path |
    | ``@Bounds`` | the element's screen rectangle |
    | ``@IsVisible`` | whether the element is currently shown |
    | ``@IsInView`` | whether any part of the element can be seen right now |
    | ``@VisibleBounds`` | the part of ``@Bounds`` that can be seen; empty when nothing of it can |
    | ``@IsEnabled`` | whether the element can be interacted with |
    | ``@IsFocused`` | whether the element currently holds the keyboard focus |

    ``@IsVisible`` and ``@IsInView`` answer different questions. ``@IsVisible`` says whether the
    application shows the element at all; ``@IsInView`` says whether any part of it lies inside what
    its window, the scroll areas around it and the screen leave visible. A tab scrolled out of its tab
    bar is visible but not in view; a tab cut off by the edge of its tab bar is in view, and its
    ``@VisibleBounds`` tell which part of it can be seen. An element inside a closed dialog is in
    view neither. Neither attribute notices another window or a popup lying on top of the element.
    Both also take every container to cut off what lies beyond its edge: content that an application
    draws past the edge of its container, as a web page can, counts as cut off there, although you
    can see it.

    These few are *standard*: PlatynUI gives them the same name on every platform, so a path that
    filters on ``@Name`` or ``@IsEnabled`` behaves the same on Windows and on Linux. They are not
    the whole story, though. An element also carries whatever else fits it — a slider its value, a
    selectable row whether it is selected, a window whether it is ``@IsActive``, ``@IsMinimized`` or
    ``@IsMaximized``, an application its process details. And beneath the standard set it can surface
    raw, technology-specific values straight from the accessibility platform under the ``native:``
    prefix; those are passed through untouched and differ from one platform to the next. Which
    attributes a target actually offers therefore depends on the application and the platform
    underneath it; the PlatynUI Inspector shows exactly what a given element exposes and is the
    source of truth.

    == Namespaces ==

    A role belongs to one of four namespaces, written as a prefix. ``control:`` is the default for
    element names — ``//Button`` is ``//control:Button`` — so only the others are spelled out:

    | = Prefix = | = Selects = |
    | ``control:`` | ordinary elements — the default |
    | ``item:`` | items inside containers: ``ListItem``, ``TabItem``, ``TableCell`` ... |
    | ``app:`` | a running application (see `Targeting a specific application`) |
    | ``native:`` | raw, technology-specific roles and attributes |

    Attributes have no default namespace (unlike element names), so a standard attribute is written
    bare — ``@Name``, ``@Id``, ``@Bounds``, an application's ``@ProcessId`` — while the others keep
    their prefix: an application's process details under ``@app:...`` (see `Process attributes`),
    and the raw, technology-specific values under ``@native:...``.

    | @{rows}=    `Query`    Window[@Name="Mail"]//List[@Name="Inbox"]/item:ListItem

    = Finding elements =

    `Query` evaluates an XPath 2.0 expression against the live tree. You select an element by its
    role and filter on its attributes in ``[...]`` — exactly, partially, by regular expression, or by
    position:

    | `Pointer Click`    //Button[@Name="OK"]    # exact text
    | `Keyboard Type`    //Edit[starts-with(@Name, "Address")]    12 Main St    # partial text
    | `Get Attribute Value`    //CheckBox[matches(@Name, "Option [0-9]+")]    IsEnabled    # regular expression
    | `Pointer Click`    (//Button)[last()]    # by position

    ``=`` is exact and case-sensitive; use ``contains()``, ``starts-with()`` or ``matches()`` for
    partial text. The usual XPath 2.0 string, numeric and boolean functions are available. Filter on
    ``@Id`` instead of ``@Name`` when it is set — it is stable and language-independent.

    To match on more than one fact, combine conditions with ``and`` / ``or`` in one predicate, or
    chain predicates. A boolean attribute such as ``@IsVisible`` is compared with ``true()`` or
    ``false()`` — not the strings ``"true"``/``"false"``:

    | `Pointer Click`    //Button[@Name="Save" and @IsVisible=true()]    # named *and* visible
    | `Pointer Click`    //Button[@Name="OK" or @Name="Yes"]    # either label

    Matches come in document order: the order in which you meet the elements reading the tree from
    the top, each element before its children. A keyword that needs one element acts on the first.

    A position counts within its own step, once for every element the step starts from.
    ``//Button[2]`` matches every button that is the second button of its parent — possibly several
    — while ``(//Button)[2]`` is the second button of the whole search. Put the search in parentheses
    whenever you mean "the n-th match":

    | `Pointer Click`    (//Button)[2]    # the second button of all
    | @{seconds}=    `Query`    //Button[2]    # the second button of every parent

    The same parentheses help when you pick a child by position below a container that you know is
    unique. ``.//Table[@Name="Orders"]/*[544]`` has to rule out another *Orders* table nested in one
    of the 543 cells before the one you want, whose cells would come first, so it looks inside each
    of them. ``(.//Table[@Name="Orders"])[1]/*[544]`` stops at the first table, and only counts its
    cells:

    | `Get Attribute Value`    (.//Table[@Name="Orders"])[1]/*[544]    Name

    == Narrowing the search ==

    A bare ``//`` is quick to write, but it searches the *whole desktop*: ``//Edit[@Name="Street"]``
    matches every street field on screen, across every window of every program. And the same label
    often repeats *within* one window — a customer form may carry the same *Street* field in both its
    *Delivery* and *Billing* address groups — so even a single window can hold several matches. You
    narrow the path until it names exactly the field you mean, and each step you add is more precise
    *and* faster, because the search then stays inside a smaller part of the tree.

    First, *to its window*. A window is a child of the desktop, and the desktop is the default context
    (see `Scoping queries to a container`), so a plain ``Window`` step reaches a top-level window — no
    leading ``/`` — and ``//`` descends into it. Being relative, the step also follows any `Set Root`
    you have set. (Avoid a leading ``//Window``: it rescans the whole desktop and would also match a
    window nested inside another.)

    | `Keyboard Type`    Window[@Name="Customer"]//Edit[@Name="Street"]    221B Baker St

    Here the window alone is still not enough — the *Street* field lives in two groups, so the path
    matches both. Narrow on *to the group* that surrounds the field you want:

    | `Keyboard Type`    Window[@Name="Customer"]//Group[@Name="Billing"]//Edit[@Name="Street"]    221B Baker St

    Finally, when several programs — or several copies of one — are open, narrow *to the application*:
    match its ``app:`` node by name so the query cannot stray into another program, or by ``ProcessId``
    to single out one exact instance (see `Targeting a specific application`). You can spell the whole
    path out in one go:

    | `Focus`    app:Application[@Name="CRM"]/Window[@Name="Customer"]//Group[@Name="Billing"]//Edit[@Name="Street"]

    That prefix is a mouthful to repeat on every step, so this is usually the point to set it once as
    the root with `Set Root` and address the rest relative to it (see `Scoping queries to a
    container`):

    | `Set Root`    /app:Application[@Name="CRM"]
    | `Focus`       Window[@Name="Customer"]//Group[@Name="Billing"]//Edit[@Name="Street"]

    == Steps and axes ==

    A path is a series of *steps* separated by ``/``, and each step moves from where you are now to
    elements in one direction — that direction is its *axis*. The forms you have already seen are
    the everyday ones, written in shorthand:

    | = Step = | = Moves to = |
    | ``/`` | the direct children, one level down |
    | ``//`` | any descendant, at any depth below |
    | ``.`` | the current element itself |
    | ``..`` | the parent |
    | ``@`` | an attribute of the current element (a value, not another element) |
    | ``*`` | any element, whatever its role |

    A leading ``/`` or ``//`` starts from the desktop, so the path is *absolute*; a path without one —
    a plain ``Window`` step, or a leading ``.`` or ``..`` — starts from the current root, so it is
    *relative*. This is the distinction `Scoping queries to a container` builds on.

    When you need a direction the shorthand has no symbol for — an ancestor, a sibling — name the
    axis in full as ``axis::Role``:

    | ${dialog}=    `Query`    //Button[@Name="OK"]/ancestor::Dialog    only_first=${True}
    | @{later}=     `Query`    //item:ListItem[@Name="Today"]/following-sibling::item:ListItem

    The named axes are ``child::``, ``descendant::``, ``parent::``, ``ancestor::``,
    ``ancestor-or-self::``, ``following-sibling::``, ``preceding-sibling::`` and ``following::``.

    = Acting on elements =

    The action keywords — pointer (click, press, move), keyboard, focus, window control (move,
    resize, minimize, maximize, activate, close), screenshots and highlight — take either a selector
    or an element you captured with `Query`. Each waits for its target (see `Waiting for elements`):

    | `Maximize Window`   Window[@Name="Editor"]
    | `Pointer Click`     Window[@Name="Editor"]//Button[@Name="New"]
    | `Keyboard Type`     Window[@Name="Editor"]//Edit[@Name="Title"]    Q3 Report

    Each action keyword logs one line at Robot Framework's ``DEBUG`` level once it has acted: the
    element as it was before the action, the point it used and where that point came from, and the
    button, clicks or ticks. At the default ``INFO`` level these lines cost nothing, so leave the level
    there unless you are looking for something:

    | clicked Button "OK" #ok at (412, 305), its activation point; button LEFT, 1 click

    Or capture an element once with `Query` and reuse it — every keyword takes it the same way:

    | ${save}=    `Query`    Window[@Name="Editor"]//Button[@Name="Save"]    only_first=${True}
    | `Pointer Click`    ${save}
    | `Highlight`        ${save}

    == Bringing windows to the front ==

    Acting on a window that sits in the background is unreliable, so most action keywords raise the
    target's top-level window to the front before they act. The reason differs by input kind but
    points the same way: a pointer click lands on whatever window is visually on top at its screen
    coordinates, and keyboard input goes to the window the desktop currently treats as active —
    focusing an element on its own only moves focus *within* its application and does not guarantee
    that its window is the active one. `Take Screenshot` of an element and `Highlight` are in the
    same boat: they read the element's on-screen rectangle, which a window in front would cover.

    So the pointer keywords, the keyboard keywords, `Focus`, `Take Screenshot` (for an element) and
    `Highlight` bring the element's top-level window forward, then act. This is governed by the
    ``auto_activate`` import setting (default ``${True}``); turn it off to leave the window stacking
    order untouched — for instance when you deliberately drive a background window, or do not want a
    test to steal the foreground. Each of these keywords also takes a per-call ``activate`` that
    overrides the import default for a single call:

    | `Pointer Click`    Window[@Name="Settings"]//Button[@Name="OK"]    activate=${False}

    The window keywords (`Move Window`, `Maximize Window`, `Close Window`) are the exception: they
    drive a window through its own controls rather than its screen position (see `Window control`),
    so they have no ``activate`` and never need it. `Activate Window` and `Bring To Front` do raise a
    window — but that is the whole point of those two.

    == Window control ==

    The window keywords — `Move Window`, `Resize Window`, `Minimize Window`, `Maximize Window`,
    `Restore Window`, `Activate Window` and `Close Window` — differ from the rest in one way: they do
    not merely *find* a window, they ask it to change state. Whether a particular window can be
    maximized, moved or closed is not assumed — it is a capability the application and the window
    manager expose, and not every window offers every one (a fixed-size tool window may refuse to
    resize; a splash screen may have no close affordance). Each keyword probes for the capability it
    needs and fails with a clear error when the target does not offer it, rather than appearing to
    succeed while nothing happens.

    Two of them only change which window is in front: `Activate Window` (like `Bring To Front`) raises
    a window and gives it the keyboard focus. Raising never changes a window's size: a minimized
    window comes back the way it was before it was minimized — maximized if it was maximized — and a
    maximized window stays maximized. The others change a window's display state — and
    `Restore Window` is the inverse of `Minimize Window` and `Maximize Window`, returning a minimized
    or maximized window to the floating size and position it had before.

    = What a query gives you =

    `Query` returns a list: empty if nothing matched, one entry per match. Pass ``only_first=${True}``
    for just the first match, or ``${None}`` when there is none — the way to check that something is
    absent. The expression's last step decides what each entry is:

    - an *element*, when it selects nodes (``//Button``) — a handle for the action keywords, exposing
      ``${el.role}``, ``${el.name}``, ``${el.id}`` and ``${el.runtime_id}``;
    - an *attribute*, when it ends in an attribute step (``.../@Name``) — ``${attr.value}`` holds the
      typed value (``@IsEnabled`` a boolean, ``@Bounds`` a ``Rect``) and ``${attr.owner()}`` the
      element it belongs to;
    - a plain *value*, when it computes one — ``count(//Button)`` or ``string-join(//Button/@Name, ", ")``.

    | @{buttons}=    `Query`    //Button    # elements
    | @{names}=      `Query`    //Button/@Name    # attributes
    | ${n}=          `Query`    count(//Button)    only_first=${True}    # a value

    The attribute step is just another step, so two more things follow. Walk an axis before it and
    you read from a *related* element rather than the matched one — the name of the window a button
    sits in is its ``ancestor::Window/@Name``. And since ``//Button/@Name`` above already yields one
    name per button, ``string-join(...)`` folds them into a single string:

    | ${window}=    `Query`    //Button[@Name="OK"]/ancestor::Window/@Name    only_first=${True}    # its window's name
    | ${names}=     `Query`    string-join(//Button/@Name, ", ")    only_first=${True}    # "OK, Cancel, ..."

    Two queries that find the same element give equal elements, even when the queries or the
    keywords differ, so ``Should Be Equal`` tells whether two results are the same button.
    Elements from two imports of the library are never equal: each import has its own connection
    to the desktop. A copy of an element is that element again, also in a dictionary copied with
    ``Copy Dictionary`` and ``deepcopy=${True}``.

    | ${first}=     `Wait Until Exists`    //Button[@Name="OK"]
    | ${second}=    `Query`    //Button[@Name="OK"]    only_first=${True}
    | Should Be Equal    ${first}    ${second}    # the same button

    = Reading and checking values =

    `Get Attribute Value` reads one attribute of one element and, in the same call, can assert on it: add
    an operator and the expected value, and the keyword fails if it does not hold.

    | ${enabled}=    `Get Attribute Value`    Window[@Name="Settings"]//Button[@Name="Save"]    IsEnabled
    | `Get Attribute Value`    Window[@Name="Settings"]//Button[@Name="Save"]    IsEnabled    ==    ${True}
    | `Get Attribute Value`    Window[@Name="Settings"]//CheckBox[@Name="Dark mode"]    IsEnabled    ==    ${False}

    Operators include ``==``, ``!=``, ``contains``, ``starts``, ``ends`` and ``matches`` (see
    [https://github.com/MarketSquare/AssertionEngine|AssertionEngine]). For several values at once,
    or a computed one, read them through `Query` instead.

    `Get Attribute Value` reads and checks the value once, at the moment it runs. When an action changes a
    value a moment later — a window that finishes maximizing, a label that updates after a click —
    wait for the new value with `Wait Until Attribute Value` instead: it takes the same element,
    attribute and operators, and reads the attribute again until the check holds.

    | `Maximize Window`    Window[@Name="Settings"]
    | `Wait Until Attribute Value`    Window[@Name="Settings"]    IsMaximized    ==    ${True}

    = Scoping queries to a container =

    Every query runs against a *context node*, the desktop by default. Scope it to a container you
    found and relative selectors (a plain ``Window`` step, ``.//``, ``./``, axes like ``child::``)
    search inside it; an absolute ``/`` or ``//`` ignores the context and starts again at the desktop.

    For one query, pass ``root``:

    | ${inbox}=    `Query`    Window[@Name="Mail"]//List[@Name="Inbox"]    only_first=${True}
    | @{items}=    `Query`    .//item:ListItem    root=${inbox}

    `Set Root` makes a root the default for everything that follows, so you stop repeating a long
    prefix. A new `Set Root` is itself resolved against the current one: a relative root narrows it
    step by step (``..`` widens again), an absolute root switches away. It returns the previous root,
    and ``Set Root    ${None}`` clears it back to the desktop:

    | `Set Root`        /app:Application[@Name="Editor"]    # work inside the Editor from here on
    | `Set Root`        .//Dialog[@Name="Save"]              # narrow to its Save dialog
    | `Pointer Click`   .//Button[@Name="Save"]

    == Scope ==

    A root lives as long as the Robot Framework variable it is kept in; ``scope`` chooses which. All
    of them except ``GLOBAL`` clear themselves when that scope ends, so there is no teardown to
    remember:

    | = scope = | = The root applies to = |
    | ``LOCAL`` (default) | the current test or keyword, not the keywords it calls |
    | ``TEST`` (or ``TASK``) | the whole test, including called keywords |
    | ``SUITE`` | every test in the suite, but not the suites below it |
    | ``SUITES`` | the suite *and* every suite below it |
    | ``GLOBAL`` | everywhere, for the rest of the run |

    | `Set Root`    /app:Application[@Name="Editor"]    scope=SUITE

    These are Robot Framework's own scope names, with the same meanings its ``VAR`` syntax gives
    them — including that ``SUITE`` stops at this suite while ``SUITES`` continues into the suites
    below. ``SUITES`` is what makes a directory's ``__init__.robot`` usable as a fixture: launch the
    application once and pin it as the root for every suite it contains.

    Also Robot Framework's behavior: setting a value at a wider scope overwrites it in the narrower
    ones. After a ``GLOBAL`` root, clearing it therefore leaves you at the desktop — an earlier
    ``TEST`` or ``SUITE`` root does not come back. `Set Root` returns the root that was set at the
    scope you name, so keep that return value if you want to restore it.

    The root stores the *selector*, not a fixed element. It keeps using the element the selector
    found while that element exists, and looks the selector up again once it is gone, so the root
    keeps working after its window closes and reopens — in the middle of a wait too, since a waiting
    keyword checks the root on every attempt. A root that cannot be found fails the keyword with its
    own error, even with ``ignore_exceptions``. (It lives in
    ``${PLATYNUI_ROOT_DESCRIPTOR}``, but set it through `Set Root` — the raw variable holds an
    internal value.)

    You can also pin one concrete element, by passing something you captured from `Query` instead of
    a selector. That is fine at ``LOCAL``, ``TEST`` and ``SUITE``, but not at the two scopes that
    leave this suite: a suite below builds its own runtime, in which a pinned element cannot be found
    again, so a captured root at ``SUITES`` or ``GLOBAL`` is refused rather than stored.

    == One root per import ==

    The root belongs to the library import that set it. If you import the library more than once —
    to drive two sessions, or with different settings — each import keeps its own root and its own
    query settings, and neither sees the other's:

    | Library    PlatynUI.BareMetal    AS    APP
    | Library    PlatynUI.BareMetal    config={'platform': {'x11': {'display': ':1'}}}    AS    REMOTE
    | `APP.Set Root`       /app:Application[@Name="Editor"]    # REMOTE still starts at its desktop

    Each import stores its root under its own variable, named after the import: the plain import
    uses ``${PLATYNUI_ROOT_DESCRIPTOR}``, an import named ``APP`` uses
    ``${PLATYNUI_ROOT_DESCRIPTOR_APP}`` (and likewise for ``${PLATYNUI_QUERY_SETTINGS}``).

    Elements follow the same rule, and more strictly: an element you got from one import cannot be
    used with another — it is a live handle into *that* import's session, and passing it elsewhere
    fails rather than silently acting on the wrong session. Pass the *selector* instead, which any
    import can resolve for itself.

    = Targeting a specific application =

    When several programs are open, anchor your selectors to the program itself so they cannot drift
    into the wrong one. Each application is an *application element* in the ``app:`` namespace, with
    the windows and elements it owns beneath it, so matching its name scopes everything below it to
    that program. Either prefix a single query with it:

    | `Pointer Click`    app:Application[@Name="Editor"]//Button[@Name="Save"]

    or make it the root, so every relative selector that follows stays inside that program:

    | `Set Root`        /app:Application[@Name="Editor"]
    | `Pointer Click`   .//Button[@Name="Save"]

    The node also carries the process. If you launched the program and know its process id, matching
    on it pins the query to that one instance even when several copies run (``ProcessId`` is a number
    — no prefix, no quotes; ``Start Process`` and ``Get Process Id`` are Robot Framework's built-in
    Process keywords):

    | ${proc}=    Start Process     editor
    | ${pid}=     Get Process Id    ${proc}
    | `Set Root`    /app:Application[@ProcessId=${pid}]

    == Process attributes ==

    An application element also describes its process. Apart from ``@ProcessId`` these attributes
    carry the ``app:`` prefix:

    | = Attribute = | = What it holds = |
    | ``@ProcessId`` | the process id, a positive number |
    | ``@app:ProcessName`` | the program's file name, without folder or, on Windows, ``.exe``: ``python3.12`` |
    | ``@app:ExecutablePath`` | the full path of that program |
    | ``@app:CommandLine`` | Windows: the line the process was started with, quotes included; Linux: the arguments |
    | ``@app:UserName`` | the account the process runs as: ``DOMAIN\\user`` on Windows, the login name on Linux |
    | ``@app:StartTime`` | when the process started, in UTC to the second: ``2026-09-28T19:45:59Z`` |
    | ``@app:Architecture`` | Windows only: ``x86``, ``x64``, ``arm`` or ``arm64``, as the process runs |

    On Linux the command line is the arguments joined by spaces. On Windows a local account has the
    computer name as its domain, and a 32-bit program on 64-bit Windows reports ``x86``.

    Each of them may be absent. An attribute is there only when it could be read for that very
    process — a process of another user, for example, may not reveal its command line — and it is
    never filled in with an empty or a made-up value. So test for one before you rely on it:
    ``[@app:CommandLine]`` is true exactly when the command line is there, and `Get Attribute Value` fails
    for one that is not. Once the process has ended, its application element reports none of them.

    | `Set Root`       /app:Application[@app:ProcessName="ledger"][@app:UserName]
    | ${started}=    `Get Attribute Value`    /app:Application[@ProcessId=${pid}]    app:StartTime

    = Waiting for elements =

    Action and read keywords *wait* for their target, and knowing why explains most of what follows.
    Real applications are asynchronous: after you click *New*, the editor window needs a moment to
    open; a list fills in only once its data has loaded; a dialog you dismiss lingers for a few frames
    before it is gone. If a keyword inspected the tree only once, your tests would pass or fail at the
    mercy of how fast the machine happens to be that day.

    So every action and read keyword re-evaluates your selector against the live tree every
    ``retry_interval`` and acts the moment the element appears; only once ``timeout`` has elapsed does
    it give up and fail, with an error naming the selector and how long it waited. This is why you
    almost never need an explicit `Sleep`: state *what* you expect to be there and the keyword waits
    for exactly that, no longer.

    `Query` is the deliberate exception. It is a snapshot of the tree at the instant you call it and
    returns straight away with whatever matches right then — possibly nothing. That makes it the tool
    for *asking about* the UI rather than *acting on* it: counting how many rows a table has, or
    checking whether a dialog is open *right now* — `Wait Until Exists` would block for the full
    timeout before it could tell you that it is not. To wait until something has gone, use
    `Wait Until Gone`.

    Three settings govern the wait, together the *query settings*:

    | = Setting = | = Meaning = |
    | ``timeout`` | how long to keep retrying before giving up, in seconds (default ``30``) |
    | ``retry_interval`` | the pause between attempts, in seconds (default ``0.1``) |
    | ``ignore_exceptions`` | keep retrying when an attempt raises; a timeout quotes its error (default ``False``) |

    ``timeout`` is the headroom for the slowest thing you wait on. Thirty seconds suits most UIs; raise
    it when an application is slow to start or an action takes a while to settle (a save that talks to
    the network), and lower it when you *expect* an element to be present already and would rather fail
    fast than sit through the default.

    ``retry_interval`` is how long the lookup pauses between attempts. The default tenth of a second is
    responsive without hammering the platform's accessibility layer on every poll; you rarely need to
    change it — raise it only if polling itself turns out to be expensive on a particular provider.

    ``ignore_exceptions`` concerns the attempts that do not merely *miss* but *raise*. An expression
    can raise for a moment while the application is still getting to the state you wait for:
    ``//Text[xs:integer(@Name) > 3]`` raises as long as a label does not show a number yet. With this
    off (the default) the first such error fails the keyword at once; with it on, the loop swallows
    the error and keeps retrying until the timeout, so the keyword succeeds once the value has
    settled. Turn it on deliberately and narrowly: it also masks a genuinely wrong selector that
    would otherwise fail fast, turning a clear error into a long wait.
    If the last attempt before the timeout raised, the failure quotes that error.

    A few errors end the wait even with ``ignore_exceptions``, because waiting cannot fix them: a
    selector that yields a value where an element is needed, an element from `Query` — or a root
    pinned to one — that no longer exists, a `Set Root` root that is not found within its own
    ``timeout``, and a ``validate`` expression that raises.

    == Tuning the wait ==

    You set the query settings on three levels, each with a different reach, naming only the fields you
    want to change — the rest are inherited.

    *For the whole suite*, as the baseline, when you import the library:

    | Library    PlatynUI.BareMetal    query_settings={'timeout': 60}

    *For a stretch of a test* that needs more (or less) patience than the rest — a slow login, say —
    with `Set Query Settings`. It works exactly like `Set Root` and takes the same ``scope`` names: a
    change at ``LOCAL``, ``TEST``, ``SUITE`` or ``SUITES`` clears itself when that scope ends, so
    there is no teardown to remember. ``GLOBAL`` is the exception — it lasts for the rest of the run
    and has to be reset deliberately.

    | `Set Query Settings`    {'timeout': 60}    scope=TEST

    *For one stubborn element*, with a keyword's ``query_overrides`` argument, which affects that call
    alone:

    | `Pointer Click`    Window[@Name="Editor"]//Button[@Name="Save"]    query_overrides={'timeout': 10}

    The three form a chain, and the most specific wins: a per-call ``query_overrides`` overrides the
    scope, which overrides the import baseline. The import and scope levels apply to *every* lookup —
    including the re-resolution of a `Set Root` root — whereas ``query_overrides`` tunes only that one
    keyword's own target; if you need to wait longer for the root as well, set it at the scope level.

    One subtlety worth keeping in mind: ``timeout`` bounds the keyword's own wait, while the root keeps
    its own. Every attempt looks the root up first, and when the root has to be searched for again,
    that search may take up to the root's ``timeout`` — so in the worst case a single keyword can
    wait longer than the number you set.

    == Waiting explicitly ==

    Most of the time you never wait by hand — you state what you expect and the action or read keyword
    waits for exactly that. Now and then, though, you want a *pure* synchronization point: wait for a
    splash screen to vanish before carrying on, wait for a window to open without acting on it yet, or
    wait for a row count to settle. Four keywords cover this, all governed by the same query settings as
    everything else (see `Tuning the wait`) and tuned per call with ``query_overrides``:

    - `Wait Until Exists` waits for a selector to resolve to an element and *returns* it — the waiting
      companion to `Query`, which does not wait. It is element-only.
    - `Wait Until Gone` waits for the opposite: a selector that matches nothing, or a captured element
      that becomes invalid. For a value condition — a count dropping to zero, say — use `Wait Until
      Query` instead.
    - `Wait Until Query` waits until an XPath result satisfies a condition. It takes the same assertion
      operators as `Get Attribute Value`; with no operator it waits until the result is truthy. Unlike
      `Get Attribute Value` it works on the raw query result: an attribute step is checked by its
      value, and ``count(...)`` by its number.
    - `Wait Until Attribute Value` waits until one attribute of one element has the value you expect,
      and returns that value. It takes the element, the attribute and the operators as
      `Get Attribute Value` does; with no operator it waits until the value is truthy.

    | `Wait Until Exists`    Window[@Name="Save As"]    # wait for the dialog, then return it
    | `Wait Until Gone`      Window[@Name="Please wait"]    # wait until the splash is gone
    | `Wait Until Query`     count(//item:ListItem)    >    ${0}    # wait until the list has filled
    | `Wait Until Attribute Value`    Window[@Name="Import"]//Button[@Id="next"]    IsEnabled    # wait until enabled

    = Input timing and motion =

    BareMetal generates real keystrokes and pointer movements. Out of the box they are quick and
    direct, which suits most automation — but you can slow them down or shape them when an
    application needs a moment to settle between inputs, when you want human-like pointer movement,
    or when a screen recording should be easy to follow.

    There are two places to tune this. ``keyboard_profile``, ``pointer_settings`` and
    ``pointer_profile`` set the defaults for the whole suite when you import the library; every
    keyboard and pointer keyword also takes an ``overrides`` argument that adjusts a single call.
    Each is a dict, you name only the fields you want to change, and a per-call ``overrides`` wins
    over the profile for that one call.

    == Keyboard timing ==

    ``keyboard_profile`` and the keyboard keywords' ``overrides`` share these millisecond delays:

    | = Field = | = Delay = |
    | ``press_delay_ms`` | after a key is pressed, before it is released |
    | ``release_delay_ms`` | after a key is released |
    | ``between_keys_delay_ms`` | between one key and the next |
    | ``chord_press_delay_ms`` | between presses within a modifier chord |
    | ``chord_release_delay_ms`` | between releases within a chord |
    | ``after_sequence_delay_ms`` | after the whole key sequence |
    | ``after_text_delay_ms`` | after typed text |

    | Library    PlatynUI.BareMetal    keyboard_profile={'press_delay_ms': 20, 'between_keys_delay_ms': 30}
    | `Keyboard Type`    Window[@Name="Login"]//Edit[@Name="PIN"]    1234    overrides={'between_keys_delay_ms': 200}

    == Pointer clicks ==

    ``pointer_settings`` holds the click semantics:

    | = Field = | = Meaning = |
    | ``double_click_time_ms`` | how quickly two clicks count as a double-click |
    | ``double_click_size`` | how close together the two clicks must land |
    | ``default_button`` | the button a click uses when none is given |

    | Library    PlatynUI.BareMetal    pointer_settings={'double_click_time_ms': 400}

    == Pointer motion ==

    ``pointer_profile`` and the pointer keywords' ``overrides`` shape how the pointer travels.
    ``motion`` picks the path:

    | = Mode = | = Path to the target = |
    | ``DIRECT`` | jump straight there, no visible travel |
    | ``LINEAR`` | a straight line |
    | ``BEZIER`` | a curved line |
    | ``OVERSHOOT`` | overshoot, then settle back |
    | ``JITTER`` | a straight line with a small wobble |

    These knobs refine the movement and the click pacing:

    | = Field = | = Effect = |
    | ``speed_factor`` | scales the overall movement speed |
    | ``overshoot_ratio`` | how far an ``OVERSHOOT`` goes past the target |
    | ``curve_amplitude`` | how pronounced the ``BEZIER`` curve is |
    | ``jitter_amplitude`` | the size of the ``JITTER`` wobble |
    | ``multi_click_delay_ms`` | the pause between clicks of a multi-click |
    | ``approach_steps`` | how many last steps before the target arrive spaced out — 3; ``0`` turns it off |
    | ``approach_interval_ms`` | the least time between those last steps — 20 |

    Every move except a ``DIRECT`` jump ends with that spaced-out approach. Some applications decide
    what a click means from how the pointer moved before it, and a fast move would otherwise reach
    them as a single jump — a menu item clicked right after its menu opened may then not react. A
    short move therefore takes at least as long as its approach; a long one keeps its usual
    duration.

    | Library    PlatynUI.BareMetal    pointer_profile={'motion': 'BEZIER', 'speed_factor': 0.5}
    | `Pointer Click`    Window[@Name="Editor"]//Button[@Name="Save"]    overrides={'speed_factor': 0.3}

    == Pointer scrolling ==

    `Pointer Scroll` turns the mouse wheel by a number of notches (``ticks``) in a ``direction`` —
    ``UP``, ``DOWN``, ``LEFT`` or ``RIGHT`` — over an element, at coordinates, or at the current
    pointer position; you never write a signed delta. Its pacing lives in ``pointer_profile`` (and a
    per-call ``overrides``):

    | = Field = | = Effect = |
    | ``scroll_step`` | the wheel delta applied per animation step |
    | ``scroll_delay_ms`` | the pause between scroll steps |

    | `Pointer Scroll`    Window[@Name="Mail"]//List[@Name="Inbox"]    direction=DOWN    ticks=${3}

    = A short example =

    | `Pointer Click`     Window[@Name="Editor"]//Button[@Name="New"]    # start a new document
    | `Keyboard Type`     ${None}    Q3 Report    # type into the focused field
    | `Get Attribute Value`    Window[@Name="Editor"]//Button[@Name="Save"]    IsEnabled    ==    ${True}    # enabled
    | `Take Screenshot`
    """

    def __init__(
        self,
        *,
        keyboard_profile: KeyboardProfileLike | None = None,
        pointer_settings: PointerSettingsLike | None = None,
        pointer_profile: PointerProfileLike | None = None,
        auto_activate: bool = True,
        query_settings: QuerySettingsDict | None = None,
        config: dict[str, Any] | None = None,
        use_mock: bool = False,
        native_log_level: str | None = None,
    ) -> None:
        """Import the library, optionally tuning window activation and input behaviour.

        | Library    PlatynUI.BareMetal

        All arguments are optional. ``auto_activate`` governs window raising before actions (see
        `Bringing windows to the front`); ``query_settings`` sets how long lookups wait (see
        `Waiting for elements`); the three *profile* arguments set the default timing and motion of
        generated input, each given as a dict of the fields you want to change (see `Input timing
        and motion`):

        | = Argument = | = What it does = |
        | ``auto_activate`` | raise an element's window to the front before acting on it — default ``True`` |
        | ``query_settings`` | query *waiting*: ``timeout``, ``retry_interval`` and ``ignore_exceptions`` |
        | ``keyboard_profile`` | keyboard *timing*: delays around key presses, chords and whole sequences |
        | ``pointer_settings`` | pointer *behaviour*: double-click interval and size, and the default button |
        | ``pointer_profile`` | pointer *motion*: speed, acceleration, curve, overshoot and jitter |
        | ``config`` | *session* binding: which display server and accessibility bus this runtime drives |
        | ``native_log_level`` | *diagnostics*: how much of PlatynUI's own logging reaches the log — default ``warn`` |

        | Library    PlatynUI.BareMetal    auto_activate=${False}    query_settings={'timeout': 60}

        ``config`` binds this runtime to a specific session and is separate from the behavioural
        dictionaries above: where those tune *how* input and waiting behave, ``config`` selects *what*
        the runtime connects to. It is a nested dict with two buckets, each keyed by a
        backend/provider id — ``platform`` (the display server) and ``providers`` (the accessibility
        technology). For example, to pin the X11 display a runtime drives:

        | Library    PlatynUI.BareMetal    config={'platform': {'x11': {'display': ':1'}}}

        The ``platform`` bucket also accepts a reserved ``backend`` selector (``'x11'``, ``'wayland'``,
        ``'windows'`` …) that forces a backend instead of auto-detecting it from the environment, and
        the ``providers`` bucket carries per-provider settings — chiefly ``providers.atspi.bus_address``
        to bind to a chosen session's AT-SPI bus. One dict is portable across operating systems: the
        blocks of platforms and providers that do not run here are ignored, so you may carry every
        platform's block in the same dict. The backend and the providers that do run check their own
        block, though: a key they do not know and a value of the wrong type are reported as warnings,
        and the default applies — a misspelled ``dispaly`` would otherwise fall back to the
        environment without a word. A top-level key other than ``platform`` and ``providers``, such as
        a misspelled ``platfrom``, is reported the same way. An absent or empty ``config`` reproduces the default
        behaviour — the platform is auto-detected and the accessibility bus is discovered from the
        environment. ``config`` is fixed at construction time (a live connection cannot be re-pointed
        at another display), so there is no per-call override.

        The profile dictionaries are checked when they are applied: a value of the wrong type fails
        with an error that names the key and the type it needs, and a key that no setting reads is
        reported as a warning, so a typo does not go unnoticed.

        PlatynUI writes its own diagnostics into the log of the keyword during which they occur.
        By default only warnings and errors are written; warnings also appear on the console and among
        the run's errors, like any other warning. A warning always says what PlatynUI cannot do as
        asked, and a healthy run has none. ``native_log_level`` makes PlatynUI's diagnostics more
        detailed. It takes a single level, in any letter case: ``off``, ``error``, ``warn`` (or
        ``warning``), ``info``, ``debug`` or ``trace``; ``critical`` and ``fatal`` mean ``error``. From
        ``warn`` to ``trace``, a level makes only PlatynUI's own diagnostics more detailed, while the
        third-party components PlatynUI builds on stay at warnings; ``error`` and ``off`` apply to
        everything, third-party components included. Robot Framework's own log level
        (``--loglevel`` or ``Set Log Level``) must let the messages through as well, so seeing debug
        output takes both:

        | Library    PlatynUI.BareMetal    native_log_level=debug

        Independently of ``native_log_level``, at Robot Framework's ``DEBUG`` level every action
        keyword logs one line saying what it did: the element it acted on, the point it used and
        where that point came from, and the button, clicks or scroll ticks — for a keyboard keyword
        only the length of the input, never the text.

        The setting is shared by every library instance in the run: the most detailed level any
        instance currently in scope asks for applies. The environment variable ``PLATYNUI_LOG_LEVEL``
        takes the same single level and applies when no instance asks for one. ``RUST_LOG`` overrides
        both, as for the PlatynUI command-line tool: it is the one place for filter directives, such
        as ``platynui_runtime=trace,warn``, and the only way to make third-party components more
        detailed. A value PlatynUI cannot use is reported once as a warning and ignored.

        *Reporting a problem:* run the failing test with ``native_log_level=debug`` and
        ``--loglevel DEBUG``, and attach its ``output.xml``. It holds PlatynUI's diagnostics inside the
        keyword they belong to, next to each keyword's own line, and no text that a keyboard keyword
        typed beyond what Robot Framework itself records about the keyword's arguments. Use ``trace``
        only when asked for it: it names every key PlatynUI presses, those of a ``Secret`` included, so
        a trace log of a run that types secrets is not for sharing.

        ``use_mock`` exists only for PlatynUI's own development and test suites — it drives a built-in
        stand-in tree instead of the real desktop, selecting the in-memory mock backend regardless of
        ``config``. Leave it at its default; it is not meant for automating applications.
        """
        native_log_request = native_log_levels.request(native_log_level) if native_log_level is not None else None
        super().__init__([NativeLogScope(native_log_request)])
        self._screenshot_counter = 1
        self.use_mock = use_mock
        # Construction-time session binding (immutable); consumed once in _create_runtime().
        self._config = config
        self.auto_activate = auto_activate
        # Library-import defaults — the fallback when no scoped ${PLATYNUI_QUERY_SETTINGS} is set.
        self._default_query_settings = replace(QuerySettings(), **query_settings) if query_settings else QuerySettings()
        self._keyboard_profile = keyboard_profile
        self._pointer_settings = pointer_settings
        self._pointer_profile = pointer_profile
        self._descriptor_cache: dict[str, UiNodeDescriptor] = {}
        self._variable_suffix_cache: str | None = None

    def descriptor_from_query(self, query: str) -> UiNodeDescriptor:
        descriptor = self._descriptor_cache.get(query)
        if descriptor is not None:
            return descriptor

        descriptor = UiNodeDescriptor(None, query)
        self._descriptor_cache[query] = descriptor
        return descriptor

    # ---- Per-import identity ------------------------------------------------------------

    def _registered_name(self) -> str | None:
        """The name this instance is registered under in the current Robot Framework namespace.

        Reads ``_instance`` rather than the public ``instance`` property: that property *creates*
        the library instance when the slot is empty, so walking the namespace through it would
        instantiate every library the suite imported.
        """
        ctx = EXECUTION_CONTEXTS.current
        if ctx is None:
            return None
        # Robot Framework ships no type information, so every attribute read below is
        # untyped. Pin the namespace to `object` once: that stops the unknown type from
        # propagating into each getattr() call, and forces the narrowing to be explicit.
        namespace = cast(object, ctx.namespace)
        kw_store: object = getattr(namespace, '_kw_store', None)
        libraries = cast('dict[str, object] | None', getattr(kw_store, 'libraries', None))
        if not libraries:
            return None
        for name, lib in libraries.items():
            if getattr(lib, 'code', None) is type(self) and getattr(lib, '_instance', None) is self:
                return name
        return None

    def _variable_suffix(self) -> str:
        """This import's variable-name suffix; resolved once, it cannot change for an instance.

        Only a *successful* lookup is remembered. Falling back to the unsuffixed name when there is
        no namespace to resolve against is fine for that one call, but caching the miss would pin an
        aliased import to the default variable for the rest of its life — reintroducing the very
        leak this naming prevents, and silently.
        """
        if self._variable_suffix_cache is None:
            name = self._registered_name()
            if name is None:
                return ''
            self._variable_suffix_cache = _variable_suffix(name)
        return self._variable_suffix_cache

    def _root_variable_name(self) -> str:
        return f'${{{PLATYNUI_ROOT_DESCRIPTOR}{self._variable_suffix()}}}'

    def _query_settings_variable_name(self) -> str:
        return f'${{{PLATYNUI_QUERY_SETTINGS}{self._variable_suffix()}}}'

    def _scoped_value(self, store: Any, name: str) -> Any:
        """Read a scoped value from a variable store.

        ``store`` is a Robot Framework ``VariableStore`` — ``variables.current`` for a
        nearest-scope-wins read, or one specific scope's store. (The enclosing ``VariableScopes``
        object has no ``get``.)
        """
        return store.get(name, default=None)

    # ---- Robot Framework variable scopes ------------------------------------------------

    @staticmethod
    def _scope_store(variables: Any, scope: Scope) -> Any:
        """The variable store a value set at ``scope`` is read back from.

        Read directly rather than through ``BuiltIn()``, so a same-scope restore is exact and
        nothing is logged in the wrong step context. Falls back to the innermost store while
        Robot Framework has no suite scope yet (i.e. outside keyword execution).
        """
        suite_vars = getattr(variables, '_suite', None)
        store: Any
        if scope == 'GLOBAL':
            store = getattr(variables, '_global', None)
        elif scope in ('SUITE', 'SUITES'):
            store = suite_vars
        elif scope in ('TEST', 'TASK'):
            test_vars = getattr(variables, '_test', None)
            store = test_vars if test_vars is not None else suite_vars
        else:  # 'LOCAL'
            store = variables.current
        return store if store is not None else variables.current

    @staticmethod
    def _write_scoped(variables: Any, scope: Scope, name: str, value: Any) -> None:
        """Store ``value`` under ``name`` at ``scope``, mirroring Robot Framework's own mapping.

        Same table as the `VAR` syntax uses (`Var._get_scope`): ``TASK`` is ``TEST``, and
        ``SUITES`` is the suite scope with ``children=True``.
        """
        if scope == 'GLOBAL':
            variables.set_global(name, value)
        elif scope == 'SUITES':
            variables.set_suite(name, value, children=True)
        elif scope == 'SUITE':
            variables.set_suite(name, value)
        elif scope in ('TEST', 'TASK'):
            variables.set_test(name, value)
        else:  # 'LOCAL'
            variables.set_local(name, value)

    @staticmethod
    def _pinned_element(descriptor: UiNodeDescriptor) -> UiNode | None:
        """The first pinned element in this root chain, or ``None`` if it is pure selector data.

        The whole chain matters: a selector root may drill into a captured element, which binds the
        chain to that element's runtime just as the capture itself is.
        """
        current: UiNodeDescriptor | None = descriptor
        while current is not None:
            if isinstance(current.node, UiNode):
                return current.node
            current = current.parent
        return None

    def root_for(self, query: str | None) -> UiNode | None:
        """The root to evaluate ``query`` against, or ``None`` when no root is set.

        The lookup waits with the root's own settings, never with a keyword's ``query_overrides``.
        Its failure is the root's, whatever the keyword's ``ignore_exceptions`` says: a
        `RootNotFoundError` is raised again naming ``query`` as the one it kept from being evaluated.
        """
        try:
            return self.root
        except RootNotFoundError as exc:
            raise RootNotFoundError(exc.root_query, exc.timeout, query, last_error=exc.last_error) from exc

    def require_own_node(self, node: UiNode) -> None:
        """Reject an element produced by another import's runtime.

        Element handles are not interchangeable — each is bound to the provider connection that
        created it — and nothing about the element says so: ``runtime_id`` is provider-stable, so
        two imports driving the same session report the same value for the same element.
        """
        owner = node.owner_id
        if owner != self.runtime.instance_id:
            raise ForeignNodeError(
                f'Element {node.runtime_id!r} belongs to a different library instance '
                f'(runtime {owner}, this import drives runtime {self.runtime.instance_id}). '
                f'Resolve it through the import that produced it, or use a selector instead.'
            )

    def _create_runtime(self) -> Runtime:
        """Create and return the PlatynUI runtime instance.

        This method is called lazily when the `runtime` property is accessed for the first time.
        It allows for deferred initialization of the runtime, which can be beneficial for
        performance and resource management, especially if the library is imported but not
        immediately used.

        Returns:
            Runtime: An instance of the PlatynUI runtime, either a real one or a mock based on configuration.
        """
        # ``use_mock`` is sugar for the in-memory mock backend: it routes through the mock-only
        # provider+platform path, ignoring ``config`` (the mock has no real session to bind to).
        if self.use_mock:
            return Runtime.new_with_mock()

        # Real path: bind to the session named by ``config`` (None ⇒ default, environment-driven).
        return Runtime(self._config)

    @cached_property
    def runtime(self) -> Runtime:
        """Return the PlatynUI BareMetal runtime instance.

        The runtime bridges this Robot Framework library with the native PlatynUI engine,
        enabling XPath 2.0 queries and actions against the UI tree.
        """
        runtime = self._create_runtime()

        if self._keyboard_profile is not None:
            getattr(runtime, 'set_keyboard_profile')(self._keyboard_profile)
        if self._pointer_settings is not None:
            runtime.set_pointer_settings(self._pointer_settings)
        if self._pointer_profile is not None:
            runtime.set_pointer_profile(self._pointer_profile)
        return runtime

    @cached_property
    def _screenshot_path(self) -> Path:
        return Path(str(BuiltIn().get_variable_value('${OUTPUT DIR}', default='screenshots')))

    @property
    def root(self) -> UiNode | None:
        """Return the root UiNode of the current UI tree.

        This is the default context for queries when no root is specified.
        """
        ctx = EXECUTION_CONTEXTS.current
        if ctx is None:
            return None
        r = self._scoped_value(ctx.variables.current, self._root_variable_name())
        if isinstance(r, UiNodeDescriptor):
            return r.resolve(self, as_root=True)

        return None

    @property
    def query_settings(self) -> QuerySettings:
        """The effective query settings: the nearest Robot Framework scope's value, else the
        library-import default.

        `Set Query Settings` stores a full `QuerySettings` instance in ``${PLATYNUI_QUERY_SETTINGS}``
        at the chosen scope, so Robot Framework's own nearest-scope-wins resolution provides the
        precedence (LOCAL over TEST over SUITE/SUITES over GLOBAL) and clears each scope when it
        ends. This is the base the wait loop uses; a descriptor's per-call ``overrides`` are applied
        on top.
        """
        ctx = EXECUTION_CONTEXTS.current
        if ctx is not None:
            settings = self._scoped_value(ctx.variables.current, self._query_settings_variable_name())
            if isinstance(settings, QuerySettings):
                return settings
        return self._default_query_settings

    @keyword
    def set_root(self, descriptor: UiNodeDescriptor | None, scope: Scope = 'LOCAL') -> UiNodeDescriptor | None:
        """Set the default root that subsequent *relative* selectors resolve against.

        A *relative* selector (``.//``, ``./``, ``..``, ``.``) is resolved against the current root
        and drills *into* it; an *absolute* selector (``//``, ``/``) ignores it and starts at the
        desktop. Roots chain, so you can narrow step by step; ``Set Root    ${None}`` resets to the
        desktop. See `Scoping queries to a container` for the full picture, including scope.

        Args:
            descriptor: The new root — a selector string, an element (e.g. one returned by a
                query), or a root previously returned by this keyword (restored unchanged). Pass
                ``${None}`` to reset to the desktop. A selector is looked up again once the element
                it found is gone, so it survives the window closing and reopening; an element pins
                that one element and must come from this same library import — as must a restored
                root that pins one, which is rejected here rather than on the next lookup.
            scope: Lifetime of the root — the same names Robot Framework's `VAR` syntax uses:
                ``LOCAL`` (default, current test/keyword only), ``TEST`` (or ``TASK``: the whole
                test, including called keywords), ``SUITE`` (every test in the suite, not the
                suites below), ``SUITES`` (the suite *and* the suites below it) or ``GLOBAL``
                (everywhere). ``SUITES`` and ``GLOBAL`` reach suites that build their own runtime,
                so only a selector may be set there — an element cannot be re-found in another
                runtime and is rejected.

        Returns:
            The root set at the same ``scope`` before this call (``None`` if none). Pass it back at
            that scope to restore it.

        Examples:
            | `Set Root`        /app:Application[@Name="Editor"]    scope=SUITE    # whole suite runs in the Editor
            | `Set Root`        /app:Application[@Name="Editor"]    scope=SUITES    # …and every suite below
            | `Set Root`        .//Dialog[@Name="Save"]    # drill into the Save dialog
            | `Pointer Click`   .//Button[@Name="OK"]    # acts relative to the dialog
            | `Set Root`        ${None}    # reset to the desktop
        """
        variables = EXECUTION_CONTEXTS.current.variables  # pyright: ignore[reportOptionalMemberAccess]
        name = self._root_variable_name()
        scope_store = self._scope_store(variables, scope)

        # old_root is read from the requested scope (so a same-scope restore is exact); effective_root
        # is the currently visible root that relative drilling resolves against.
        old = scope_store.get(name, default=None)
        old_root: UiNodeDescriptor | None = old if isinstance(old, UiNodeDescriptor) else None
        current_root = self._scoped_value(variables.current, name)
        effective_root: UiNodeDescriptor | None = current_root if isinstance(current_root, UiNodeDescriptor) else None

        if descriptor is None:
            new_root: UiNodeDescriptor | None = None
        elif descriptor.is_root_binding:
            new_root = descriptor
        else:
            # A context-dependent selector drills into the effective root (captured as parent); an
            # independent one starts fresh.
            query = descriptor.query
            try:
                context_dependent = query is not None and self.runtime.is_context_dependent(query)
            except EvaluationError as e:
                raise InvalidSelectorError(f'Invalid selector for Set Root: {query!r} ({e})') from e
            parent = effective_root if context_dependent else None
            # A selector root re-resolves against its captured parent; only a capture carries a node.
            node = descriptor.node if descriptor.query is None else None
            new_root = UiNodeDescriptor(node, descriptor.query, parent=parent, is_root_binding=True)

        # Both checks below concern a root that pins an element — a handle into one runtime — and
        # both run on the chain, for every form the argument can take: a fresh capture, a restored
        # root binding, or a selector root drilling into either.
        pinned = self._pinned_element(new_root) if new_root is not None else None
        if pinned is not None:
            # Ours to begin with? Storing another import's element would fail on every read.
            self.require_own_node(pinned)
            # And the scopes below hand the root to suites that build their own instance — and with
            # it their own runtime. Refuse where the choice is made, rather than leaving a root that
            # fails on read in suites that never set it.
            if scope in _CROSS_SUITE_SCOPES:
                raise UnsharableRootError(
                    f'Cannot set a root that pins an element at scope={scope}: the element belongs '
                    f'to runtime {pinned.owner_id}, while every suite below builds its own runtime '
                    f'and cannot find it again. Pass a selector instead, which each suite '
                    f're-resolves for itself.'
                )

        self._write_scoped(variables, scope, name, new_root)

        return old_root

    @keyword
    def set_query_settings(
        self,
        overrides: QuerySettingsDict | QuerySettings | None = None,
        scope: Scope = 'LOCAL',
    ) -> QuerySettings | None:
        """Set the query wait/retry settings for the given Robot Framework scope.

        These settings govern how the action and read keywords *wait* for their target (see
        `Waiting for elements`): ``timeout`` (how long to keep retrying), ``retry_interval`` (the
        pause between attempts) and ``ignore_exceptions`` (keep retrying when an attempt raises).
        Name only the fields you want to change — they are applied over the settings already
        in effect at that scope, so the rest are inherited. The result lives as long as its variable
        ``scope``, exactly like `Set Root`: every scope but ``GLOBAL`` clears itself when it ends, so
        there is no teardown to remember.

        Like a root, scopes nest: a value set at ``LOCAL`` shadows one at ``TEST`` shadows one at
        ``SUITE``/``SUITES`` shadows one at ``GLOBAL`` shadows the library-import defaults. Settings
        set this way apply to *every* lookup, including the re-resolution of a `Set Root` root; a
        per-keyword ``query_overrides`` only tunes that one keyword's own target.

        Args:
            overrides: The fields to change, as a dict (e.g. ``{'timeout': 60}``), or a value returned
                by this keyword to restore it exactly. Pass ``${None}`` to drop this scope's settings
                and fall back to the enclosing scope (the analog of ``Set Root    ${None}``).
            scope: Lifetime of the settings — the same names as `Set Root` and Robot Framework's
                `VAR` syntax: ``LOCAL`` (default), ``TEST``/``TASK``, ``SUITE``, ``SUITES`` (the
                suite and the suites below it) or ``GLOBAL``. Settings are plain data, so every
                scope is available here.

        Returns:
            QuerySettings | None: The settings set at the same ``scope`` before this call (``None`` if
            none). Pass it back at that scope to restore it.

        Examples:
            | `Set Query Settings`    {'timeout': 60}    scope=SUITE    # whole suite waits up to 60 s
            | ${prev}=    `Set Query Settings`    {'timeout': 5}    # be impatient for a moment
            | `Set Query Settings`    ${prev}    # restore exactly
            | `Set Query Settings`    ${None}    # drop this scope's settings
        """
        variables = EXECUTION_CONTEXTS.current.variables  # pyright: ignore[reportOptionalMemberAccess]
        name = self._query_settings_variable_name()
        scope_store = self._scope_store(variables, scope)

        old = scope_store.get(name, default=None)
        old = old if isinstance(old, QuerySettings) else None

        new: QuerySettings | None
        if overrides is None:
            new = None  # reset this scope -> fall back to the enclosing scope / library defaults
        elif isinstance(overrides, QuerySettings):
            new = overrides  # restore a value previously returned by this keyword
        else:
            # Merge the partial onto the base visible *from the target scope*, never the globally
            # nearest one: setting a field at a wider scope must not inherit a narrower active scope's
            # siblings. For LOCAL that base is the full nearest-wins chain; for TEST/SUITE it is the
            # value already at that scope (RF copies the suite scope into the test scope, so a TEST
            # base transparently picks up an enclosing SUITE value), else the import default.
            if scope == 'LOCAL':
                base = self.query_settings
            else:
                base = old if old is not None else self._default_query_settings
            new = replace(base, **overrides)  # partial dict -> full instance

        # Settings are pure data — every instance can apply them, so no scope is off limits here.
        self._write_scoped(variables, scope, name, new)

        return old

    @keyword
    def query(
        self,
        expression: str,
        root: UiNode | None = None,
        only_first: bool = False,
    ) -> Any:
        """Evaluate an XPath 2.0 expression against the live UI tree and return what it selects.

        Returns a list — one entry per match, empty when nothing matches. Pass
        ``only_first=${True}`` for just the first match, which is ``${None}`` when there is none.
        What each entry is — an element, an attribute, or a computed value — is explained in
        `What a query gives you`; how to write the expression is explained in `Finding elements`.

        Unlike the action keywords, `Query` does not wait: it reports the tree as it is at that
        moment and returns immediately, even when nothing matches. Without ``root``, a relative
        expression is evaluated inside the `Set Root` root and an absolute one (``count(//Button)``)
        without it. Pass ``root`` to scope it to a container (see `Scoping queries to a container`).

        | @{buttons}=    `Query`    //Button
        | ${ok}=         `Query`    //Button[@Name="OK"]    only_first=${True}
        | ${count}=      `Query`    count(//Button)    only_first=${True}
        """

        if root is None:
            # A relative expression evaluates against the Set Root root, and an absolute one does
            # without it, as in every keyword (see `UiNodeDescriptor.needs_root`).
            root = self.descriptor_from_query(expression).context_node(self)
        else:
            self.require_own_node(root)

        self.runtime.clear_cache()
        return self.runtime.evaluate_single(expression, root) if only_first else self.runtime.evaluate(expression, root)

    @keyword
    def wait_until_exists(
        self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None
    ) -> UiNode:
        """Wait until a selector resolves to an element, then return that element.

        This is the explicit form of the wait every action keyword already performs (see
        `Waiting for elements`): it re-evaluates the selector against the live tree every
        ``retry_interval`` and returns the element the moment it appears, or fails once
        ``timeout`` elapses. Reach for it as a synchronization point — wait for a window or
        dialog to open before acting, or capture an element for reuse — where `Query` would
        not wait and an action keyword would also act.

        The keyword is element-only: a selector that resolves to a value or an attribute
        (``count(...)``, ``.../@Name``) fails rather than waiting. A captured element passed
        instead of a selector is simply validated as still present. Per-call waiting is tuned
        with ``query_overrides`` (see `Tuning the wait`). When ``timeout`` elapses, it fails with
        ``ElementNotFoundError``.

        Args:
            descriptor: The element to wait for — a selector or an element from `Query`.
            query_overrides: Per-call query settings, e.g. ``{'timeout': 10}``.

        Returns:
            UiNode: The resolved element, once it appears.

        Examples:
            | ${dialog}=    `Wait Until Exists`    Window[@Name="Save As"]
            | `Wait Until Exists`    //control:ProgressBar[@Name="Importing"]    query_overrides={'timeout': 60}
        """
        return descriptor.resolve(self, query_overrides)

    @keyword
    def wait_until_gone(
        self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None
    ) -> None:
        """Wait until an element is gone — a selector matches nothing, or a captured element is no longer valid.

        The counterpart to `Wait Until Exists`: it polls until the target disappears and then
        returns, or raises ``ElementStillPresentError`` once ``timeout`` elapses with the target
        still there — or could not be confirmed gone, when its last attempt raised an error that
        ``ignore_exceptions`` swallowed. Pass a *selector* to wait until it matches nothing — the
        live tree is re-evaluated on every attempt — or a *captured element* from `Query` to wait
        until it becomes invalid.

        The difference matters when something equivalent takes the target's place: a selector then
        matches the replacement and keeps waiting, while a captured element reports itself gone
        because the element *it* named is no longer there. Pick the one that expresses what you
        mean.

        Whether a captured element ever reports itself gone depends on the application and the
        platform noticing that it went away. For a *value* condition — a count dropping to zero,
        say — use `Wait Until Query`; a value-producing selector (``count(...)``) is rejected here
        rather than silently waiting out the timeout. A `Set Root` root that cannot be found fails the
        keyword with the root's own error, so to wait until the root's own container closes, pass
        that container as an absolute selector or as an element from `Query`. Per-call waiting is
        tuned with ``query_overrides``.

        Args:
            descriptor: The target whose disappearance to wait for — a selector or an element
                from `Query`. An element must come from this same library import; one from
                another import is rejected rather than reported gone.
            query_overrides: Per-call query settings, e.g. ``{'timeout': 10}``.

        Examples:
            | `Wait Until Gone`    Window[@Name="Please wait"]
            | ${spinner}=    `Query`    //control:ProgressBar[@Name="Loading"]    only_first=${True}
            | `Wait Until Gone`    ${spinner}
            | `Wait Until Gone`    Window[@Name="Save As"]    query_overrides={'timeout': 15}
        """
        settings = replace(self.query_settings, **query_overrides) if query_overrides else self.query_settings
        query = descriptor.query
        if query is None:
            captured = descriptor.node
            if not isinstance(captured, UiNode):
                raise NoQueryError('This element reference has no selector to look the element up with.')
            # A capture belongs to the runtime that produced it; one from another import can
            # neither be polled here nor be honestly called gone.
            self.require_own_node(captured)

            def still_valid(context: UiNode | None, seen: _Attempt) -> _NotYet | None:
                # A captured element is gone once the element it names is no longer valid.
                captured.invalidate()
                return _NOT_YET if captured.is_valid() else None

            _poll(
                self,
                settings,
                lambda: None,
                still_valid,
                lambda seen, last_error: _gone_wait_error(
                    f'Captured element {_element_text(captured)}', 'was still valid', settings.timeout, last_error
                ),
                discard_first=True,
            )
            return

        def still_present(context: UiNode | None, seen: _Attempt) -> _NotYet | None:
            # A selector is re-evaluated every attempt — it never carries a resolved element
            # between calls, so there is nothing stale to distrust.
            result = self.runtime.evaluate_single(query, context)
            if result is not None and not isinstance(result, UiNode):
                raise ResultTypeError(
                    f'Wait Until Gone expects an element selector or a captured element; query '
                    f'{query!r} returned a value. Use Wait Until Query for value conditions.'
                )
            return _NOT_YET if result is not None else None

        _poll(
            self,
            settings,
            lambda: descriptor.context_node(self),
            still_present,
            lambda seen, last_error: _gone_wait_error(
                f'Element matching query {query!r}', 'was still present', settings.timeout, last_error
            ),
            discard_first=True,
        )

    @keyword
    def wait_until_query(
        self,
        expression: str,
        assertion_operator: AssertionOperator | None = None,
        assertion_expected: Any = None,
        assertion_message: str | None = None,
        *,
        root: UiNode | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> Any:
        r"""Wait until an XPath result satisfies an assertion (default: until it is truthy).

        The waiting counterpart to `Query`: instead of a one-shot snapshot, it re-evaluates the
        expression against the live tree every ``retry_interval`` until its result satisfies the
        condition, then returns that result — or fails once ``timeout`` elapses. Use it to wait
        for a computed condition: a row count to settle, a value to reach a target, an attribute
        to flip.

        It takes the same assertion arguments as `Get Attribute Value` — an operator and an expected
        value (``==``, ``!=``, ``contains``, ``starts``, ``ends``, ``matches``, ``>``, ``<`` …;
        see [https://github.com/MarketSquare/AssertionEngine|AssertionEngine]). With no operator
        it waits until the result is *truthy* — a non-zero number, a non-empty string, a true
        boolean, a present element. Unlike `Get Attribute Value`, it works on the raw XPath result:
        the condition checks the value of an attribute step (``.../@X``), the number of
        ``count(...)`` and the element of ``//X``, and a missing attribute is an empty result here,
        not an error.

        The ``then`` operator is not supported (it transforms rather than asserts and cannot
        express a wait) — use ``validate`` for a boolean expression. A ``validate`` expression that
        raises ends the wait at once, so write it to cope with every result it may get, ``None``
        included while nothing matches: ``value is not None and 0 < value < 10``. Per-call waiting
        is tuned with ``query_overrides``.

        A relative expression is evaluated inside the `Set Root` root, also when its path is a
        function's argument (``count(.//Button)``); an absolute one (``count(//Button)``) does not
        need the root. When ``timeout`` elapses, it fails with ``ResultTypeError`` without an
        operator, and with ``AssertionError`` or ``TypeError`` with one. The message says what the
        last evaluation gave, such as ``was 0 and did not become truthy``, or which error the last
        attempt raised.

        Args:
            expression: The XPath 2.0 expression to evaluate.
            assertion_operator: Optional AssertionEngine operator; without one the keyword waits
                for a truthy result.
            assertion_expected: The expected value the operator compares against.
            assertion_message: Optional custom failure message.
            root: Optional element to evaluate against, from this same library import; the keyword
                fails at once when it no longer exists. Without it, a relative expression is
                evaluated against the current root.
            query_overrides: Per-call query settings, e.g. ``{'timeout': 10}``.

        Returns:
            The satisfying result — the raw result without an operator (a value, an attribute or
            an element), or the value returned by the assertion with one.

        Examples:
            | ${count}=    `Wait Until Query`    count(//control:ListItem)    >    ${0}
            | `Wait Until Query`    Window[@Name="Editor"]//Button[@Name="Save"]/@IsEnabled    ==    ${True}
            | `Wait Until Query`    string-join(//control:ListItem/@Name, ", ")    contains    Welcome
            | ${n}=    `Wait Until Query`    count(//control:Window[@Name="Dialog"])    # wait until truthy
        """
        # ``then`` transforms rather than asserts, so it never reports a mismatch and cannot wait.
        if assertion_operator is not None and assertion_operator is AssertionOperator['then']:
            raise ResultTypeError(
                "Wait Until Query cannot wait on the 'then' operator (it transforms rather than asserts). "
                "Use 'validate' for a boolean wait condition, or a comparison operator."
            )

        settings = replace(self.query_settings, **query_overrides) if query_overrides else self.query_settings
        if root is not None:
            # An explicit root is a captured element, so it has to come from this import.
            self.require_own_node(root)

        descriptor = self.descriptor_from_query(expression)

        def context() -> UiNode | None:
            # Without an explicit root, a relative expression evaluates against the Set Root root and
            # an absolute one does without it; `UiNodeDescriptor.needs_root` also finds a relative path
            # inside a function's arguments, as in ``count(.//x)``. An explicit root is checked on every
            # attempt instead: once it is gone, nothing can look it up again.
            if root is None:
                return descriptor.context_node(self)
            if not root.is_valid():
                raise _pinned_element_gone(root)
            return root

        def attempt(context: UiNode | None, seen: _Attempt) -> Any:
            seen.result = self.runtime.evaluate_single(expression, context)
            if assertion_operator is None:
                # An element is truthy while it is valid, an attribute by its value.
                return seen.result if seen.result else _NOT_YET
            try:
                return verify_assertion(
                    _assertion_value(seen.result), assertion_operator, assertion_expected, assertion_message or ''
                )
            except (AssertionError, TypeError) as mismatch:
                # A mismatch, or a value the operator cannot compare yet: keep polling.
                seen.mismatch = mismatch
                return _NOT_YET

        def failure(seen: _Attempt, last_error: Exception | None) -> Exception:
            within = f'within timeout of {settings.timeout} seconds'
            if seen.result is _UNSEEN:
                # The evaluation raised, so there is no result to name.
                if assertion_operator is None:
                    message = f'Query {expression!r} did not become truthy {within}.'
                    return ResultTypeError(_with_last_error(message, last_error))
                message = f'Query {expression!r} did not satisfy the assertion {within}.'
                return AssertionError(_with_last_error(message, last_error))
            if last_error is not None:
                # The expression was evaluated, and only the check raised.
                message = f'Query {expression!r} {_result_text(seen.result)} and could not be checked {within}.'
                return AssertionError(_with_last_error(message, last_error))
            if assertion_operator is None:
                message = f'Query {expression!r} {_result_text(seen.result)} and did not become truthy {within}.'
                return ResultTypeError(message)
            if isinstance(seen.mismatch, TypeError):
                return TypeError(f'Query {expression!r}: {seen.mismatch} ({within})')
            return AssertionError(f'{seen.mismatch} ({within})')

        return _poll(self, settings, context, attempt, failure, discard_first=True)

    @keyword
    def wait_until_attribute_value(
        self,
        descriptor: UiNodeDescriptor,
        attribute_name: str,
        assertion_operator: AssertionOperator | None = None,
        assertion_expected: Any = None,
        assertion_message: str | None = None,
        *,
        query_overrides: QuerySettingsDict | None = None,
    ) -> Any:
        """Wait until an attribute of an element has the value you expect, then return that value.

        The waiting counterpart to `Get Attribute Value`: it reads the attribute every ``retry_interval``
        until its value satisfies the condition, and returns the value it had at that moment — or
        fails once ``timeout`` elapses. Reach for it after an action whose effect lands a moment
        later: a window that finishes maximizing, a label that shows a new count, a button that
        becomes enabled once a form is complete. `Get Attribute Value` reads and checks a value once, which
        suits a value that has already settled.

        Give the element and the attribute as for `Get Attribute Value`: a selector or an element from
        `Query`, and the attribute name bare — ``Name``, ``IsEnabled`` — or with its ``app:`` or
        ``native:`` prefix (see `Process attributes`). The condition takes the same assertion operators
        as `Get Attribute Value` and `Wait Until Query` (``==``, ``!=``, ``contains``, ``matches``, ``>``,
        ``validate`` …; see [https://github.com/MarketSquare/AssertionEngine|AssertionEngine]). With no
        operator the keyword waits until the value is truthy — a true boolean, a non-zero number, a
        non-empty string. The ``then`` operator is not supported, since it transforms the value instead
        of checking it; use ``validate`` for a condition written as an expression. A ``validate``
        expression that raises ends the wait at once, so write it to cope with every value the
        attribute may have, as ``value.isdigit() and int(value) > 3`` does for a text that is not
        always a number.

        A selector is looked up again on every attempt, so the keyword also waits for the element to
        appear and for an attribute the element does not report yet. An element from `Query` stays
        that element: it is read afresh on every attempt, and the keyword fails at once when the
        element is gone, because it can then never reach the value. When ``timeout`` elapses, the
        error says what the last attempt found — no element, no such attribute, or the value and why
        it did not satisfy the condition. Per-call waiting is tuned with ``query_overrides`` (see
        `Tuning the wait`).

        The value comes back typed, as from `Get Attribute Value`: ``IsEnabled`` as a boolean, ``Bounds`` as
        a ``Rect``. It is always the attribute's value — with ``matches`` too, which elsewhere can hand
        back the groups the pattern captured.

        Args:
            descriptor: The element to read — a selector or an element from `Query`.
            attribute_name: The attribute to wait on, written bare (or with an ``app:`` or ``native:`` prefix).
            assertion_operator: Optional AssertionEngine operator; without one the keyword waits
                for a truthy value.
            assertion_expected: The expected value the operator compares against.
            assertion_message: Optional custom failure message.
            query_overrides: Per-call query settings, e.g. ``{'timeout': 10}``.

        Returns:
            The attribute's value in the attempt that satisfied the condition.

        Examples:
            | `Maximize Window`    Window[@Name="Editor"]
            | `Wait Until Attribute Value`    Window[@Name="Editor"]    IsMaximized    ==    ${True}
            | `Wait Until Attribute Value`    Window[@Name="Import"]//Button[@Id="next"]    IsEnabled    # until truthy
            | ${label}=    `Query`    Window[@Name="Import"]//*[@Id="status"]    only_first=${True}
            | ${status}=    `Wait Until Attribute Value`    ${label}    Name    starts    Imported
            | `Wait Until Attribute Value`    ${label}    Name    ==    Done    query_overrides={'timeout': 60}
        """
        # ``then`` transforms rather than asserts, so it never reports a mismatch and cannot wait.
        if assertion_operator is not None and assertion_operator is AssertionOperator['then']:
            raise ResultTypeError(
                "Wait Until Attribute Value cannot wait on the 'then' operator (it transforms rather than "
                "asserts). Use 'validate' for a boolean wait condition, or a comparison operator."
            )
        namespace, name = _split_attribute_name(attribute_name)

        settings = replace(self.query_settings, **query_overrides) if query_overrides else self.query_settings
        query = descriptor.query
        captured: UiNode | None = None
        if query is None:
            if not isinstance(descriptor.node, UiNode):
                raise NoQueryError('This element reference has no selector to look the element up with.')
            # A capture belongs to the runtime that produced it; one from another import cannot be
            # read here.
            captured = descriptor.node
            self.require_own_node(captured)

        def attempt(context: UiNode | None, seen: _Attempt) -> Any:
            node: UiNode | None = None
            if query is not None:
                # A selector is evaluated afresh on every attempt and without an inner wait: the
                # element appearing is part of what this keyword waits for, within one deadline.
                result = self.runtime.evaluate_single(query, context)
                if result is not None and not isinstance(result, UiNode):
                    raise ResultTypeError(
                        f'Wait Until Attribute Value expects an element selector or a captured element; '
                        f'query {query!r} returned a value. Use Wait Until Query for value conditions.'
                    )
                node = result
            elif captured is not None:
                # A capture stays the element it names: refresh it, and stop once it is gone.
                captured.invalidate()
                if not captured.is_valid():
                    raise _pinned_element_gone(captured)
                node = captured
            seen.result = node
            if node is None:
                return _NOT_YET
            try:
                value = node.attribute(name, namespace)
            except AttributeNotFoundError:
                return _NOT_YET  # the attribute has not appeared yet
            seen.value = value
            if assertion_operator is None:
                return value if value else _NOT_YET
            try:
                verify_assertion(value, assertion_operator, assertion_expected, assertion_message or '')
            except (AssertionError, TypeError) as mismatch:
                # A mismatch, or a value the operator cannot compare yet: keep polling.
                seen.mismatch = mismatch
                return _NOT_YET
            # The value itself, not verify_assertion's result: for ``matches`` that would be the
            # captured groups.
            return value

        return _poll(
            self,
            settings,
            lambda: descriptor.context_node(self),
            attempt,
            lambda seen, last_error: _attribute_wait_error(
                seen, last_error, query, attribute_name, bool(assertion_message), settings.timeout
            ),
            discard_first=True,
        )

    # Internal helpers
    def _maybe_bring_to_front(
        self,
        node: UiNode | None,
        activate: bool | None,
        description: str | None = None,
    ) -> None:
        """Bring the target element's window to the foreground if activation is enabled.

        A failure is recorded at DEBUG and the action proceeds: activation is best effort, and
        normal for elements without a window, such as the desktop.

        Args:
            node: Optional resolved element. If None, no action is taken.
            activate: Override for auto_activate. If None, the library-level
                ``auto_activate`` setting is used.
            description: The element's description, when the keyword already built it.
        """
        if node is None:
            return
        should_activate = activate if activate is not None else self.auto_activate
        if should_activate:
            try:
                self.runtime.bring_to_front(node)
            except BareMetalError:
                raise  # Critical error from the library/runtime; propagate it
            except (KeyboardInterrupt, SystemExit):
                raise  # Don't interfere with user-initiated interrupts
            except Exception as exc:  # noqa: BLE001 (best-effort; don't block the action)
                if _LOG.isEnabledFor(logging.DEBUG):
                    _LOG.debug(
                        'could not bring %s to the front; the action proceeds without it (%s)',
                        description if description is not None else _describe(node),
                        exc,
                    )

    def _resolve_screen_point(
        self,
        target_node: UiNode | None,
        x: float | None,
        y: float | None,
    ) -> tuple[Point | None, str]:
        """Resolve absolute screen coordinates from an optional element and x/y values.

        Behavior:
        - If only one of x or y is provided, raises ValueError.
        - If an element is provided and x/y are None: uses ActivationPoint when available,
          otherwise the center of Bounds.
        - If an element is provided and x/y are given: treats (x, y) as offsets relative
          to the element's top-left Bounds origin.
        - If no element is provided and x/y are given: treats (x, y) as absolute screen
          coordinates.
        - If neither element nor x/y are provided: returns None. Callers decide whether a
          missing point is an error (pointer_move_to raises) or means "current pointer
          position" (pointer_click/press/release pass None through to the runtime).

        Returns:
        - The absolute screen coordinates, or None when no point can be resolved, and where
          they came from, for the keyword's action line.
        """
        if (x is not None) != (y is not None):
            raise ValueError('Both x and y coordinates must be provided together')

        source = _FROM_ABSOLUTE if x is not None else _AT_POINTER
        if target_node is not None:
            # No coordinates provided: auto-resolve from node
            if x is None and y is None:
                try:
                    activation_point = target_node.attribute('ActivationPoint')
                except AttributeNotFoundError:
                    activation_point = None

                if isinstance(activation_point, Point):
                    x = activation_point.x
                    y = activation_point.y
                    source = _FROM_ACTIVATION_POINT
                else:
                    # No ActivationPoint (e.g. containers/aggregates like Desktop): the center
                    # of the element's visible part, or of its bounds when it reports none.
                    visible = _visible_bounds(target_node)
                    if visible is not None and not visible.is_empty():
                        center = visible.center()
                        source = _FROM_VISIBLE_CENTER
                    else:
                        try:
                            bounds = target_node.attribute('Bounds')
                        except AttributeNotFoundError:
                            bounds = None
                        if not isinstance(bounds, Rect):
                            raise TypeError('Node has neither an ActivationPoint nor Bounds to target')
                        center = bounds.center()
                        source = _FROM_BOUNDS_CENTER
                    x = center.x
                    y = center.y

            # Relative coordinates provided: offset from node bounds
            elif x is not None and y is not None:
                try:
                    bounds = target_node.attribute('Bounds')
                except AttributeNotFoundError:
                    bounds = None
                if not isinstance(bounds, Rect):
                    raise ValueError('Node has no bounds to calculate relative coordinates')

                x = bounds.x + x
                y = bounds.y + y
                source = _FROM_OFFSET

        # At this point, x and y must be resolved
        if x is None or y is None:
            return None, _AT_POINTER

        point = Point(x, y)
        if target_node is not None:
            _ensure_in_visible_part(target_node, point)
        return point, source

    @keyword
    def pointer_click(
        self,
        descriptor: UiNodeDescriptor | None = None,
        *,
        button: PointerButtonLike = PointerButton.LEFT,
        x: float | None = None,
        y: float | None = None,
        overrides: PointerOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Click on an element, or at screen coordinates.

        The pointer keywords work out where to act from the element and the optional ``x``/``y``:
        with an element and no ``x``/``y`` the click lands on the element itself (its activation
        point, or the center of its visible part if it has none); with ``x``/``y`` as well, they are
        an offset from the element's top-left corner; with ``x``/``y`` and no element they are
        absolute screen coordinates; with neither, the click happens at the current pointer position.
        The other pointer keywords target the same way.

        A point worked out from an element must lie in the part of the element that can be seen
        (``@VisibleBounds``). An offset into a part that is scrolled or clipped away, or an element
        of which nothing can be seen, makes the keyword fail before the pointer moves, instead of
        acting on whatever lies at that point. Content that the application draws past the edge of
        its container counts as clipped away too, although it can be seen
        (see `Elements and attributes`). To act on such a point deliberately, give absolute screen
        coordinates without an element.

        Args:
            descriptor: Optional element to click — a selector or an element from `Query`.
            button: Mouse button to use (default LEFT).
            x: X coordinate — absolute without an element, otherwise an offset from it.
            y: Y coordinate — absolute without an element, otherwise an offset from it.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Pointer Click`    Window[@Name="Settings"]//Button[@Name="OK"]
            | `Pointer Click`    x=${100}    y=${200}
            | `Pointer Click`    Window[@Name="Settings"]//Button[@Name="OK"]    activate=${False}
        """
        node = descriptor.resolve(self, query_overrides) if descriptor is not None else None
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        point, source = self._resolve_screen_point(node, x, y)
        self.runtime.pointer_click(point, button, overrides)
        _log_action('clicked', _pointer_target(description, point, source), f'button {_button_name(button)}, 1 click')

    @keyword
    def pointer_multi_click(
        self,
        descriptor: UiNodeDescriptor | None = None,
        *,
        clicks: int = 2,
        button: PointerButtonLike = PointerButton.LEFT,
        x: float | None = None,
        y: float | None = None,
        overrides: PointerOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Click several times in quick succession — a double-click by default.

        Args:
            descriptor: Optional element to target — a selector or an element from `Query`. See
                `Pointer Click` for how a target and ``x``/``y`` are resolved.
            clicks: Number of clicks (default 2, a double-click).
            button: Mouse button to use (default LEFT).
            x: X coordinate — absolute without an element, otherwise an offset from it.
            y: Y coordinate — absolute without an element, otherwise an offset from it.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Pointer Multi Click`    Window[@Name="Files"]//item:ListItem[@Name="Open"]
            | `Pointer Multi Click`    x=${100}    y=${200}
            | `Pointer Multi Click`    Window[@Name="Files"]//Text[@Name="File"]    clicks=${3}
        """
        node = descriptor.resolve(self, query_overrides) if descriptor is not None else None
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        point, source = self._resolve_screen_point(node, x, y)
        self.runtime.pointer_multi_click(point, clicks, button, overrides)
        _log_action(
            'clicked',
            _pointer_target(description, point, source),
            f'button {_button_name(button)}, {_plural(clicks, "click")}',
        )

    @keyword
    def pointer_press(
        self,
        descriptor: UiNodeDescriptor | None = None,
        *,
        button: PointerButtonLike = PointerButton.LEFT,
        x: float | None = None,
        y: float | None = None,
        overrides: PointerOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Press a mouse button and hold it down — pair with `Pointer Release` to drag.

        Args:
            descriptor: Optional element to target — a selector or an element from `Query`. See
                `Pointer Click` for how a target and ``x``/``y`` are resolved.
            button: Mouse button to use (default LEFT).
            x: X coordinate — absolute without an element, otherwise an offset from it.
            y: Y coordinate — absolute without an element, otherwise an offset from it.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Pointer Press`    Window[@Name="Mixer"]//Slider    x=${10}    y=${5}
        """
        node = descriptor.resolve(self, query_overrides) if descriptor is not None else None
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        point, source = self._resolve_screen_point(node, x, y)
        self.runtime.pointer_press(point, button, overrides)
        _log_action('pressed', _pointer_target(description, point, source), f'button {_button_name(button)}')

    @keyword
    def pointer_release(
        self,
        descriptor: UiNodeDescriptor | None = None,
        *,
        button: PointerButtonLike = PointerButton.LEFT,
        x: float | None = None,
        y: float | None = None,
        overrides: PointerOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Release a mouse button — completes a press, for example to end a drag.

        With a target the pointer is moved there first, then the button is released; without one
        the button is released at the current pointer position.

        Args:
            descriptor: Optional element to target — a selector or an element from `Query`. See
                `Pointer Click` for how a target and ``x``/``y`` are resolved.
            button: Mouse button to release (default LEFT).
            x: X coordinate — absolute without an element, otherwise an offset from it.
            y: Y coordinate — absolute without an element, otherwise an offset from it.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Pointer Release`
            | `Pointer Release`    Window[@Name="Editor"]//Canvas    x=${50}    y=${50}
        """
        node = descriptor.resolve(self, query_overrides) if descriptor is not None else None
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        point, source = self._resolve_screen_point(node, x, y)
        self.runtime.pointer_release(point, button, overrides)
        _log_action('released', _pointer_target(description, point, source), f'button {_button_name(button)}')

    @keyword
    def pointer_move_to(
        self,
        descriptor: UiNodeDescriptor | None = None,
        *,
        x: float | None = None,
        y: float | None = None,
        overrides: PointerOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Move the pointer onto an element, or to screen coordinates, without clicking.

        Args:
            descriptor: Optional element to target — a selector or an element from `Query`. See
                `Pointer Click` for how a target and ``x``/``y`` are resolved.
            x: X coordinate — absolute without an element, otherwise an offset from it.
            y: Y coordinate — absolute without an element, otherwise an offset from it.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Pointer Move To`    x=${400}    y=${300}
            | `Pointer Move To`    Window[@Name="Settings"]//Button[@Name="OK"]
        """
        node = descriptor.resolve(self, query_overrides) if descriptor is not None else None
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        point, source = self._resolve_screen_point(node, x, y)
        if point is None:
            raise ValueError('Coordinates x and y must be specified either directly or via node')

        self.runtime.pointer_move_to(point, overrides)
        _log_action('moved the pointer to', _pointer_target(description, point, source))

    @keyword
    def pointer_scroll(
        self,
        descriptor: UiNodeDescriptor | None = None,
        *,
        direction: ScrollDirection = 'DOWN',
        ticks: int = 1,
        x: float | None = None,
        y: float | None = None,
        overrides: PointerOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Turn the mouse wheel over an element, at coordinates, or where the pointer is.

        Scrolling is expressed as a ``direction`` and a number of wheel ``ticks`` — you never deal
        with signed deltas. With a target the pointer is moved over it first, so the wheel acts on the
        widget under the cursor (the same targeting as `Pointer Click`); pass ``${None}`` with no
        ``x``/``y`` to scroll wherever the pointer currently is.

        One ``tick`` is one mouse-wheel notch (120 units, the cross-platform wheel step). The keyword
        owns the sign and axis, so the requested direction is the one you see: ``DOWN``/``UP`` scroll
        vertically, ``RIGHT``/``LEFT`` horizontally.

        Args:
            descriptor: Optional element to scroll over — a selector or an element from `Query`. See
                `Pointer Click` for how a target and ``x``/``y`` are resolved. Pass ``${None}`` to
                scroll at the current pointer position.
            direction: ``UP``, ``DOWN``, ``LEFT`` or ``RIGHT`` (default ``DOWN``).
            ticks: Number of mouse-wheel notches to turn (default 1).
            x: X coordinate — absolute without an element, otherwise an offset from it.
            y: Y coordinate — absolute without an element, otherwise an offset from it.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Pointer Scroll`    //control:List[@Name="Inbox"]    # one notch down over the list
            | `Pointer Scroll`    //control:List[@Name="Inbox"]    direction=DOWN    ticks=${3}
            | `Pointer Scroll`    ${None}    direction=RIGHT    ticks=${2}    # at the current position
            | `Pointer Scroll`    x=${400}    y=${300}    direction=UP
        """
        node = descriptor.resolve(self, query_overrides) if descriptor is not None else None
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        point, source = self._resolve_screen_point(node, x, y)
        if point is not None:
            self.runtime.pointer_move_to(point, overrides)
        self.runtime.pointer_scroll(_scroll_delta(direction, ticks), overrides)
        _log_action('scrolled', _pointer_target(description, point, source), f'{direction}, {_plural(ticks, "tick")}')

    @keyword
    @assertable
    def get_pointer_position(self) -> Any:
        """Get the current pointer position on the screen.

        Returns:
            Point: The current screen coordinates of the pointer.

        This keyword is assertable: pass ``assertion_operator`` (and ``assertion_expected``)
        to verify the position.
        """
        return self.runtime.pointer_position()

    @keyword
    def get_element_at_point(self, x: float, y: float) -> Any:
        """Get the element that is under a point on the screen.

        Returns the element under the given screen coordinates — the widget itself, not a
        surrounding container — or ``${None}`` when nothing is there. The keyword does not
        wait.

        Args:
            x: Screen X coordinate.
            y: Screen Y coordinate.

        Returns:
            UiNode: The element at the point, or ``${None}`` if there is none.

        Examples:
            | ${el}=     `Get Element At Point`    ${400}    ${300}
            | ${pos}=    `Get Pointer Position`
            | ${el}=     `Get Element At Point`    ${pos.x}    ${pos.y}
        """
        return self.runtime.element_at_point(float(x), float(y))

    @keyword
    def focus(
        self,
        descriptor: UiNodeDescriptor,
        *,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Set keyboard focus to an element, bringing its window to the front first.

        Waits for its target like the other action keywords. The keyboard keywords focus their own
        target, so you only need this for focus that is not tied to a type action. The element's
        top-level window is raised first so the focus is desktop-wide and not merely within its
        application (see `Bringing windows to the front`); pass ``activate=${False}`` to skip that.

        Args:
            descriptor: The element to focus — a selector or an element from `Query`.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Focus`    Window[@Name="Browser"]//Edit[@Name="Search"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        self._maybe_bring_to_front(node, activate, description)
        self.runtime.focus(node)
        _log_action('focused', str(description))

    @keyword
    def restore_window(self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None) -> None:
        """Restore a window to its previous size and position.

        Returns a minimized or maximized window to the size and position it had before. Waits for
        its target like the other action keywords. The target must be a window that can be
        restored; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to restore.

        Examples:
            | `Restore Window`    Window[@Name="Settings"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Restorable).restore()
        _log_action('restored', str(description))

    @keyword
    def maximize_window(
        self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None
    ) -> None:
        """Maximize a window so it fills the screen.

        Waits for its target like the other action keywords. The target must be a window that can
        be maximized; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to maximize.

        Examples:
            | `Maximize Window`    Window[@Name="Editor"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Maximizable).maximize()
        _log_action('maximized', str(description))

    @keyword
    def minimize_window(
        self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None
    ) -> None:
        """Minimize a window to the taskbar.

        Waits for its target like the other action keywords. The target must be a window that can
        be minimized; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to minimize.

        Examples:
            | `Minimize Window`    Window[@Name="Editor"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Minimizable).minimize()
        _log_action('minimized', str(description))

    @keyword
    def close_window(self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None) -> None:
        """Close a window, as if the user clicked its close button.

        Waits for its target like the other action keywords. The target must be a window that can
        be closed; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to close.

        Examples:
            | `Close Window`    Window[@Name="Editor"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Closeable).close()
        _log_action('closed', str(description))

    @keyword
    def activate_window(
        self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None
    ) -> None:
        """Bring a window to the front and give it the keyboard focus.

        A minimized window comes back the way it was before it was minimized, and a maximized window
        stays maximized; use `Restore Window` to return a window to its floating size. Waits for its
        target like the other action keywords. The target must be a window that can be activated; the
        keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to activate.

        Examples:
            | `Activate Window`    Window[@Name="Editor"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Activatable).activate()
        _log_action('activated', str(description))

    @keyword
    def move_window(
        self, descriptor: UiNodeDescriptor, x: float, y: float, *, query_overrides: QuerySettingsDict | None = None
    ) -> None:
        """Move a window so its top-left corner is at the given screen position.

        Waits for its target like the other action keywords. The target must be a window that can
        be moved; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to move.
            x: The target x coordinate for the window's top-left corner.
            y: The target y coordinate for the window's top-left corner.

        Examples:
            | `Move Window`    Window[@Name="Editor"]    100    200
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Movable).move_to(x, y)
        _log_action('moved', f'{description} to {_point_text(Point(x, y))}')

    @keyword
    def resize_window(
        self,
        descriptor: UiNodeDescriptor,
        width: float,
        height: float,
        *,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Resize a window to the given width and height.

        Waits for its target like the other action keywords. The target must be a window that can
        be resized; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to resize.
            width: The target width.
            height: The target height.

        Examples:
            | `Resize Window`    Window[@Name="Editor"]    800    600
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Resizable).resize(width, height)
        _log_action('resized', f'{description} to {_number(width)}x{_number(height)}')

    @keyword
    def move_and_resize_window(
        self,
        descriptor: UiNodeDescriptor,
        x: float,
        y: float,
        width: float,
        height: float,
        *,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Move and resize a window in a single step.

        Waits for its target like the other action keywords. The target must be a window that can
        be both moved and resized; the keyword fails if it cannot (see `Window control`).

        Args:
            descriptor: The window element to move and resize.
            x: The target x coordinate for the window's top-left corner.
            y: The target y coordinate for the window's top-left corner.
            width: The target width.
            height: The target height.

        Examples:
            | `Move And Resize Window`    Window[@Name="Editor"]    100    200    800    600
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        node.get_pattern(Movable).move_to(x, y)
        node.get_pattern(Resizable).resize(width, height)
        _log_action(
            'moved and resized',
            f'{description} to {_point_text(Point(x, y))}, {_number(width)}x{_number(height)}',
        )

    @keyword
    def bring_to_front(self, descriptor: UiNodeDescriptor, *, query_overrides: QuerySettingsDict | None = None) -> None:
        """Bring an element's window to the front and give it the keyboard focus.

        Pointer actions already do this when ``auto_activate`` is on (the default), so you rarely
        need it directly — reach for it to raise a window deliberately, for example when
        ``auto_activate`` is off. A minimized window comes back the way it was before it was
        minimized, and a maximized window stays maximized. `Activate Window` does the same thing for
        a window you already have.

        Args:
            descriptor: The element whose window to bring to the front.

        Examples:
            | `Bring To Front`    Window[@Name="Editor"]
        """
        node = descriptor.resolve(self, query_overrides)
        description = _describe(node)
        self.runtime.bring_to_front(node)
        _log_action('brought', f'{description} to the front')

    @keyword
    @assertable
    def get_attribute_value(
        self, descriptor: UiNodeDescriptor, attribute_name: str, *, query_overrides: QuerySettingsDict | None = None
    ) -> Any:
        """Read one attribute of one element, and optionally assert on it in the same call.

        Pass the attribute name bare — ``Name``, ``IsEnabled``, ``Bounds`` — without the leading
        ``@``; an application's process attribute keeps its ``app:`` prefix, and a
        technology-specific value its ``native:`` prefix (see `Process attributes`). The value
        comes back typed: ``@IsEnabled`` as a boolean, ``@Bounds`` as a ``Rect``. Add an assertion
        operator and an expected value to check it, and the keyword fails if the check does not
        hold. The keyword waits for the element like the action keywords (see `Waiting for
        elements`), but reads and checks the value once, at that moment; to wait until the value
        holds, use `Wait Until Attribute Value`. For several values at once, or a computed one, use `Query`
        instead.

        Args:
            descriptor: The element to read from — a selector or an element from `Query`.
            attribute_name: The attribute to read, written bare (or with an ``app:`` or ``native:`` prefix).

        Examples:
            | ${enabled}=    `Get Attribute Value`    Window[@Name="Editor"]//Button[@Name="Save"]    IsEnabled
            | `Get Attribute Value`    Window[@Name="Editor"]//Button[@Name="Save"]    IsEnabled    ==    ${True}
            | ${bounds}=     `Get Attribute Value`    Window[@Name="Editor"]//Button[@Name="Save"]    Bounds
            | ${user}=       `Get Attribute Value`    /app:Application[@ProcessId=${pid}]    app:UserName
        """
        return self._read_attribute(descriptor, attribute_name, query_overrides)

    @keyword
    @assertable
    def get_attribute(
        self, descriptor: UiNodeDescriptor, attribute_name: str, *, query_overrides: QuerySettingsDict | None = None
    ) -> Any:
        """*DEPRECATED* Use `Get Attribute Value` instead; this alias will be removed before PlatynUI 1.0.

        Behaves exactly like `Get Attribute Value`: the same arguments, the same value, the same check.
        """
        # The shared body, not the decorated keyword: calling `get_attribute_value` would check the
        # assertion a second time.
        return self._read_attribute(descriptor, attribute_name, query_overrides)

    def _read_attribute(
        self, descriptor: UiNodeDescriptor, attribute_name: str, query_overrides: QuerySettingsDict | None
    ) -> Any:
        """Read one attribute of one element, for `Get Attribute Value` and its deprecated alias."""
        namespace: str | None = None
        if ':' in attribute_name:
            namespace, attribute_name = attribute_name.split(':', 1)
        node = descriptor.resolve(self, query_overrides)
        return node.attribute(attribute_name, namespace)

    def _keyboard(
        self,
        action: Any,
        verb: str,
        descriptor: UiNodeDescriptor | None,
        text: KeyboardText,
        overrides: KeyboardOverridesLike | None,
        activate: bool | None,
        query_overrides: QuerySettingsDict | None,
    ) -> None:
        """Run a keyboard action, with a `Secret`'s value kept out of errors and the action line."""
        description = None
        if descriptor is not None:
            target_node = descriptor.resolve(self, query_overrides)
            description = _describe(target_node)
            self._maybe_bring_to_front(target_node, activate, description)
            self.runtime.focus(target_node)
        # A `Secret` is not a `str`; its error names the position and the kind of failure only.
        sensitive = not isinstance(text, str)
        sequence = text if isinstance(text, str) else text.value
        try:
            action(sequence, overrides=overrides, sensitive=sensitive)
        except KeyboardError as exc:
            hint = None if sensitive else _test_data_hint(str(exc))
            if hint is None:
                raise
            raise KeyboardError(f'{exc} {hint}') from exc
        _log_action(verb, _keyboard_target(description), _typed_length(text))

    @keyword
    def keyboard_type(
        self,
        descriptor: UiNodeDescriptor | None,
        text: KeyboardText,
        *,
        overrides: KeyboardOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        r"""Type a sequence of characters and/or keys.

        If ``descriptor`` is provided, its window is brought to the front and the element focused
        first (see `Bringing windows to the front`).
        Sequences may include plain text and special keys wrapped in angle brackets.
        Use ``+`` to combine modifiers with keys.

        A few characters have a meaning of their own in a sequence. ``<`` starts a key such as
        ``<Return>`` or ``<Ctrl+S>``, so a literal ``<`` is written ``\<`` and a literal ``>`` ``\>``.
        ``\\`` types a backslash. ``\xHH`` and ``\uHHHH`` type the character with that hexadecimal
        code, and fail unless exactly 2 or 4 hex digits follow. A backslash before any other character
        is dropped. Robot Framework removes a backslash before an unknown character itself, before the
        keyword runs, so in test data every one of these backslashes is doubled: ``\\<`` types a
        literal ``<``, ``\\\\`` a backslash. The whole syntax is described in
        [https://github.com/imbus/robotframework-PlatynUI/blob/main/dev-docs/keyboard-input.md|Keyboard input].

        When the sequence cannot be typed, the error says where and why — the position in the text
        the keyword received, counted in characters from 1, and the character or key that could not
        be typed or the part of the syntax that is wrong — without repeating the text itself.

        ``text`` can also be a ``Secret`` (Robot Framework 7.4 or newer), for passwords and tokens. It
        is typed like a string and follows the same syntax, but no part of it shows in the log or in
        an error: an error gives only the position and the kind of failure. A ``Secret`` must be the
        whole argument — inside a longer argument Robot Framework puts the text ``<secret>`` in its
        place, which the sequence would read as a key. Type it on its own and the rest in a second
        call, or make the whole sequence the ``Secret``:

        | VAR    ${password: Secret}    %{APP_PASSWORD}
        | `Keyboard Type`    Window[@Name="Login"]//Edit[@Name="Password"]    ${password}
        | `Keyboard Type`    ${None}    <Return>
        | VAR    ${login: Secret}    %{APP_PASSWORD}<Return>
        | `Keyboard Type`    Window[@Name="Login"]//Edit[@Name="Password"]    ${login}

        At ``--loglevel DEBUG`` the keyword logs the element it typed into and the length of the
        sequence, or for a ``Secret`` only that it is one. With ``native_log_level=trace``, PlatynUI
        records every key it presses, those of a ``Secret`` included; such a log is not for sharing.

        Args:
            descriptor: Optional element to focus before typing. Pass ``${None}`` to type
                into the currently focused element without changing focus.
            text: The character/key sequence to send, a string or a ``Secret``.
            overrides: Per-call timing overrides, as a dict (see `Input timing and motion`).
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Keyboard Type`    Window[@Name="Browser"]//Edit[@Name="Search"]    Hello World
            | `Keyboard Type`    Window[@Name="Browser"]//Edit[@Name="Search"]    <Ctrl+A><Delete>
            | `Keyboard Type`    ${None}    Hello\nWorld    # newline supported

        Notes:
            - Special key syntax examples: ``<Ctrl+C>``, ``<Return>``, ``<ESC>``, ``<Shift+Tab>``.
            - For the list of supported key names, see the CLI command ``platynui-cli keyboard list``
              or the Python runtime method ``Runtime.keyboard_known_key_names()``.
            - To omit the descriptor (no focus change), pass ``${None}`` as the first argument in Robot Framework.
        """
        self._keyboard(self.runtime.keyboard_type, 'typed into', descriptor, text, overrides, activate, query_overrides)

    @keyword
    def keyboard_press(
        self,
        descriptor: UiNodeDescriptor | None,
        text: KeyboardText,
        *,
        overrides: KeyboardOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Press (and hold) keys according to a sequence.

        Unlike ``Keyboard Type``, this sends only press events (no release). Use this to
        hold modifiers or keys; pair with ``Keyboard Release`` to complete the action.

        The sequence follows the syntax of `Keyboard Type`, and may be a ``Secret`` as well.

        Args:
            descriptor: Optional element to bring to front and focus before pressing.
            text: Sequence of keys, e.g. ``<Ctrl+Alt+T>`` or ``<Shift>``.
            overrides: Per-call timing overrides, as a dict (see `Input timing and motion`).
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Keyboard Press`     Window[@Name="Terminal"]    <Ctrl+Alt+T>
            | `Keyboard Press`     ${None}    <Ctrl>
            | `Keyboard Release`   ${None}    <Ctrl>
        """
        self._keyboard(
            self.runtime.keyboard_press, 'pressed keys in', descriptor, text, overrides, activate, query_overrides
        )

    @keyword
    def keyboard_release(
        self,
        descriptor: UiNodeDescriptor | None,
        text: KeyboardText,
        *,
        overrides: KeyboardOverridesLike | None = None,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Release keys according to a sequence.

        Complements ``Keyboard Press`` by releasing keys/modifiers. If you need a full
        press→release cycle for characters or shortcuts, prefer ``Keyboard Type``.

        The sequence follows the syntax of `Keyboard Type`, and may be a ``Secret`` as well.

        Args:
            descriptor: Optional element to bring to front and focus before releasing.
            text: Sequence of keys to release, e.g. ``<Ctrl+Alt+T>`` or ``<Ctrl>``.
            overrides: Per-call timing overrides, as a dict (see `Input timing and motion`).
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Examples:
            | `Keyboard Press`     Window[@Name="Terminal"]    <Ctrl+Alt>
            | `Keyboard Release`   Window[@Name="Terminal"]    <Ctrl+Alt>
            | `Keyboard Release`   ${None}    <Ctrl+Alt>
        """
        self._keyboard(
            self.runtime.keyboard_release, 'released keys in', descriptor, text, overrides, activate, query_overrides
        )

    @keyword
    def take_screenshot(
        self,
        descriptor: UiNodeDescriptor | None = None,
        filename: Literal['EMBED'] | str = 'platynui-screenshot-{index}.png',
        rect: RectLike | None = None,
        *,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> str:
        """Take a screenshot of the entire screen or a specific element.

        Args:
            descriptor: Optional element to capture; its window is brought to the front first so it
                is not covered by another (see `Bringing windows to the front`). If None, captures
                the full screen.
            filename: ``EMBED`` to embed the image directly into the log, or a file name to
                save the PNG under the suite's output directory. A ``{index}`` placeholder in
                the name is replaced with an auto-incrementing counter.
            rect: Optional rectangle area to capture. When a descriptor is given, the rect is
                interpreted relative to the element's bounds.
            activate: Bring the element's window to the front first; defaults to the library's
                ``auto_activate``.

        Returns:
            str: The file name the screenshot was written to, or ``EMBED`` when embedded.

        Examples:
            | `Take Screenshot`    filename=EMBED
            | `Take Screenshot`    filename=full_desktop.png
            | `Take Screenshot`    Window[@Name="Settings"]    filename=settings_window.png
        """
        if descriptor is not None:
            node = descriptor.resolve(self, query_overrides)
            self._maybe_bring_to_front(node, activate)
            node_rect = cast(Rect, node.attribute('Bounds'))
            if rect is not None:
                rect = Rect.from_like(rect)
                translated_rect = node_rect.translate(rect.x, rect.y)
                rect = Rect(
                    translated_rect.x,
                    translated_rect.y,
                    min(rect.width, node_rect.width - (rect.x)),
                    min(rect.height, node_rect.height - (rect.y)),
                )
            else:
                rect = node_rect

        screenshot = self.runtime.screenshot(rect, 'image/png')

        if filename == 'EMBED':
            logger.info(
                '</td></tr><tr><td colspan="3">'
                '<img alt="screenshot" class="robot-seleniumlibrary-screenshot" '
                f'src="data:image/png;base64,{base64.b64encode(screenshot).decode("utf-8")}" '
                'style="max-width:800px;width:100%"/>',
                html=True,
            )
            return filename
        screenshot_dir = self._screenshot_path
        screenshot_dir.mkdir(parents=True, exist_ok=True)
        if '{index}' in filename:
            filename = filename.replace('{index}', str(self._screenshot_counter))
            self._screenshot_counter += 1
        filepath = screenshot_dir / filename
        with open(filepath, 'wb') as f:
            f.write(screenshot)

        relative_path = filepath.relative_to(screenshot_dir)
        logger.info(
            '</td></tr><tr><td colspan="3">'
            f'<a href="{relative_path}" target="_blank"><img src="{relative_path}" '
            'style="max-width:800px;width:100%"/></a>',
            html=True,
        )

        return filename

    @keyword
    def highlight(
        self,
        descriptor: UiNodeDescriptor | list[UiNodeDescriptor] | None = None,
        *,
        rect: RectLike | list[RectLike] | None = None,
        duration: float = 1.0,
        activate: bool | None = None,
        query_overrides: QuerySettingsDict | None = None,
    ) -> None:
        """Draw a temporary outline around one or more elements — handy for demos and debugging.

        Args:
            descriptor: The element(s) to outline — a selector or an element from `Query`. Takes
                precedence over ``rect`` when both are given.
            rect: Screen rectangle(s) to outline directly; used only when no element is given.
            duration: How long the outline stays on screen, in seconds.
            activate: Bring each element's window to the front first; defaults to the library's
                ``auto_activate``.
        """

        if descriptor is None and rect is None:
            raise ValueError('Either descriptor or rect must be provided for highlighting')

        descriptor_list: list[UiNodeDescriptor] = []
        if isinstance(descriptor, UiNodeDescriptor):
            descriptor_list = [descriptor]
        elif isinstance(descriptor, list):
            descriptor_list = descriptor

        rects: list[Rect] = []
        if descriptor_list:
            descriptions: list[str] = []
            for d in descriptor_list:
                node = None
                try:
                    node = d.resolve(self, query_overrides)
                    description = _describe(node)
                    self._maybe_bring_to_front(node, activate, description)
                    r = cast(Rect, node.attribute('Bounds'))
                    rects.append(r)
                    if description is not None:
                        descriptions.append(description)
                except Exception as exc:  # noqa: BLE001 (one unresolvable node must not drop the whole highlight)
                    if _LOG.isEnabledFor(logging.DEBUG):
                        what = _describe(node) if node is not None else repr(d.query)
                        _LOG.debug('could not read the bounds of %s; it is not highlighted (%s)', what, exc)
                    continue

            self.runtime.highlight(rects, duration * 1000)
            _log_action('highlighted', ', '.join(descriptions) or 'nothing', f'for {_number(duration)} s')
            return

        if rect is not None:
            self.runtime.highlight(rect, duration * 1000)  # duration in ms
            if _LOG.isEnabledFor(logging.DEBUG):
                rect_list = rect if isinstance(rect, list) else [rect]
                shown = ', '.join(_rect_text(Rect.from_like(r)) for r in rect_list)
                _log_action('highlighted', shown, f'for {_number(duration)} s')
