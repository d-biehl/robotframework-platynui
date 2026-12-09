# java-provider Specification

## Purpose

The `java-provider` capability is the single place Java applications enter PlatynUI's tree. Java is reached through more than one channel — the Java Access Bridge for Swing/AWT on Windows, an in-JVM agent for the toolkits and platforms native accessibility does not cover — and those channels do not reach the same windows. Exactly one provider is registered for all of them, and a channel is a **backend** of it: the provider routes each Java top-level window to the backend that can serve it, and backend nodes reach the runtime unwrapped, so `@Technology`, patterns and node validity stay the backend's own answers.

The single-claimant shape is the point. Because there is only ever one Java claimant, window claims stay a boolean question ("is someone else representing this window?") instead of becoming rank-based ownership between competing Java providers: gaining a backend changes which backend *serves* a window, never who *claims* it, so no registry protocol and no generic consumer is affected. A Java window that no backend reaches is deliberately left unclaimed and served by the platform's native provider rather than claimed and shown empty — and the provider says why, through the shared enablement diagnostic, because only it knows whether some other backend got there.
## Requirements
### Requirement: Single Java provider with toolkit backends
The system SHALL register exactly one Java UiTree provider (`provider-java`), which routes each claimed Java top-level window to a toolkit backend; backends serve trees, patterns and diagnostics under their own `@Technology` value. Window claims SHALL be boolean, so a window appears exactly once in the tree: adding or enabling a backend changes which backend serves a window, never the claim semantics.

#### Scenario: The JAB backend serves the Swing fixture
- **WHEN** the Swing fixture runs with the bridge enabled and the desktop is enumerated
- **THEN** the fixture window appears exactly once with `@Technology = "JAB"`, and the JAB acceptance suites pass against it

### Requirement: A missing or disabled backend is inert
A missing or disabled backend SHALL be inert (no nodes, no failures), and runtime construction MUST NOT fail because of backend availability.

#### Scenario: Umbrella kill switch
- **WHEN** `providers.java.enabled` is `false`
- **THEN** no Java provider is active, no backend loads anything, and Java windows are served by the platform's native provider (UIA shell on Windows)

#### Scenario: Backend kill switch
- **WHEN** `providers.java.jab.enabled` is `false`
- **THEN** the JAB backend performs no DLL loading and contributes no nodes, while the umbrella and other backends are unaffected

### Requirement: A Java window is claimed exactly when a backend can serve it
A window SHALL be claimed exactly when one of the available backends can serve it — backends do not all cover the same windows, so a Java window no backend can serve SHALL be left to the platform's native provider rather than claimed and served empty.

#### Scenario: A Java window no backend can serve is left alone
- **WHEN** a JVM-backed window that JAB cannot serve is enumerated and no other backend is available for it (an SWT or JavaFX window with no agent)
- **THEN** the Java provider does not claim it, and it is served by the platform's native provider

### Requirement: Agent-backed Java UI tree
The Java provider SHALL surface the UI tree of a Java application through an **agent backend**: an agent running inside the target JVM (delivered and injected per the `java-agent` capability), whose element model is mapped onto PlatynUI `UiNode`s with normalized roles/namespaces, `native:*` attributes, and the applicable interaction patterns — so a Java app is queried with the same XPath and appears in the same Inspector/picker as any other provider.

#### Scenario: A Swing table cell has full fidelity through the agent
- **WHEN** a `JTable` data cell is inspected via the agent backend
- **THEN** the cell node has its correct name, bounds, and selection state, and a stable identity-based `RuntimeId` (unlike the JAB renderer-alias)
- **NOTE:** Real provider only: requires a JVM with the agent loaded; runs in an acceptance lane against the fixture.

### Requirement: The agent backend serves Swing/AWT and stays toolkit- and platform-neutral
The agent backend SHALL support Swing/AWT; the client, mapping layer and backend routing SHALL be toolkit-neutral so further toolkit adapters (JavaFX, SWT) can be added without a protocol or routing break. The backend SHALL be platform-neutral (one implementation for Windows/Linux/macOS).

#### Scenario: A running Swing application is served without launch changes
- **WHEN** a Swing application that was started by its own script, with no PlatynUI arguments, is queried while the agent package is installed
- **THEN** its tree is served through the agent backend, without the application having been restarted
- **NOTE:** Real provider only: requires a JVM with the agent loaded; runs in an acceptance lane against the fixture.

### Requirement: The agent's tree covers the JVM's whole UI, however the application was launched
The agent backend's tree SHALL cover the JVM's **whole** UI, however the application was launched into it. A JVM's top-level windows are not necessarily reachable from any one thread: AWT partitions them per `AppContext`, and the Java Web Start and applet runtimes give each application one of their own, so a window list read from the agent's own threads is empty for exactly the applications the agent exists to reach. Window enumeration SHALL therefore span every toolkit world in the JVM.

#### Scenario: A Web Start application is served like any other
- **WHEN** a Swing application launched through Java Web Start — sandboxed by its runtime and running in its own `AppContext` — is enumerated while the agent package is installed
- **THEN** its window appears under the desktop with the agent backend's `@Technology`, its tree is readable to the same depth and fidelity as the same application launched directly, and it is claimed once
- **NOTE:** Real provider only: requires a JVM with the agent loaded; runs in an acceptance lane against the fixture.

### Requirement: The launching runtime's windows are not part of the application's tree
Windows belonging to the runtime that launched the application (splash screens, download dialogs, shared owner frames) SHALL be excluded from the agent backend's tree by the same showing/visibility rules that already apply — the launcher's furniture is not part of the application's tree.

#### Scenario: The launcher's own windows are not part of the application
- **WHEN** a Web Start application is enumerated while its runtime's splash and download windows exist in the same JVM
- **THEN** only the application's own showing windows appear in the tree, and no invisible owner or launcher window is surfaced as a top-level node
- **NOTE:** Real provider only: requires a JVM with the agent loaded; runs in an acceptance lane against the fixture.

### Requirement: Node validity is answered, not assumed
Agent-served nodes SHALL report their validity: a node SHALL be valid only while its element is live in the target JVM and attached to a showing window, and invalid once the element is gone, detached, its window closed, or the JVM ended. When the agent is unreachable or degraded, validity SHALL be reported as invalid rather than assumed, so consumers holding a node (notably the Robot Framework library's scoped root, reused while it reports valid) re-resolve instead of pinning a dead element.

#### Scenario: A pinned root survives its window closing and reopening
- **WHEN** a scoped root is pinned to an agent-served element and that element's window is closed and reopened
- **THEN** the node reports invalid while gone, and the root is resolved again against the new window instead of staying bound to the dead element

#### Scenario: A vanished JVM does not leave valid nodes
- **WHEN** the target JVM ends while a consumer still holds one of its nodes
- **THEN** the node reports invalid (never valid-by-default), and no call blocks beyond the deadline margin

### Requirement: Automatic, keyword-free backend selection
Backend selection SHALL be automatic, keyword-free, internal to the provider and **without effect on the boolean `window_claims` semantics**: a JVM window is served by the agent backend exactly when its JVM has an agent, detected from the **agent's own handshake rendezvous**, not a platform Java classifier that some platforms lack. When an agent appears in a running JVM, the serving backend SHALL switch without re-claiming: on the *same* pass if that pass injected it, otherwise on the next.

#### Scenario: Agent backend preferred over JAB for the same window
- **WHEN** a Swing window's JVM has the agent loaded and the JAB bridge is also enabled
- **THEN** the window resolves through the agent backend (higher fidelity), and exactly one representation appears (one Java claim, one tree)

#### Scenario: An unresponsive agent does not hang the runtime
- **WHEN** an agent stops responding
- **THEN** agent calls return within the deadline margin as errors, the vm is marked degraded, and a concurrent query via another provider completes normally

#### Scenario: An agent that answers again is usable again
- **WHEN** a JVM that stopped answering resumes
- **THEN** the provider serves its nodes again without the runtime being restarted — a call abandoned at its deadline SHALL NOT leave the connection permanently unusable

### Requirement: A JVM without an agent is served by JAB or the native provider
A Java JVM with no agent SHALL be served by the JAB backend (Windows) or the platform's native provider (elsewhere).

#### Scenario: No agent falls back to the JAB backend
- **WHEN** a Swing window's JVM has no agent
- **THEN** the window is served by the JAB backend (Windows)

### Requirement: Automatic attachment to detected JVMs, on by default
When a Java window's JVM has no agent, the provider SHALL attach one automatically, with no keyword or per-application call — attaching to a running application is the normal path, not an exception. `providers.java.agent.auto_attach` SHALL govern this, defaulting to **on**; the deliberate consent is installing the agent package, not this flag. Set to `false`, it SHALL limit the agent to JVMs launched with `-javaagent`, leaving agent-less JVMs to the JAB backend or the platform's native provider.

#### Scenario: An already-running application is attached automatically
- **WHEN** a Swing application that was started by its own script is enumerated and its JVM carries no agent
- **THEN** the agent is injected into that JVM and the window is served through the agent backend **in that same enumeration**, with no keyword called and no restart — a consumer never sees the weaker backend for a window that is about to be taken over

#### Scenario: Automatic attachment can be switched off
- **WHEN** `providers.java.agent.auto_attach` is `false` and an agent-less Swing JVM is detected
- **THEN** no injection occurs, the window is served by the JAB backend, and the diagnostic names the agent as an available option

### Requirement: Tabular content served by the agent is structured by row
An agent-served table SHALL place its cells beneath **row** nodes rather than directly beneath the table, so a row is addressable in its own right.

The row level SHALL come from the toolkit's own model, not the accessibility view, which for Swing offers only the flat list of cells the earlier shape came from. This aligns the Java tree with the other providers' tabular content, and the alignment is the point: a table should not have a different shape merely because of which technology reads it.

#### Scenario: A table's children are its rows
- **WHEN** a Swing table with four rows and three columns is enumerated through the agent backend
- **THEN** the table node has four children, each a row, and each row has three cells — not twelve cells directly under the table

#### Scenario: Hit-testing passes through the row
- **WHEN** a point inside a cell is hit-tested through the agent backend
- **THEN** the returned chain reaches the cell by way of its row, so a consumer revealing the result can place it in the tree

#### Scenario: Selected cells beneath rows are named correctly
- **WHEN** a table reports its selection while its cells sit beneath rows
- **THEN** the identifiers it publishes for the selected items resolve to nodes that exist in the tree, or are omitted — never identifiers assembled from a position that no longer addresses what it used to

### Requirement: Agent-served table rows and cells carry their own identity, state and position
Each row of an agent-served table SHALL carry its own identity, its own selection state, and — when it is in view — its own on-screen rectangle; each cell SHALL remain reachable and keep reporting its row and column (`native:TableCell.Row`, `native:TableCell.Column`), so a cell's position stays knowable both structurally and by attribute.

#### Scenario: A cell beneath a row knows where it is
- **WHEN** a cell inside a row is inspected
- **THEN** it reports its row and column in the table (`native:TableCell.Row`, `native:TableCell.Column`) and its own name, bounds and selection state, not those of its row

#### Scenario: A row is addressable and locatable
- **WHEN** a row that is in view is inspected
- **THEN** it has an on-screen rectangle spanning its cells, a selection state that reflects whether the row is selected, and an identity that stays the same across repeated enumerations of the unchanged table

### Requirement: Agent-served table rows and cells out of view report no rectangle
A table is routinely larger than the viewport showing it, and the toolkit answers geometry questions from the model regardless of what is scrolled into view. Rows and cells that are **not** on screen SHALL therefore report no rectangle at all and SHALL NOT claim to be in view, rather than publishing the position they would occupy — a rectangle outside the window would aim pointer input at whatever is there instead.

#### Scenario: Content scrolled out of view is present but has no place on screen
- **WHEN** a row far below the visible part of a scrolling table, and one of its cells, are inspected
- **THEN** both are in the tree with their names, coordinates and identity intact
- **AND** neither reports a rectangle or anything to aim pointer input at, and both report that they are not in view

### Requirement: Agent runtime ids are scoped per view

The agent backend shows a Java window twice: once in the desktop's flat list of windows, and once under its process's `app:Application` node. Each view SHALL be a separate node with its own runtime id, as for UI Automation and the Java Access Bridge. The same element SHALL carry `agent/<pid>/<element id>` in the flat view and `agent/app/<pid>/<element id>` in the application view. A node SHALL take the view of the node it was listed from, down to every descendant.

#### Scenario: The two views of a window are two nodes

- **GIVEN** the Swing fixture, served by the agent, with the title `<title>`
- **WHEN** `(/control:Window[@Name="<title>"][@Technology="JavaAgent"] | /app:Application/control:Window[@Name="<title>"][@Technology="JavaAgent"])` is evaluated
- **THEN** the result SHALL hold two nodes, with runtime ids of the form `agent/<pid>/<element id>` and `agent/app/<pid>/<element id>` for the same element id
- **NOTE:** Real provider only: needs a JVM with the agent loaded; runs against the Swing fixture.

#### Scenario: Descendants carry their window's view

- **GIVEN** the same fixture
- **WHEN** the same button is reached below the flat window and below the window under the `app:Application` node
- **THEN** its runtime ids SHALL start with `agent/<pid>/` and `agent/app/<pid>/`, and SHALL differ only in that prefix
- **NOTE:** Real provider only: needs a JVM with the agent loaded; runs against the Swing fixture.

### Requirement: An agent hit-test result belongs to the application view

A hit-test result SHALL belong to the application view, because its ancestors lead to the `app:Application` node.

#### Scenario: A hit-test result lies in the application view

- **GIVEN** a point inside a button of the fixture
- **WHEN** the backend resolves the element at that point
- **THEN** the result's runtime id SHALL equal that of the same button reached through the `app:Application` node, and its ancestors SHALL lead to that node
- **NOTE:** Real provider only: needs a JVM with the agent loaded; runs against the Swing fixture.

### Requirement: An agent runtime id stays the same within its view

Within one view, the runtime id of an element SHALL stay the same across enumerations and across PlatynUI hosts that share the agent.

#### Scenario: An element keeps its id within a view

- **GIVEN** the same fixture, and two provider instances that share the fixture's agent
- **WHEN** both enumerate the flat window, and each enumerates the table's rows twice
- **THEN** both SHALL report the same runtime id for the window, and each row SHALL keep its runtime id across the enumerations
- **NOTE:** Real provider only: needs a JVM with the agent loaded; runs against the Swing fixture.

### Requirement: Agent SelectedItems ids belong to the reporting node's view

The ids in `SelectedItems` SHALL be those of the child nodes in the same view as the node that reports them.

#### Scenario: SelectedItems names nodes of its own view

- **GIVEN** the fixture's table with its third row selected
- **WHEN** `SelectedItems` is read from the table below the flat window and from the table below the window under the `app:Application` node
- **THEN** each SHALL name exactly the runtime id of the third row in the same view
- **NOTE:** Real provider only: needs a JVM with the agent loaded; runs against the Swing fixture.
