# test-app-blueprint Specification

## Purpose

PlatynUI maintains a fixture technology matrix — one fixture app per UI technology (egui, Qt Widgets, Qt Quick/QML, Swing, SWT, JavaFX, later WPF/Avalonia/Win32) — because toolkits implement accessibility differently and the semantic keyword layer ships per-technology proxies that must be proven against each of them. This blueprint is the contract every fixture app implements: a tiered control catalog under canonical names, name-based action observables, a common CLI contract, shared catalog acceptance-suite conventions, and an optional custom-controls chapter. The developer-facing description lives in `dev-docs/testing-strategy.md` §5.1; this spec is the acceptance-criteria form of the same contract — keep both in sync when the blueprint evolves.

The catalog covers every standard-role family of the semantic layer's v1 set (`python-library-design.md` §5a.2). It leaves two kinds of deliberate gaps: role variants whose patterns a catalog control already exercises (Link → button, ToggleButton → checkbox, PasswordBox → text field, Spinner → slider), and scrolling surfaces (ScrollBar / the `Scrollable` pattern, deferred post-Phase-4 in the library design).

What the catalog suites share across technologies is the contract — control names, observables, and the test set — not keyword code. Their test bodies call the platform library directly because first-instance experience showed the flows are 3–5 lines each, and a keyword named like its test only hides them.

## Requirements

### Requirement: Tiered control catalog
The blueprint SHALL define a control catalog in two tiers. The **core tier** is mandatory for every conforming fixture app and SHALL contain: a main window, a push button with a click-counter observable, a status label, a last-action label (see *Menu and dialog actions report on the last-action label*), a checkbox, a group box titled with its canonical name that groups a radio-button group (two buttons), a single-line text field, and a multi-line text area.

#### Scenario: Core tier enumerable on a conforming fixture
- **GIVEN** a fixture app that declares blueprint conformance is running
- **WHEN** the platform provider walks the accessibility tree under the fixture's main window (real-provider verification)
- **THEN** every core-tier control is found under its canonical name, and no interactive control reports an empty or duplicate accessible name

### Requirement: The core tier includes display, collection, menu and dialog controls
The core tier SHALL also contain: a static label, a plain static text, an image, a combo box with fixed items, a list with fixed items, a tree with nested nodes (at least three levels), a menu bar with three menus (one carrying items only, one carrying items plus a nested submenu, one minimal), a context menu with items and a nested submenu, a modeless dialog, and a modal dialog (opened via `--open-modal`).

#### Scenario: Tree spans three levels
- **GIVEN** a conforming fixture is running with `tree-node-a` collapsed
- **WHEN** `tree-node-a` and then `tree-node-a-1` are expanded by a double-click
- **THEN** first the child `tree-node-a-1` and then the grandchild `tree-node-a-1-i` are shown below `tree-basic`
- **NOTE:** Checked by `Expanding Tree Nodes Reveals Descendants` in `tests/acceptance/qml/catalog.robot` and the other catalog suites, against real providers. GTK 2 keeps collapsed rows on the tree out of view, so its suite checks that the rows come into view.

#### Scenario: Menu bar and context menu each reach a nested submenu
- **GIVEN** a conforming fixture is running with no menu open
- **WHEN** `menu-edit`, its submenu `menu-edit-more` and the item `menu-edit-sub-one` are clicked in turn, and likewise `ctx-more` and `ctx-sub-alpha` in the context menu opened by a secondary click on `label-basic`
- **THEN** `last-action-menu-edit-sub-one` and `last-action-ctx-sub-alpha` become resolvable, each after its own activation
- **NOTE:** Checked by `Activating A Menu Bar Submenu Item Updates The Last Action` and `Activating A Context Submenu Item Updates The Last Action` in `tests/acceptance/qml/catalog.robot` and the other catalog suites, against real providers.

### Requirement: A core-tier omission is declared as a documented limitation
Core-tier omissions SHALL be declared as documented limitations (see *A technology limitation surfaces as a documented skip*), not silently absent.

#### Scenario: Omitted core behavior is declared in the fixture README
- **GIVEN** a conforming fixture whose bridge cannot show a core-tier behavior (e.g. GTK 3, where no common attribute shows whether the combo box's list is open)
- **WHEN** its catalog suite runs
- **THEN** the test of that behavior is skipped with a message that names the limitation and the fixture README, and that README declares the limitation
- **NOTE:** Checked by `Opening The Combo Box Reveals Its Items` in `tests/acceptance/gtk3/catalog.robot`, which skips with a pointer to `apps/test-app-gtk3/README.md`, where the limitation is declared.

### Requirement: A deliberate catalog gap is closed under a new canonical name
When the catalog later closes one of its deliberate gaps — a role variant whose patterns a catalog control already exercises, or a scrolling surface (see Purpose) — it SHALL add a control under a new canonical name, per the no-rename rule of *Catalog names stay stable*.

#### Scenario: Closing a gap adds a new name
- **GIVEN** the catalog leaves out links deliberately, because `button-basic` already exercises their patterns
- **WHEN** a later blueprint revision adds a link control to close that gap
- **THEN** the link carries a new canonical name, and `button-basic` keeps its name and stays the catalog's push button
- **NOTE:** No test yet.

### Requirement: Extended-tier controls are optional and adopted incrementally
The **extended tier** SHALL contain: a table/grid with fixed rows and cells, a slider (writable value), a progress bar (read-only value), and a tab control with at least two tabs. A fixture MAY adopt extended-tier controls incrementally.

#### Scenario: Extended tier is optional but named identically when present
- **WHEN** a fixture implements an extended-tier control (e.g. the table)
- **THEN** the control and its items carry the canonical extended-tier names, identical across all technologies that implement it

### Requirement: Canonical control names
The catalog controls SHALL carry the same kebab-case accessible names in every technology, so one locator set drives all fixtures. The requirements that follow list the canonical names by control family.

#### Scenario: Same locator resolves on two technologies
- **GIVEN** two conforming fixture apps of different technologies are each running
- **WHEN** the same name-based locator (e.g. for `list-item-3`) is resolved against each app's tree
- **THEN** it resolves to the corresponding control in both apps without technology-specific adjustments

#### Scenario: Name verified against the real tree before encoding
- **WHEN** a fixture implementation maps a canonical name onto a technology's accessibility API
- **THEN** the surfaced `@Name` is verified against the running app through a real provider (Inspector or `Get Attribute Value`) before the acceptance suite encodes it, per the testing strategy's verify-against-reality rule

### Requirement: Basic controls have canonical names
The canonical names of the basic controls SHALL be: `main-window`, `button-basic`, `status-label` (surfacing as `status-label-clicks-<n>`), the last-action label (surfacing as `last-action-<ident>`, initially `last-action-none`), `checkbox-basic`, `groupbox-basic` (grouping `radio-first` / `radio-second`), `textfield-basic`, `textarea-basic`, `label-basic`, `text-basic`, `image-basic`.

#### Scenario: Basic controls resolve by canonical name
- **GIVEN** a conforming fixture is running untouched
- **WHEN** the catalog suite enumerates the idle catalog
- **THEN** `button-basic`, `status-label-clicks-0`, `last-action-none`, `checkbox-basic`, `groupbox-basic`, `radio-first`, `radio-second`, `textfield-basic`, `textarea-basic`, `label-basic`, `text-basic` and `image-basic` resolve by their canonical `@Name`
- **NOTE:** Checked by `Core Catalog Controls Are Enumerable` in `tests/acceptance/qml/catalog.robot` and the other catalog suites, against real providers; the GTK 2, GTK 3 and GTK 4 suites also check that the radio buttons are inside `groupbox-basic` (`The Radio Buttons Are Inside The Group`). `main-window` has no test, because these fixtures match their main window by its launch title (see *A window named by its title is matched by the launch configuration*).

### Requirement: Collections and their items have canonical names
The canonical names of the collection controls SHALL be: `combobox-basic` (items `combo-item-1` … `combo-item-3`), `list-basic` (items `list-item-1` … `list-item-5`), `tree-basic` (roots `tree-node-a` / `tree-node-b`, children `tree-node-a-1` / `tree-node-a-2`, grandchild `tree-node-a-1-i`).

#### Scenario: Collection items resolve by canonical name
- **GIVEN** a conforming fixture is running, its combo box closed and its tree collapsed
- **WHEN** the catalog suite looks up the list and the tree, then opens `combobox-basic`
- **THEN** `list-basic` with `list-item-1` … `list-item-5` and `tree-basic` with `tree-node-a` and `tree-node-b` resolve by their canonical `@Name`, and the open combo box shows `combo-item-2`
- **NOTE:** Checked by `Core Catalog Controls Are Enumerable` and `Opening The Combo Box Reveals Its Items` in `tests/acceptance/qml/catalog.robot` and the other catalog suites, against real providers; the GTK 3 suite skips the combo-box test as a documented limitation. The deeper tree names are checked by `Expanding Tree Nodes Reveals Descendants` (scenario *Tree spans three levels*).

### Requirement: Menus and their items have canonical names
The canonical names of the menus SHALL be: menu bar `main-menubar` with menus `menu-file` (items `menu-file-new`, `menu-file-open`, `menu-file-quit`), `menu-edit` (items `menu-edit-undo`, `menu-edit-redo`; submenu `menu-edit-more` with `menu-edit-sub-one`, `menu-edit-sub-two`), and `menu-help` (item `menu-help-about`); context menu `context-menu` (items `ctx-cut`, `ctx-copy`, `ctx-paste`; submenu `ctx-more` with `ctx-sub-alpha`, `ctx-sub-beta`).

#### Scenario: Menu items resolve by canonical name
- **GIVEN** a conforming fixture is running with no menu open
- **WHEN** the catalog suite looks up the menu bar, then opens the context menu by a secondary click on `label-basic` and clicks `ctx-copy`
- **THEN** `main-menubar`, `menu-file`, `menu-edit` and `menu-help` resolve by their canonical `@Name`, `ctx-copy` is found in the open context menu, and its activation reports `last-action-ctx-copy`
- **NOTE:** Checked by `Core Catalog Controls Are Enumerable` and `Activating A Context Menu Item Updates The Last Action` in `tests/acceptance/qml/catalog.robot` and the other catalog suites, against real providers. `menu-file-new`, `menu-edit-more`, `menu-edit-sub-one`, `ctx-more` and `ctx-sub-alpha` are clicked by the menu activation tests of the same suites.

### Requirement: Dialogs and their contents have canonical names
The canonical names of the dialogs SHALL be: `dialog-modeless` / `dialog-modal` (each containing `<dialog-ident>-button` and `<dialog-ident>-label`).

#### Scenario: Dialog contents resolve by canonical name
- **WHEN** the catalog suite looks up the modeless dialog on its fixture instance, and the modal suite the modal dialog on an instance started with `--open-modal`
- **THEN** `dialog-modeless` with `dialog-modeless-label` and `dialog-modeless-button`, and `dialog-modal` with `dialog-modal-label` and `dialog-modal-button`, resolve by their canonical `@Name`
- **NOTE:** Checked by `Core Catalog Controls Are Enumerable` in `tests/acceptance/qml/catalog.robot` and `Modal Dialog Is Present Without Interaction` in `tests/acceptance/qml/modal.robot`, and by the same tests of the GTK 2, GTK 3 and GTK 4 suites, against real providers.

### Requirement: Extended-tier controls have canonical names
The canonical names of the extended-tier controls SHALL be: `table-basic` (cells `table-cell-<row>-<col>`, 1-based), `slider-basic`, `progress-basic`, `tabs-basic` (tabs `tab-one` / `tab-two`).

#### Scenario: Extended-tier names resolve where implemented
- **GIVEN** a conforming fixture that implements the slider, the progress bar and the tab control is running
- **WHEN** the catalog suite enumerates the idle catalog
- **THEN** `slider-basic`, `progress-basic`, `tabs-basic`, `tab-one` and `tab-two` resolve by their canonical `@Name`
- **NOTE:** Checked by `Core Catalog Controls Are Enumerable` in `tests/acceptance/gtk2/catalog.robot`, `tests/acceptance/gtk3/catalog.robot` and `tests/acceptance/gtk4/catalog.robot`, against real providers. The table names have no test yet.

### Requirement: Catalog names stay stable
Names SHALL be stable: later additions to a fixture SHALL NOT rename or repurpose existing catalog names.

#### Scenario: Additions keep the core names
- **GIVEN** a conforming fixture that has added extended-tier controls to its core tier is running
- **WHEN** the catalog suite enumerates the idle catalog
- **THEN** every core-tier name of the idle catalog still resolves, next to the added extended-tier names
- **NOTE:** Checked by `Core Catalog Controls Are Enumerable` in the GTK 2, GTK 3 and GTK 4 catalog suites, which list the core-tier and the extended-tier names together. A repurposed name that still resolves is not caught.

### Requirement: The accessible name is the locator contract
The accessible name is the locator contract — fixtures SHALL NOT rely on technology-private IDs (AutomationId, objectName) for catalog addressing, and shared catalog locators SHALL address controls by `@Name` alone (names are pairwise-unique app-wide; roles differ across bridges and are not part of the shared contract).

#### Scenario: Name locator resolves whatever role the bridge reports
- **GIVEN** `tree-basic` surfaces as a `Group` with `ListItem` rows on Qt Quick under UI Automation (a `Filler` under AT-SPI), and as a `TreeTable` with `TableCell` rows on GTK 2
- **WHEN** each catalog suite addresses a row by `@Name` alone with a role wildcard, e.g. `.//*[@Name="tree-node-a"]`, and no technology-private ID
- **THEN** the locator resolves on both technologies, and a double-click on it expands the row
- **NOTE:** Checked by `Expanding Tree Nodes Reveals Descendants` in `tests/acceptance/qml/catalog.robot` and `tests/acceptance/gtk2/catalog.robot`, against real providers; the roles are the verified facts in `apps/test-app-qml/README.md` and `apps/test-app-gtk2/README.md`.

### Requirement: A window named by its title is matched by the launch configuration
Where a technology derives a **window's** accessible name from its title and the name cannot be set independently (verified reality on Qt Quick, where `Accessible` does not attach to windows), the main window SHALL be matched via the launch configuration's window matching instead of the `main-window` name, and child windows SHALL carry their canonical name as their title so it still surfaces as `@Name`.

#### Scenario: Window naming falls back to launch configuration
- **GIVEN** a technology whose bridge reports a window's title as its accessible name and offers no independent window name
- **WHEN** the catalog suite locates the main window
- **THEN** it matches via the launch configuration (title/app id/process pinning), the fixture README documents the deviation, and dialog child windows still resolve by their canonical names (used as titles)

### Requirement: Name-based action observables
Every catalog action SHALL have an effect observable in the accessibility tree by name or text, never by screenshot. Activating `button-basic` updates `status-label` so its text and accessible name end with `clicks-<n>` (n = total clicks). State-bearing controls (checkbox, radio, list/tree selection, expansion, slider value) SHALL expose their state as provider read attributes; where a bridge omits a required state, the fixture SHALL add a name-based observable and document the deviation.

#### Scenario: Click counter accumulates
- **WHEN** `button-basic` is activated twice
- **THEN** `status-label`'s text and accessible name end with `clicks-2`

### Requirement: Menu and dialog actions report on the last-action label
Activating a menu, context-menu, or submenu item or a dialog's `<dialog-ident>-button` updates the always-visible **last-action label**, whose text and accessible name are `last-action-<ident>` of the last activated action (`last-action-none` before the first activation). Controls SHALL NOT change their own accessible names on activation — canonical names are stable, and the report is observable without reopening a popup.

#### Scenario: Menu activation observable
- **WHEN** the menu item `menu-file-new` is activated via the fixture's real UI
- **THEN** an element named `last-action-menu-file-new` is resolvable in the tree — without reopening the menu — proving activation rather than hover or hit-test

#### Scenario: Dialog click lands inside the dialog
- **WHEN** `dialog-modeless-button` is clicked at its reported bounds
- **THEN** `last-action-dialog-modeless-button` is resolvable, proving the pointer action landed inside the dialog and not in the window below

### Requirement: Fixture CLI contract
Every fixture app SHALL support `--title <text>` (main-window title, default `PlatynUI <Technology> TestApp`) and `--auto-close <seconds>` (self-terminate for CI; 0 or absent = never). Unknown arguments SHALL fail with a usage message and a non-zero exit code. Fixtures MAY add technology-specific flags (e.g. `--app-id` where the platform matches windows by application id, `--log-level`, popup-mode switches), but defaults SHALL always produce the conforming catalog under the canonical names.

#### Scenario: Title and auto-close honored
- **WHEN** a fixture starts with `--title "Catalog Fixture" --auto-close 5`
- **THEN** the main window's title is "Catalog Fixture" and the process exits with code 0 no later than a few seconds after the 5-second deadline without user interaction

#### Scenario: Unknown argument fails fast
- **WHEN** a fixture starts with `--bogus`
- **THEN** it prints a usage message naming the unknown argument and exits with a non-zero code

### Requirement: The modal dialog can be opened at startup
Every fixture app SHALL support `--open-modal`, which additionally opens `dialog-modal` at startup so no pointer interaction is needed to reach modal state.

#### Scenario: Modal state reachable without interaction
- **WHEN** a fixture starts with `--open-modal`
- **THEN** `dialog-modal` and its contents are present in the tree without any prior pointer or keyboard input, with modal state exposed where the technology's bridge surfaces it — where it does not (verified reality for Qt Quick's in-scene `Dialog` on UIA, which carries no window pattern), the documented-deviation rule of the observables requirement applies and presence + interactability are the asserted facts

### Requirement: Shared catalog acceptance suite
The catalog acceptance tests SHALL form one canonical test set, defined by this spec and the blueprint chapter of the testing strategy. Each technology SHALL implement it as a **self-contained** suite `tests/acceptance/<tech>/catalog.robot`.

#### Scenario: New technology onboards by replicating the canonical test set
- **WHEN** a new conforming fixture adds its `catalog.robot` carrying the canonical test set plus its launch configuration
- **THEN** the same test names, canonical-name locators, and observables drive it, and failures indicate real behavioral differences of that technology, not suite adaptation gaps

### Requirement: Catalog tests call the platform library directly
Catalog test bodies SHALL be written directly against the platform library, with no wrapper-keyword layer between a test and the library.

#### Scenario: Test body drives the fixture through library keywords
- **GIVEN** a conforming fixture is running under its catalog suite
- **WHEN** the catalog test of the click counter runs
- **THEN** its body clicks `button-basic` and waits for `status-label-clicks-1` and then `status-label-clicks-2` with the platform library's own keywords (`Pointer Click`, `Wait Until Exists`), through no keyword of the suite
- **NOTE:** Shown by `Clicking The Catalog Button Updates The Click Counter` in `tests/acceptance/qml/catalog.robot` and the other catalog suites. That no test body goes through a suite keyword is kept by review, not by an automated check.

### Requirement: Catalog tests address controls relative to the pinned fixture instance
Catalog tests SHALL address controls exclusively by canonical name, with locators relative to the fixture instance that the suite's launcher pins as the query root.

#### Scenario: Relative locator resolves inside the pinned instance
- **GIVEN** the suite setup has started the fixture and pinned its application node, matched by the started process id, as the suite's query root
- **WHEN** a test addresses `button-basic` with the relative locator `.//*[@Name="button-basic"]`
- **THEN** the locator resolves inside that fixture instance, without naming its window or its process
- **NOTE:** Checked by every test of `tests/acceptance/qml/catalog.robot` and the other catalog suites, against real providers; their launchers in `tests/acceptance/<tech>/resources/` pin the instance with `Set Root`.

### Requirement: Catalog suites take their launch configuration from environment variables
A catalog suite's launch configuration SHALL come from `PLATYNUI_TEST_APP_<TECH>_*` environment variables; there SHALL be no per-technology variable files.

#### Scenario: Fixture launched from environment variables
- **GIVEN** the session sets the technology's `PLATYNUI_TEST_APP_<TECH>_*` variables (e.g. `PLATYNUI_TEST_APP_QML_PYTHON` and `PLATYNUI_TEST_APP_QML_MAIN`, or `PLATYNUI_TEST_APP_GTK2_BIN`)
- **WHEN** the catalog suite runs with no variable file
- **THEN** its suite setup launches the fixture from those variables
- **NOTE:** Exercised by every acceptance lane run: `scripts/platynui-robot-session.sh`, `scripts/platynui-rhel8-session.sh` and the `test-acceptance-windows` recipe set the variables, and the launchers in `tests/acceptance/<tech>/resources/` read them.

### Requirement: A technology limitation surfaces as a documented skip
A technology limitation SHALL surface as an explicitly skipped or platform-scoped test whose skip message or tag names the limitation and where it is tracked — a conforming fixture never silently omits a core-tier test.

#### Scenario: Known limitation is a documented skip
- **WHEN** a technology cannot satisfy a core catalog behavior (e.g. its bridge exposes no modal state)
- **THEN** the corresponding test is skipped or platform-scoped with the limitation and its tracking location named, and the remaining catalog tests still run

### Requirement: Custom-controls chapter (optional)
A fixture MAY implement the custom-controls chapter to probe the lower bound of what default proxies can drive on hand-built widgets: at least one self-drawn activatable control (`custom-button`) with manually wired accessibility (explicit role, name, and action observability equivalent to `button-basic` with counter label `custom-status-label`). An implemented chapter's names and observables SHALL follow the same canonical scheme so its tests are shared across technologies that implement it.

#### Scenario: Custom control drivable like a native one
- **WHEN** `custom-button` is activated twice via pointer input
- **THEN** `custom-status-label`'s text and accessible name end with `clicks-2`

### Requirement: The custom-controls chapter includes a non-exposed negative case
A fixture that implements the custom-controls chapter SHALL also include one deliberately non-exposed drawn element, documented in the fixture README, as a negative case.

#### Scenario: Non-exposed element is honestly absent
- **WHEN** the accessibility tree of a fixture implementing the chapter is searched for the documented non-exposed element
- **THEN** the element is not resolvable (or carries no actionable pattern), and the suite asserts that absence as the expected lower-bound behavior
