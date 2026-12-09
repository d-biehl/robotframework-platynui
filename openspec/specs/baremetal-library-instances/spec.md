# baremetal-library-instances Specification

## Purpose
What a `BareMetal` library import owns privately. `Set Root` and `Set Query Settings`
stored their state in single, globally named Robot Framework variables, so a suite that
imports the library more than once — which the repo's own acceptance suites do — had one
import silently governing every other import's root and timeouts.

Scoped state is now private per instance. The scope names are Robot Framework's own
(`LOCAL`/`TEST`/`TASK`/`SUITE`/`SUITES`/`GLOBAL`), so the ladder a user already knows from
`Set Suite Variable` and `VAR` carries over rather than inventing a parallel vocabulary.
A root that pins a captured element is refused at the cross-suite scopes: the element
belongs to one runtime, and a suite receiving it could not tell where it came from when
the lookup later failed.

## Requirements
### Requirement: Scoped library state is private to each library instance

State that `Set Root` and `Set Query Settings` store in Robot Framework variables SHALL be private to the library import that set it. The library SHALL derive the variable name from the name the calling instance is registered under in the current Robot Framework namespace.

#### Scenario: A root set by one import does not reach another

- **WHEN** a suite imports the library twice under different aliases and one alias runs `Set Root` at any scope
- **THEN** a relative selector evaluated through the other alias SHALL resolve against the desktop, not against the first alias's root

#### Scenario: Query settings do not reach another import

- **WHEN** one aliased import runs `Set Query Settings {'timeout': 60} scope=SUITE`
- **THEN** the effective timeout of the other import SHALL remain its own import-time default

### Requirement: The variable names follow the name an import is registered under

The default (unaliased) import SHALL keep the documented names `${PLATYNUI_ROOT_DESCRIPTOR}` and `${PLATYNUI_QUERY_SETTINGS}`; any other registered name SHALL yield those names with a `_<NAME>` suffix, where `<NAME>` is the registered name uppercased with every character outside `[A-Z0-9_]` replaced by `_`. When there is no execution context to resolve a name from, the unsuffixed names SHALL be used.

#### Scenario: The default import keeps the documented variable name

- **WHEN** the library is imported without an alias and `Set Root` is called
- **THEN** the root SHALL be stored in `${PLATYNUI_ROOT_DESCRIPTOR}` and the settings in `${PLATYNUI_QUERY_SETTINGS}`

#### Scenario: An aliased import uses a normalized suffix

- **WHEN** the library is imported `AS BM` and `Set Root` is called
- **THEN** the root SHALL be stored in `${PLATYNUI_ROOT_DESCRIPTOR_BM}`

### Requirement: The scope names are Robot Framework's own

`Set Root` and `Set Query Settings` SHALL accept the scope names Robot Framework's `VAR` syntax accepts, with the same meanings, and SHALL store the value through the corresponding `VariableScopes` setter: `LOCAL`, `TEST` (alias `TASK`), `SUITE`, `SUITES` and `GLOBAL`. `SUITE` SHALL NOT reach the suites below it, matching Robot Framework's own suite variables; `SUITES` is the explicit opt-in that does, so a directory's `__init__.robot` can pin the context once for every suite it contains.

#### Scenario: A suite-scoped root stops at its suite

- **WHEN** a directory's `__init__.robot` runs `Set Root … scope=SUITE` and a child suite that imports the library under the same name runs a relative selector
- **THEN** the selector SHALL resolve against the desktop, not against the parent suite's root

#### Scenario: A SUITES-scoped root reaches the suites below

- **WHEN** a directory's `__init__.robot` runs `Set Root … scope=SUITES` and a child suite that imports the library under the same name runs a relative selector
- **THEN** the selector SHALL resolve against that root, evaluated on the child suite's own runtime

#### Scenario: TASK is accepted wherever TEST is

- **WHEN** a root is set with `scope=TASK`
- **THEN** it SHALL apply exactly as `scope=TEST` does

#### Scenario: A global root applies beyond its suite

- **WHEN** a selector root is set with `scope=GLOBAL`
- **THEN** it SHALL apply to subsequent suites of the same run until it is reset

### Requirement: A root that pins an element cannot cross a suite boundary

Setting a root that pins an element at `SUITES` or `GLOBAL` SHALL fail with an error explaining that the element belongs to one runtime, and SHALL leave the previously stored root untouched. The check SHALL cover the root's whole parent chain, since a selector root may drill into a captured element. At `LOCAL`, `TEST` and `SUITE` a pinned root SHALL remain allowed, because those scopes never leave the instance that set it.

#### Scenario: A capture is refused at the cross-suite scopes

- **WHEN** an element captured from a query is passed to `Set Root` with `scope=SUITES` or `scope=GLOBAL`
- **THEN** the keyword SHALL fail, naming the element's runtime and pointing to using a selector, and no root SHALL have been stored

#### Scenario: A capture stays usable within its suite

- **WHEN** the same captured element is passed to `Set Root` with `scope=SUITE`
- **THEN** relative selectors in that suite SHALL resolve against it
