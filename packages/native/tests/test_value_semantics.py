"""Python value semantics of evaluated query results.

`UiNode` and `EvaluatedAttribute` are returned by `Runtime.evaluate` / `evaluate_single`.
Their truthiness and (for attributes) equality must reflect their meaning, so that
`if node:`, `IF ${result}` and the BareMetal wait keywords' truthy default behave
intuitively instead of being unconditionally `True` / `False`.
"""

import copy
import importlib
import io
import json
import pickle
from collections.abc import Callable
from typing import Any

import platynui_native._native as native
import pytest
from platynui_native import EvaluatedAttribute, Runtime, UiNode

OPS = "//control:Window[@Name='Operations Console']"


def test_uinode_bool_reflects_validity(rt_mock_platform: Runtime) -> None:
    node = rt_mock_platform.evaluate_single(OPS)
    assert isinstance(node, UiNode)
    assert node.is_valid() is True
    assert bool(node) is True
    assert bool(node) == node.is_valid()


def test_evaluated_attribute_truthy_value(rt_mock_platform: Runtime) -> None:
    attr = rt_mock_platform.evaluate_single(f'{OPS}/@Name')
    assert isinstance(attr, EvaluatedAttribute)
    assert attr.value == 'Operations Console'
    # Truthiness and comparisons delegate to the captured value.
    assert bool(attr) is True
    assert attr == 'Operations Console'
    assert not (attr != 'Operations Console')  # noqa: SIM202 (exercises __ne__, not __eq__)
    assert attr != 'Something Else'
    assert str(attr) == 'Operations Console'
    assert hash(attr) == hash('Operations Console')


def test_evaluated_attribute_falsy_value(rt_mock_platform: Runtime) -> None:
    # A fresh mock window is not maximized, so @IsMaximized is False.
    attr = rt_mock_platform.evaluate_single(f'{OPS}/@IsMaximized')
    assert isinstance(attr, EvaluatedAttribute)
    assert attr.value is False
    # The whole point: a falsy attribute is falsy, not unconditionally True.
    assert bool(attr) is False
    assert attr == attr.value


# ---------------------------------------------------------------------------------------------
# Values copy as values, handles stay handles.
#
# A remote library such as robotframework-jsonrpcremote sends what pickle can copy as a copy and
# keeps the rest on its server behind a reference. The value types therefore pickle and copy;
# a node copies as itself and refuses to pickle, so that such a library sees a handle.
# ---------------------------------------------------------------------------------------------

OK_BUTTON = "//Button[@Name='OK']"
CANCEL_BUTTON = "//Button[@Name='Cancel']"

IDENTIFIERS: list[Any] = [
    native.PatternName('org.platynui.patterns.Focusable'),
    native.RuntimeId('mock://button/ok'),
    native.TechnologyId('UIAutomation'),
]

VALUES: list[Any] = [
    native.Point(1.5, -2.0),
    native.Size(3.0, 4.0),
    native.Rect(80, 80, 1040, 640),
    *IDENTIFIERS,
]


def _pickled(value: Any, protocol: int) -> Any:
    return pickle.loads(pickle.dumps(value, protocol=protocol))


PROTOCOLS = range(2, pickle.HIGHEST_PROTOCOL + 1)

COPIES: list[tuple[str, Callable[[Any], Any]]] = [
    *((f'pickle-{protocol}', lambda v, p=protocol: _pickled(v, p)) for protocol in PROTOCOLS),
    ('copy', copy.copy),
    ('deepcopy', copy.deepcopy),
    ('deepcopy-in-a-dict', lambda v: copy.deepcopy({'value': v})['value']),
]


@pytest.mark.parametrize('value', VALUES, ids=lambda v: type(v).__name__)
@pytest.mark.parametrize('make_copy', [c for _, c in COPIES], ids=[n for n, _ in COPIES])
def test_value_types_pickle_and_copy_as_values(value: Any, make_copy: Callable[[Any], Any]) -> None:
    copied = make_copy(value)
    assert type(copied) is type(value)
    assert copied == value
    assert hash(copied) == hash(value)


@pytest.mark.parametrize('identifier', IDENTIFIERS, ids=lambda v: type(v).__name__)
@pytest.mark.parametrize('protocol', PROTOCOLS)
def test_an_identifier_keeps_its_text(identifier: Any, protocol: int) -> None:
    assert _pickled(identifier, protocol).as_str() == identifier.as_str()


@pytest.mark.parametrize('name', ['Control', 'Item', 'App', 'Native'])
@pytest.mark.parametrize('protocol', PROTOCOLS)
def test_a_namespace_pickles_as_itself(name: str, protocol: int) -> None:
    namespace = getattr(native.Namespace, name)
    assert _pickled(namespace, protocol) == namespace
    assert copy.deepcopy(namespace) == namespace


@pytest.mark.parametrize(
    'cls',
    [*(type(v) for v in VALUES), native.Namespace, native.UiNode, native.EvaluatedAttribute],
    ids=lambda c: c.__qualname__,
)
def test_value_types_resolve_under_their_module(cls: type) -> None:
    """Pickle finds a class by its module and qualified name; both have to lead back to it."""
    module = importlib.import_module(cls.__module__)
    assert getattr(module, cls.__qualname__, None) is cls


def test_two_queries_of_one_element_are_equal_nodes(rt_mock_platform: Runtime) -> None:
    first = rt_mock_platform.evaluate_single(OK_BUTTON)
    second = rt_mock_platform.evaluate_single(OK_BUTTON)
    assert isinstance(first, UiNode)
    assert isinstance(second, UiNode)
    assert first is not second
    assert first == second
    assert not (first != second)  # noqa: SIM202 (exercises __ne__, not __eq__)
    assert hash(first) == hash(second)
    assert len({first, second}) == 1


def test_nodes_of_different_elements_are_not_equal(rt_mock_platform: Runtime) -> None:
    ok = rt_mock_platform.evaluate_single(OK_BUTTON)
    cancel = rt_mock_platform.evaluate_single(CANCEL_BUTTON)
    assert ok != cancel
    assert len({ok, cancel}) == 2


def test_nodes_of_two_runtimes_are_not_equal(rt_mock_platform: Runtime, second_mock_runtime: Runtime) -> None:
    first = rt_mock_platform.evaluate_single(OK_BUTTON)
    second = second_mock_runtime.evaluate_single(OK_BUTTON)
    assert isinstance(first, UiNode)
    assert isinstance(second, UiNode)
    assert first.runtime_id == second.runtime_id
    assert first != second


def test_a_node_is_not_equal_to_other_objects(rt_mock_platform: Runtime) -> None:
    node = rt_mock_platform.evaluate_single(OK_BUTTON)
    assert isinstance(node, UiNode)
    others: list[object] = [node.runtime_id, node.name, None]
    for other in others:
        assert node != other


def test_a_node_copies_as_itself(rt_mock_platform: Runtime) -> None:
    node = rt_mock_platform.evaluate_single(OK_BUTTON)
    holder = {'node': node}
    assert copy.copy(node) is node
    assert copy.deepcopy(node) is node
    assert copy.deepcopy(holder)['node'] is node


def test_pickling_a_node_fails_naming_it(rt_mock_platform: Runtime) -> None:
    node = rt_mock_platform.evaluate_single(OK_BUTTON)
    with pytest.raises(TypeError, match='UiNode'):
        pickle.dumps(node)


class _StandIn:
    """What a remote library puts where a node was: here, just its runtime id."""

    def __init__(self, runtime_id: str) -> None:
        self.runtime_id = runtime_id


class _NodePickler(pickle.Pickler):
    def persistent_id(self, obj: Any) -> Any:
        return ('node', obj.runtime_id) if isinstance(obj, UiNode) else None


class _NodeUnpickler(pickle.Unpickler):
    def persistent_load(self, pid: Any) -> Any:
        return _StandIn(pid[1])


def _through_node_pickler(value: Any) -> Any:
    buffer = io.BytesIO()
    _NodePickler(buffer, protocol=pickle.HIGHEST_PROTOCOL).dump(value)
    buffer.seek(0)
    return _NodeUnpickler(buffer).load()


def test_an_attribute_pickles_with_its_owner_replaced(rt_mock_platform: Runtime) -> None:
    attr = rt_mock_platform.evaluate_single(f'{OK_BUTTON}/@Name')
    assert isinstance(attr, EvaluatedAttribute)
    restored = _through_node_pickler(attr)
    assert isinstance(restored, EvaluatedAttribute)
    assert restored == 'OK'
    assert str(restored) == 'OK'
    assert hash(restored) == hash('OK')
    owner: object = restored.owner()  # typed as a node; a pickler may put anything there
    assert isinstance(owner, _StandIn)
    assert owner.runtime_id == 'mock://button/ok'


def test_an_attribute_with_a_rect_value_pickles(rt_mock_platform: Runtime) -> None:
    bounds = rt_mock_platform.evaluate_single(f'{OK_BUTTON}/@Bounds')
    assert isinstance(bounds, EvaluatedAttribute)
    restored = _through_node_pickler(bounds)
    assert isinstance(restored.value, native.Rect)
    assert restored.value == bounds.value


def test_an_attribute_fails_to_pickle_with_a_plain_pickler(rt_mock_platform: Runtime) -> None:
    attr = rt_mock_platform.evaluate_single(f'{OK_BUTTON}/@Name')
    with pytest.raises(TypeError, match='UiNode'):
        pickle.dumps(attr)


# ---------------------------------------------------------------------------------------------
# JSON forms.
#
# Without pickles, a remote library can send a value only as JSON. The value types state their
# form through robotframework-jsonrpcremote's form protocol: `__json_form__()` gives it, and the
# class method `__from_json_form__(form)` builds the value back.
# ---------------------------------------------------------------------------------------------

FORM_VALUES: list[Any] = [*VALUES, native.Namespace.Item]


@pytest.mark.parametrize('value', FORM_VALUES, ids=lambda v: type(v).__name__)
def test_value_types_give_a_json_form_and_build_back(value: Any) -> None:
    form = value.__json_form__()
    assert json.loads(json.dumps(form)) == form
    rebuilt = type(value).__from_json_form__(form)
    assert type(rebuilt) is type(value)
    assert rebuilt == value


def test_the_forms_of_point_and_rect() -> None:
    assert native.Point(1.5, -2.0).__json_form__() == {'x': 1.5, 'y': -2.0}
    assert native.Rect(80, 80, 1040, 640).__json_form__() == {'x': 80.0, 'y': 80.0, 'width': 1040.0, 'height': 640.0}
    assert native.Size(3.0, 4.0).__json_form__() == {'width': 3.0, 'height': 4.0}


def test_the_forms_of_a_namespace_and_an_identifier() -> None:
    assert native.Namespace.Item.__json_form__() == 'item'
    assert native.RuntimeId('mock://button/ok').__json_form__() == 'mock://button/ok'
    assert native.Namespace.__from_json_form__('control') == native.Namespace.Control


BAD_FORMS: list[tuple[Any, Any, str]] = [
    (native.Point, {'x': 1.5}, 'y'),
    (native.Rect, {'x': 1, 'y': 2, 'width': 3}, 'height'),
    (native.Namespace, 'nowhere', 'nowhere'),
]


@pytest.mark.parametrize(('cls', 'form', 'named'), BAD_FORMS, ids=['Point', 'Rect', 'Namespace'])
def test_a_form_that_names_nothing_raises(cls: Any, form: Any, named: str) -> None:
    with pytest.raises((KeyError, ValueError, TypeError), match=f"'{named}'"):
        cls.__from_json_form__(form)


def test_an_attribute_gives_its_form_with_its_owner(rt_mock_platform: Runtime) -> None:
    attr = rt_mock_platform.evaluate_single(f'{OK_BUTTON}/@Name')
    assert isinstance(attr, EvaluatedAttribute)
    form = attr.__json_form__()
    assert set(form) == {'namespace', 'name', 'value', 'owner'}
    assert (form['namespace'], form['name'], form['value']) == ('control', 'Name', 'OK')
    assert isinstance(form['owner'], UiNode)
    assert form['owner'].runtime_id == 'mock://button/ok'


def test_an_attribute_builds_back_with_a_stand_in_owner(rt_mock_platform: Runtime) -> None:
    attr = rt_mock_platform.evaluate_single(f'{OK_BUTTON}/@Name')
    assert isinstance(attr, EvaluatedAttribute)
    form = {**attr.__json_form__(), 'owner': _StandIn('mock://button/ok')}
    rebuilt = EvaluatedAttribute.__from_json_form__(form)
    assert rebuilt == 'OK'
    assert str(rebuilt) == 'OK'
    owner: object = rebuilt.owner()
    assert isinstance(owner, _StandIn)
