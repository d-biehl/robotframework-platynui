"""Test that UiNode.children() and UiNode.attributes() return iterators."""

import gc
import sys
import threading
import time
from collections.abc import Callable
from typing import Any

import pytest
from platynui_native import (
    NodeAttributesIterator,
    NodeChildrenIterator,
    Runtime,
    UiNode,
)


def get_desktop_node(rt_mock_platform: Runtime) -> UiNode:
    """Helper to get desktop node."""
    items = rt_mock_platform.evaluate('/')
    node = next((it for it in items if isinstance(it, UiNode)), None)
    assert node is not None, 'Expected at least one UiNode result'
    return node


def test_children_returns_iterator(rt_mock_platform: Runtime) -> None:
    """Verify that children() returns an iterator, not a list."""
    desktop = get_desktop_node(rt_mock_platform)

    children_result = desktop.children()
    assert isinstance(children_result, NodeChildrenIterator), (
        f'Expected NodeChildrenIterator, got {type(children_result)}'
    )

    # Should be iterable
    first_list = list(children_result)
    assert isinstance(first_list, list)

    # Can use in for loop
    count = 0
    for child in get_desktop_node(rt_mock_platform).children():
        count += 1
        assert isinstance(child, UiNode)
    assert count >= 1


def test_attributes_returns_iterator(rt_mock_platform: Runtime) -> None:
    """Verify that attributes() returns an iterator, not a list."""
    desktop = get_desktop_node(rt_mock_platform)

    attrs_result = desktop.attributes()
    assert isinstance(attrs_result, NodeAttributesIterator), (
        f'Expected NodeAttributesIterator, got {type(attrs_result)}'
    )

    # Should be iterable
    first_attrs = list(attrs_result)
    assert isinstance(first_attrs, list)

    # Can use in for loop
    count = 0
    for attr in get_desktop_node(rt_mock_platform).attributes():
        count += 1
        # Minimal shape check
        assert hasattr(attr, 'namespace')
        assert hasattr(attr, 'name')
    assert count >= 1


def test_iterator_exhaustion(rt_mock_platform: Runtime) -> None:
    """Verify that iterators can only be consumed once."""
    desktop = get_desktop_node(rt_mock_platform)

    children_iter = desktop.children()

    # First iteration
    first_list = list(children_iter)
    assert len(first_list) >= 1

    # Second iteration on same iterator (should be empty)
    second_list = list(children_iter)
    assert len(second_list) == 0, 'Iterator should be exhausted after first iteration'

    # Get fresh iterator
    fresh_list = list(get_desktop_node(rt_mock_platform).children())
    assert len(fresh_list) == len(first_list), 'Fresh iterator should have same count'


def test_lazy_evaluation(rt_mock_platform: Runtime) -> None:
    """Demonstrate that iterators don't materialize all items upfront."""
    desktop = get_desktop_node(rt_mock_platform)

    children_iter = desktop.children()

    # Take only first 3 children
    first_three: list[UiNode] = []
    for i, child in enumerate(children_iter):
        if i >= 3:
            break
        first_three.append(child)

    assert 0 < len(first_three) <= 3
    for node in first_three:
        assert isinstance(node, UiNode)


if __name__ == '__main__':
    pass


# ---------------------------------------------------------------------------------------------
# Iterators and threads.
#
# A remote library's server makes objects in its runner thread, but Python's cyclic garbage
# collector may drop them in any thread. The node iterators therefore work in any thread;
# only the lazy XPath iterator stays bound to its thread.
# ---------------------------------------------------------------------------------------------

TASK_LIST = "//List[@Name='Task List']"


def _made_in_a_worker(make: Callable[[], Any]) -> Any:
    holder: list[Any] = []
    worker = threading.Thread(target=lambda: holder.append(make()))
    worker.start()
    worker.join()
    return holder.pop()


@pytest.fixture
def unraisable(monkeypatch: pytest.MonkeyPatch) -> list[BaseException]:
    """Errors raised while an object is dropped, which Python reports instead of raising."""
    caught: list[BaseException] = []
    monkeypatch.setattr(sys, 'unraisablehook', lambda info: caught.append(info.exc_value))
    return caught


def test_children_are_taken_and_dropped_in_another_thread(
    rt_mock_platform: Runtime, unraisable: list[BaseException]
) -> None:
    task_list = rt_mock_platform.evaluate_single(TASK_LIST)
    assert isinstance(task_list, UiNode)
    children = _made_in_a_worker(task_list.children)

    names = [child.name for child in children]
    del children
    gc.collect()

    assert names == ['Analyze Project Status', 'Run Tests', 'Generate Report', 'Validate Results']
    assert unraisable == []


def test_attributes_are_dropped_in_another_thread(rt_mock_platform: Runtime, unraisable: list[BaseException]) -> None:
    task_list = rt_mock_platform.evaluate_single(TASK_LIST)
    assert isinstance(task_list, UiNode)

    def make() -> Any:
        attributes = task_list.attributes()
        next(attributes)
        return attributes

    attributes = _made_in_a_worker(make)
    del attributes
    gc.collect()

    assert unraisable == []


def test_evaluate_iter_stays_bound_to_its_thread(rt_mock_platform: Runtime) -> None:
    """The XPath engine behind it is not thread-safe, so another thread cannot advance it."""
    holder: dict[str, Any] = {}
    attempted = threading.Event()

    def worker() -> None:
        holder['iterator'] = rt_mock_platform.evaluate_iter('//*')
        attempted.wait(timeout=10)
        holder.clear()  # dropped in the thread that made it

    thread = threading.Thread(target=worker)
    thread.start()
    try:
        while 'iterator' not in holder:
            time.sleep(0.01)
        with pytest.raises(BaseException, match='unsendable'):
            next(holder['iterator'])
    finally:
        attempted.set()
        thread.join()
