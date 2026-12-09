# python-object-semantics Specification

## Purpose

How PlatynUI's Python objects behave as Python values: equality, hashing, copying and pickling of the native types of `platynui_native` and of BareMetal's element references, and from which threads they can be used.

## Requirements

### Requirement: Value types pickle and copy as values

`Point`, `Size`, `Rect`, `Namespace`, `PatternName`, `RuntimeId` and `TechnologyId` SHALL support `pickle` with every protocol from 2 on, `copy.copy` and `copy.deepcopy`, and SHALL give an object of the same type that is equal to the original and has the same hash.

#### Scenario: A rectangle through pickle

- **GIVEN** `Rect(80, 80, 1040, 640)`
- **WHEN** it is pickled and unpickled with the highest protocol
- **THEN** the result SHALL be a `Rect` equal to the original, with the same hash

#### Scenario: A point copied deeply in a dictionary

- **GIVEN** a dictionary that holds `Point(1, 2)`
- **WHEN** it is copied with `copy.deepcopy`
- **THEN** the copy SHALL hold a `Point` equal to `Point(1, 2)`

#### Scenario: An identifier

- **GIVEN** `PatternName("org.platynui.patterns.Focusable")`
- **WHEN** it is pickled and unpickled
- **THEN** the result SHALL be equal to the original, and its `as_str()` SHALL be the same text

#### Scenario: A namespace

- **GIVEN** `Namespace.Item`
- **WHEN** it is pickled and unpickled with each protocol from 2 to the highest
- **THEN** the result SHALL be equal to `Namespace.Item`

### Requirement: Value types give a JSON form

`Point`, `Size`, `Rect`, `Namespace`, `PatternName`, `RuntimeId` and `TechnologyId` SHALL define `__json_form__()`, which gives a form that `json.dumps` accepts, and the class method `__from_json_form__(form)`, which builds an equal object from it. A form that names no such object SHALL make `__from_json_form__` raise.

#### Scenario: A point

- **GIVEN** `Point(1.5, -2.0)`
- **WHEN** its JSON form is taken and built back with `Point.__from_json_form__`
- **THEN** the form SHALL be `{"x": 1.5, "y": -2.0}`, and the result SHALL equal `Point(1.5, -2.0)`

#### Scenario: A rectangle

- **GIVEN** `Rect(80, 80, 1040, 640)`
- **WHEN** its JSON form is taken
- **THEN** it SHALL be `{"x": 80.0, "y": 80.0, "width": 1040.0, "height": 640.0}`

#### Scenario: A namespace and an identifier

- **GIVEN** `Namespace.Item` and `RuntimeId("mock://button/ok")`
- **WHEN** their JSON forms are taken and built back
- **THEN** the forms SHALL be `"item"` and `"mock://button/ok"`, and the results SHALL equal the originals

#### Scenario: A form that names nothing

- **GIVEN** the forms `{"x": 1.5}` for `Point` and `"nowhere"` for `Namespace`
- **WHEN** they are built back
- **THEN** each SHALL raise an exception that names what is missing or wrong

### Requirement: An evaluated attribute gives a JSON form with its owner as a part

`EvaluatedAttribute` SHALL define `__json_form__()`, which gives `{"namespace", "name", "value", "owner"}` with its value and its owner as they are, and the class method `__from_json_form__(form)`, which builds an attribute that compares and prints as that value and whose `owner()` is what the form holds for the owner.

#### Scenario: The name of a button

- **GIVEN** the `@Name` attribute of the button `OK` from the mock runtime
- **WHEN** its JSON form is taken
- **THEN** the form SHALL hold `"control"`, `"Name"`, `"OK"` and the node of the button as the owner

#### Scenario: Built back with a stand-in owner

- **GIVEN** that form with a stand-in object in place of the node
- **WHEN** it is built back with `EvaluatedAttribute.__from_json_form__`
- **THEN** the result SHALL equal `"OK"`, and `owner()` SHALL be the stand-in

### Requirement: Two nodes for the same element are equal

Two `UiNode` objects SHALL be equal when the same runtime produced them and they have the same, non-empty runtime id, and their hashes SHALL then be the same. A `UiNode` whose runtime id is empty SHALL be equal only to itself. Equality SHALL NOT ask the provider anything and SHALL NOT depend on whether the element still exists.

#### Scenario: Two queries of the same element

- **GIVEN** the mock runtime
- **WHEN** `//Button[@Name="OK"]` is evaluated twice
- **THEN** the two nodes SHALL be equal and have the same hash
- **AND** a set of both SHALL hold one node

#### Scenario: Different elements

- **GIVEN** the mock runtime
- **WHEN** the buttons `OK` and `Cancel` are evaluated
- **THEN** the two nodes SHALL NOT be equal

#### Scenario: The same element from two runtimes

- **GIVEN** two mock runtimes
- **WHEN** each evaluates `//Button[@Name="OK"]`
- **THEN** the two nodes SHALL NOT be equal, although their runtime ids are the same

#### Scenario: A node that is no longer valid

- **GIVEN** two nodes for the same window of a test application
- **WHEN** the application closes the window, so that both nodes are no longer valid
- **THEN** the two nodes SHALL still be equal
- **NOTE** Verified in an acceptance lane against a real provider; the mock keeps its nodes valid, also after `Runtime.shutdown()`.

#### Scenario: Equal elements in a suite

- **GIVEN** BareMetal with the mock
- **WHEN** a suite runs `${a}=    Wait Until Exists    //Button[@Name="OK"]`, the same for `${b}`, and `Should Be Equal    ${a}    ${b}`
- **THEN** the keyword SHALL pass

### Requirement: A node is a handle that copies as itself and does not pickle

`copy.copy` and `copy.deepcopy` of a `UiNode` SHALL give the same node. Pickling a `UiNode` SHALL fail with a `TypeError`, so that a pickler that keeps handles elsewhere, such as a remote library, can take it over.

#### Scenario: A dictionary that holds a node, copied in a suite

- **GIVEN** BareMetal with the mock, and a dictionary that holds an element from `Wait Until Exists`
- **WHEN** a suite copies it with `Copy Dictionary` and `deepcopy=True`
- **THEN** the copy SHALL hold the same node

#### Scenario: Pickling a node

- **GIVEN** a node of the mock runtime
- **WHEN** it is pickled
- **THEN** pickling SHALL fail with a `TypeError` that names `UiNode`

### Requirement: An evaluated attribute pickles as a value with its owner

An `EvaluatedAttribute` SHALL pickle as its namespace, name and value, and its owner as the object that the pickler makes of it. Unpickled, it SHALL compare, hash and print as its value, and `owner()` SHALL give what its owner became, whether a `UiNode` or another object.

#### Scenario: An attribute whose owner a pickler replaces

- **GIVEN** the `@Name` attribute of the button `OK` from the mock runtime, and a pickler that writes each `UiNode` as a persistent ID and reads it back as a stand-in object
- **WHEN** the attribute is pickled and unpickled with it
- **THEN** the result SHALL be equal to `"OK"`, `str()` of it SHALL be `OK`, and `owner()` SHALL be the stand-in object

#### Scenario: An attribute with a value type

- **GIVEN** the `@Bounds` attribute of the button `OK`, with the same pickler
- **WHEN** it is pickled and unpickled
- **THEN** its value SHALL be a `Rect` equal to the original bounds

#### Scenario: An attribute without such a pickler

- **GIVEN** the `@Name` attribute of the button `OK`
- **WHEN** it is pickled with a plain pickler
- **THEN** pickling SHALL fail with a `TypeError` that names `UiNode`

### Requirement: Node iterators can be used and dropped in any thread

The iterators of `UiNode.children()` and `UiNode.attributes()` SHALL work when another thread than the one that made them advances or drops them. `Runtime.evaluate_iter()` SHALL keep its iterator bound to the thread that made it.

#### Scenario: Children in another thread

- **GIVEN** a list node of the mock runtime, whose `children()` iterator a worker thread made
- **WHEN** the main thread takes all items from it and drops it
- **THEN** it SHALL give the four list items, and no panic and no `RuntimeError` SHALL occur

#### Scenario: Attributes dropped in another thread

- **GIVEN** an `attributes()` iterator that a worker thread made and did not finish
- **WHEN** the main thread drops it and runs the garbage collector
- **THEN** no `RuntimeError` SHALL occur

### Requirement: BareMetal's element references are handles

`copy.copy` and `copy.deepcopy` of a `UiNodeDescriptor` SHALL give the same descriptor, and pickling one SHALL fail with a `TypeError` that names `UiNodeDescriptor`, whether it holds a selector, a captured element or both.

#### Scenario: The root that Set Root returns

- **GIVEN** BareMetal with the mock, a root set with `Set Root    //Window[@Name="Operations Console"]`, and the descriptor that `Set Root    ${None}` returns
- **WHEN** it is copied with `copy.deepcopy`, and then pickled
- **THEN** the copy SHALL be the same descriptor
- **AND** pickling SHALL fail with a `TypeError` that names `UiNodeDescriptor`

#### Scenario: Restoring a root held in a copied dictionary

- **GIVEN** BareMetal with the mock, and a dictionary that holds the descriptor that `Set Root` returned
- **WHEN** a suite copies the dictionary with `Copy Dictionary` and `deepcopy=True`, and passes the copy's descriptor to `Set Root`
- **THEN** relative selectors SHALL resolve inside the root that the descriptor names
