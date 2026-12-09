# Spec Delta

## Purpose

How the Windows UI Automation provider activates a window. Activation goes through the window manager the runtime injects, as the Java Access Bridge and Java agent backends do. It targets the top-level window of the element's native window handle. The spec also sets the precedence between that path, the UI Automation focus fallback, and the error when no window manager is available.

## ADDED Requirements

### Requirement: UIA windows are activated through the runtime's window manager

When a window element's Activatable action runs, the windows-uia provider SHALL take the native window handle of the element or, if it has none, of its nearest ancestor that has one. If it finds one and the runtime injected a window manager, it SHALL activate the top-level (root) window of that handle through the window manager, and SHALL NOT set UI Automation focus on the element. The action SHALL then return once the window manager reports the window as active, or after a bounded wait.

#### Scenario: Activation makes the test window the foreground window

- **GIVEN** the off-screen test window of the UI Automation tests, which is not the foreground window, and a provider with the Win32 window manager injected
- **WHEN** the window's Activatable action runs
- **THEN** it SHALL return without error, and the window manager SHALL report the window as active
- **NOTE:** Real provider only. It changes the foreground window, so it is an ignored provider test that `just test-acceptance-windows` runs, not part of plain `just test`.

#### Scenario: Activation of a child window's element raises the top-level window

- **GIVEN** one of the test window's buttons, whose native window handle is a child window of the test window, and a window element that contains it
- **WHEN** the handle whose root window the provider activates is determined for the button
- **THEN** it SHALL be the test window's handle, not the button's
- **NOTE:** Real provider only, `just test` on a Windows host; it determines the handle without activating anything.

#### Scenario: A window minimized from the maximized state comes back maximized

- **GIVEN** an egui window that was maximized and then minimized
- **WHEN** Activate Window is called on it
- **THEN** `@IsMinimized` SHALL become False, `@IsMaximized` SHALL be True and `@IsActive` SHALL become True
- **NOTE:** Real provider only. This is the existing scenario of `window-activation`, which the Windows lane's `tests/acceptance/egui/window_activation.robot` now runs through the window-manager path.

### Requirement: UIA activation fails when no window manager is injected

If the windows-uia provider finds a native window handle for a window element but the runtime injected no window manager, the element's Activatable action SHALL fail with an error stating that no window manager is available, and the foreground window SHALL NOT change.

#### Scenario: Without a window manager, activation fails and changes nothing

- **GIVEN** a node for the test window created without an injected window manager
- **WHEN** its Activatable action runs
- **THEN** it SHALL fail with an error that names the missing window manager, and the foreground window SHALL be the same as before
- **NOTE:** Real provider only, `just test` on a Windows host.

### Requirement: UIA activation falls back to UI Automation focus only without a native window handle

The windows-uia provider SHALL activate a window element by setting UI Automation focus on it only when neither the element nor any of its ancestors has a native window handle. In that case it SHALL do so whether or not a window manager is injected, as the only way left to bring the element forward.

#### Scenario: The route follows the native window handle

- **GIVEN** the provider's decision for a window element
- **WHEN** a native window handle is found and a window manager is injected
- **THEN** activation SHALL go through the window manager
- **WHEN** a native window handle is found and no window manager is injected
- **THEN** activation SHALL fail with the missing-window-manager error
- **WHEN** no native window handle is found in the element's chain
- **THEN** activation SHALL set UI Automation focus on the element, whether or not a window manager is injected
- **NOTE:** A unit test of the decision alone, in `just test` on a Windows host.
