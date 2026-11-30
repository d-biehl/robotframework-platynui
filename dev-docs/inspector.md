# Inspector

<!-- This is a living document. For version history see CHANGELOG.md and git log. -->

This document covers the PlatynUI GUI Inspector. For the platform-agnostic architecture, see `dev-docs/architecture.md`. For planned UX and workflow improvements, see `dev-docs/inspector-improvements.md`.

Binary: `platynui-inspector-rs` (package `platynui-inspector`, egui-based GUI)

## Overview

The inspector is a desktop GUI tool for exploring and debugging the PlatynUI UI tree in real time. It connects to the PlatynUI runtime, displays the full UI element hierarchy, allows XPath queries against the tree, shows element attributes, and highlights selected elements on screen.

**UI framework**: [egui](https://github.com/emilk/egui) via `eframe` (pure Rust, immediate-mode GUI). Chosen for its minimal dependency footprint, no build-time code generation, and straightforward Rust-native API.

## Architecture — MVVM

The inspector follows a strict Model–ViewModel–View pattern:

```text
src/
├── main.rs              ← Entry point, wires M-VM-V together
├── lib.rs               ← Library entry point (run function)
├── model/               ← M: Data structures, PlatynUI integration
│   ├── mod.rs
│   └── tree_data.rs     ← UiNodeData (cached wrapper around UiNode), NodeLabel, SearchResultItem
├── viewmodel/           ← VM: Application state & logic
│   ├── mod.rs
│   ├── tree_vm.rs       ← TreeViewModel (expand/collapse/navigate)
│   ├── inspector_vm.rs  ← InspectorViewModel (overall app state)
│   └── async_tasks.rs   ← Background task helpers
└── view/                ← V: Pure UI rendering (egui)
    ├── mod.rs
    ├── tree_view.rs     ← TreeView widget
    ├── attributes.rs    ← Attributes table
    ├── node_label.rs    ← Node label drawing (dimmed namespace prefix)
    ├── toolbar.rs       ← Menu bar, main toolbar, search bar
    ├── results_panel.rs ← XPath results list
    ├── status_bar.rs    ← Status bar
    └── about_dialog.rs  ← About dialog
```

### Model Layer (`model/`)

- **`UiNodeData`** — Cached wrapper around `Arc<dyn UiNode>`. Caches id, label (a `NodeLabel`), children, and `has_children` behind `Mutex` guards. Provides `display_attributes()` for the attributes table and `bounds_rect()` for highlighting. `refresh()` / `refresh_recursive()` invalidate caches.
- **`NodeLabel`** — How the Inspector names a node: the role as an XPath name test writes it, followed by the quoted name (`item:ListItem "Item 1"`). Built in one place (`format_node_label`), and it remembers where its namespace prefix ends, so a view can draw the prefix apart from the rest without parsing the text again.
- **`SearchResultItem`** — Enum for XPath results: `Node`, `Attribute` (with owner node for tree reveal), `Value`. A `Node` result carries the same `NodeLabel` as the node's tree row, so a node is labelled identically in both places.
- **`DisplayAttribute`** — Flat struct for attributes table rows (namespace, name, value, type).

### ViewModel Layer (`viewmodel/`)

- **`TreeViewModel`** — Maintains a `HashSet<String>` of expanded node IDs and a flattened `Vec<VisibleRow>` of the currently visible tree. Supports `toggle`, `expand`, `collapse`, `reveal_node_cached` (auto-expand ancestor chain from cached data), `refresh_row`, `refresh_subtree`.
- **`InspectorViewModel`** — Top-level app state: owns `TreeViewModel`, `Runtime`, selection/focus indices, search text, results, attributes cache. Provides keyboard navigation (Up/Down/Left/Right/Home/End/PageUp/PageDown), `evaluate_xpath()` (non-blocking, spawns background thread), `poll_search()` (drains streaming results each frame), `cancel_search()`, `reveal_and_select_result()`, and auto-highlight on selection.

### View Layer (`view/`)

All view functions are pure rendering — they read state and return action enums. No mutation of ViewModel state happens inside view code.

- **`tree_view::TreeView`** — A generic tree widget built via `TreeView::new(&rows).selected(...).focused(...).show(ui)`: ScrollArea with indented rows, disclosure triangles, role icons, selection/focus indicators, context menu (Refresh / Refresh Subtree). `show()` returns a `TreeResponse` struct (`selected`, `toggled`, `navigate`, `page_size`).
- **`attributes::show_attributes()`** — `egui_extras::TableBuilder` with sortable columns (Name, Value, Type), a grouped/ungrouped namespace toggle, and a text filter over `namespace:name`, value, and type. Each cell is a read-only `TextEdit` for native text selection. In grouped mode, the same resizable table stays in place and inserts collapsible namespace group rows into the body, closer to a classic list-view layout. Context menu: Copy Name/Value/Type/Row, Pin Attribute, Unpin Attribute. Pinned attributes stay above the normal sorted rows.
- **`toolbar::show_menu_bar()`** / `show_toolbar()` / `show_search_bar()` — Menu bar, the main toolbar (see below), and the XPath search row: the input field plus a Search button that toggles to Stop while a search runs, laid out right-to-left so the field takes all remaining row width. Every toolbar control is built through one private helper (`toolbar_button`) so icon tinting, tooltips, accessible names, and stable element IDs cannot drift apart per button.
- **`results_panel::show_results_panel()`** — Keyboard-navigable results list with explicit reveal, highlight, and copy actions.
- **`node_label::node_label_job()`** — Builds the text layout every place that names a node draws: the tree row, the node result and the attributes panel header. The namespace prefix gets the weak text colour, the rest the colour of the place (the widget's own text colour, the strong colour of a selection or header, the hyperlink colour of a result); an invalid row stays grey and struck through as a whole. The label remains one text, so egui exposes it to accessibility and copies it with the prefix.

## Features

- **Toolbar** — A themed `egui` panel directly below the menu bar hosting the primary actions, left to right: the **Pick Element** toggle, a separator, **Refresh Node**, **Refresh Subtree**, **Highlight Node**, and — right-aligned — the **Always-on-Top** pin toggle. Node actions are enabled only while a tree node is selected; the pick toggle is enabled only where live picking is supported. Every button shows a tooltip with its action name and keyboard shortcut (e.g. "Refresh Node — F5"), and all actions remain reachable through the menu bar. Two display styles exist — **icons only** (the default) and **icons and text** — selectable under **File → Settings…** and persisted as `toolbar_style` in `inspector.ron`; both render at identical height, so switching never shifts the layout. Every toolbar control carries a stable AccessKit author id (`picker-toggle`, `refresh-node`, `refresh-subtree`, `highlight-node`, `always-on-top`) that surfaces as the provider-independent common `@Id` attribute (UIA `AutomationId`, AT-SPI `AccessibleId`) plus a human-readable accessible name equal to its action name — both identical in either display style. Acceptance suites locate the controls by `@Id` (rename- and localization-proof); names serve humans and screen readers.
- **Icon assets** — Toolbar icons are individual [Phosphor](https://phosphoricons.com/) SVGs (MIT) committed under `apps/inspector/assets/icons/` (license notice and check-in rules in that directory's `README.md`/`LICENSE`), embedded via `egui::include_image!` and rendered through `egui_extras`' `svg` feature (`install_image_loaders` runs once at startup). Every checked-in SVG is normalized to a **white** fill: egui's image tint is multiplicative, and the buttons set `image_tint_follows_text_color`, so white sources take the theme's text color fully — icons follow light/dark theme and the disabled state with no per-icon color handling. Toggles (Pick Element, Always-on-Top) switch to the Phosphor *fill* weight of the same glyph while active, in addition to egui's selected styling.
- **Theme** — The Inspector follows the system light/dark color scheme by default. The preference is a three-value setting under **File → Settings…** — **System** (default), **Light**, **Dark** — persisted with the other settings in `inspector.ron`. With System active, the theme comes from the windowing system's report where one exists (Windows, macOS via winit) and on Linux from the XDG Desktop Portal (`org.freedesktop.portal.Settings`, `org.freedesktop.appearance` / `color-scheme`), including live switching via the `SettingChanged` signal; a small background watcher feeds the portal value into egui's fallback theme, which egui only consults when the windowing system reports nothing — exactly the Linux case. A portal answer of "no preference" counts as **light** — that is the default appearance by freedesktop/GTK convention, and desktops like GNOME or DankMaterialShell report their light mode as `'default'` (0) rather than `prefer-light`. Only when no signal is available at all (no portal on the session bus — e.g. the PlatynUI compositor test sessions — or an unreadable answer) does System resolve to **dark**, so test-lane rendering stays deterministic and portal-less environments keep the familiar look. For test runs and debugging, an **ephemeral override** pins the theme for one run without touching the settings file: the `--theme system|light|dark` CLI flag or the `PLATYNUI_INSPECTOR_THEME` environment variable (CLI beats environment beats persisted setting; invalid environment values are ignored with a logged warning). While an override is active the Settings dialog still edits the persisted preference and notes that changes take effect on the next start.
- **Window controls (Wayland headerbar mode)** — On Wayland the Inspector runs **decoration-less by declaration**, following GTK's headerbar model: it requests client-side decorations and draws no frame, and the menu bar doubles as the title bar. Whether a compositor actually paints negotiated server-side decorations is not observable from the client (niri negotiates server-side and paints nothing; winit's `is_decorated()` reports `true` regardless), so the mode is **declared, not detected** — decided once at startup from the session type (`WindowChrome` in `lib.rs`: non-empty `WAYLAND_DISPLAY`, the same rule winit uses to pick its backend). In headerbar mode the menu bar hosts two right-aligned window buttons — **Maximize/Restore** (`@Id` `window-maximize`, icon and label follow the window state) and, rightmost, **Close** (`@Id` `window-close`) — and the empty space between the menus and those buttons acts as a **move grip**: press-and-drag starts a compositor-driven interactive move (`ViewportCommand::StartDrag` → `xdg_toplevel.move`), double-click toggles maximized. The grip is allocated after every clickable widget and covers only genuinely empty space, so it can never shadow a menu or button click, and it adds no addressable element to the accessibility tree. On **Windows, macOS, and X11** nothing changes: native/window-manager decorations as before, no in-app window controls, no grip. Consequences of the declaration on Wayland: under GNOME/Mutter the foreign-looking sctk-adwaita fallback bar disappears in favor of the headerbar; under KDE the KWin title bar is replaced by the in-app controls; and since no client frame exists, compositors that rely on client-side resize borders (GNOME floating) offer no pointer edge-resize — Super+drag and keybindings still work, and tiling compositors manage resize themselves.
- **Status Bar** — Two segments. The left segment is transient: the background-activity indicator (green idle dot / red spinner) plus one-shot messages — search and result statuses as well as picker events (after a completed pick, "Picked: " followed by the element's tree label, e.g. `Picked: item:ListItem "Item 1"` or, for an unnamed element, `Picked: item:TableRow`), all sharing one message slot, with errors visually distinguished. The right segment is persistent state and is never overwritten by transient messages: it always reflects the live picker ("Picker: off", "Picker: armed — hold Ctrl+Alt+Shift to pick", "Picker: picking…", or the unavailability reason).
- **UI Tree** — Hierarchical tree with lazy child loading, expand/collapse, keyboard navigation, role icons, invalid-node strikethrough. Each row is labelled with the node's role the way an XPath locator writes it, followed by the quoted name: roles outside the default `control` namespace carry their prefix (`item:ListItem "Item 1"`, `app:Application "MyApp"`), roles in `control` stay bare (`Button "OK"`). An unnamed node shows the qualified role alone (`item:TableRow`). Only the role part is XPath syntax; the quoted name is display text, in which a line break appears as one space and another control character as an escape sequence such as `\x09`. The label for `//item:ListItem[@Name="Item 1"]` is therefore `item:ListItem "Item 1"`. The prefix is drawn in the weak text colour so the role stays what the eye finds first; it is only drawn differently, so copied text and the row's accessible name keep it. The attributes panel header shows the selected row's label, drawn the same way
- **Attributes Panel** — Sortable table with grouped and ungrouped namespace views, collapsible namespace groups in grouped mode, a quick text filter, copy via context menu and native text selection, and per-attribute pinning to keep common rows at the top
- **XPath Search** — Non-blocking, streaming XPath evaluation with cancellation support. Results appear incrementally with a live spinner and elapsed time. The Inspector shows the first 5000 results by default; override with `--search-result-limit` or `PLATYNUI_INSPECTOR_SEARCH_RESULT_LIMIT` (`unlimited` disables the guard). Single-click focuses a result, `Enter` or double-click reveals it in the tree, and a context menu exposes highlight and copy actions. A node result carries the same label as its tree row, and "Copy Label" copies exactly that label
- **Live Mouse Picker** — A toolbar toggle ("Pick Element") arms live picking: while armed, holding the configured activation combination (default **Ctrl+Alt+Shift**) continuously resolves the element under the mouse cursor (across other applications), selects it in the tree, and highlights it — the Accessibility-Insights-style workflow. The picker's state lives in the status bar's persistent right segment (armed state with the configured combination, active picking, or why picking is unavailable); the gesture is also stated in the toggle's tooltip, and a completed pick posts a transient "Picked: …" message on the left. The combination is configurable in the Settings dialog (**File → Settings…**; any non-empty subset of Ctrl/Alt/Shift — the dialog locks the last checked modifier so the set can never become empty, which would mean "picking activates whenever no key is held") and persists across runs in the platform configuration directory — `$XDG_CONFIG_HOME/platynui/inspector.ron` on Linux (`%APPDATA%\platynui\inspector.ron` on Windows, `~/Library/Application Support/platynui/inspector.ron` on macOS), the same `platynui/` config home the compositor's `compositor.toml` uses. `PLATYNUI_INSPECTOR_SETTINGS_PATH` overrides the full settings-file path; the acceptance suites use it to stay hermetic — without it, a user's reconfigured combination on the machine would silently change what the picker suite has to hold (this actually happened: a real `~/.config/platynui/inspector.ron` with Alt unchecked made the lane's Inspector expect Ctrl+Shift while the suite held Ctrl+Alt+Shift). Only such explicit settings are persisted — egui memory and window geometry deliberately are not, so Inspector runs stay deterministic apart from what the user configured. It is gated on platform support (a live cursor position *and* hit-test): available on **Windows/UIA**, **Linux X11/AT-SPI**, and under the **PlatynUI Wayland compositor**, greyed out where unsupported. Hit-test resolves window z-order from the platform (UIA `ElementFromPoint`; on X11 the window manager's EWMH stacking plus AT-SPI in-window descent). Global modifier state is read per platform inside the Inspector (X11 `XQueryPointer` mask, Windows `GetAsyncKeyState`, PlatynUI compositor `get_modifiers` over the control socket). On Linux the reader selection is explicit and compositor-first: if the session's PlatynUI control socket answers `ping`, the compositor is the modifier source even when a (leaked) host `DISPLAY` is present — an X11-first probe would silently bind the host seat and never see the modifiers held on the compositor seat. On AT-SPI the in-window resolution is a geometric subtree search: after the window manager selects the application at the point, the resolver walks that application's accessible tree and picks the smallest-area node whose toolkit-aware `Control:Bounds` contain the point (the most specific box under the cursor wins over the content behind it). Nodes that are not actually shown are excluded — a candidate reporting `Control:IsVisible` (or, when surfaced, `Control:IsInView`) explicitly false is skipped, because the accessibility tree keeps laid-out but hidden nodes with stale bounds (a closed menu's items, for instance, report `IsVisible=false` yet still carry bounds), and those must not be picked over the visible element the user sees. It deliberately reads each node's bounds rather than calling AccessKit/Qt's own `Component.GetAccessibleAtPoint`, which proved unreliable across toolkits (Qt reports bad screen extents; AccessKit returns the widget *beneath* an overlay). Picking a live element that post-dates the cached tree (opened menus, combo popups, expanded tree rows) refreshes the ancestor path so it is still revealed. Not yet supported: generic Wayland (no live cursor position for unfocused clients) and macOS (AX provider stub). Multi-top-level applications are handled: when a managed frame maps to the hit window, the search is scoped to that frame, so hovering a child dialog resolves that dialog, not the main window. On X11 the hit-test is also popup-aware — override-redirect windows carrying a menu/popup/combo/tooltip `_NET_WM_WINDOW_TYPE` are resolved above the window they popped from (filtering by window type avoids mistaking backing-store/panel/pointer override-redirect windows for popups). Because such a popup has no managed frame, the search falls back to the whole application subtree and — crucially, without pruning by parent bounds — reaches menu items even though the popup is drawn larger than, and outside, the frame that owns it in the AT-SPI tree.

Menu items **are** picked by hover on both **egui/AccessKit** and **Qt** menu-bar menus (the geometric search finds them where the old native hit-test could not). **Transient right-click context menus** are pickable too (the `atspi-event-driven-tree` change): such a popup is exposed on AT-SPI only *event-driven* — on Qt the context `PopupMenu` appears as a child of the `Application`, reachable via the hovered item's `parent()` chain and via `getChildren` down from the popup, yet absent from the `Application`'s own top-down `getChildren` — so the AT-SPI provider keeps a background event worker (`object:state-changed` / `object:children-changed` on a dedicated bus connection) that records open popups and grafts them under their owner during enumeration, making them visible to XPath, the tree, and the hit-test. The hit-test additionally searches grafted popups *before* the WM-scoped frame search, because the popup window is override-redirect and the window manager reports the frame *beneath* it. The highlight overlay is hit-test-transparent so the picker never resolves it (Windows `WS_EX_TRANSPARENT`; X11 empty SHAPE input region), and on X11 it is additionally invisible to the window-at-point lookup (untyped override-redirect window).
- **Element Highlighting** — Selected elements are highlighted on screen (1.5s) via platform highlight provider
- **Always On Top** — Pin toggle at the toolbar's right edge to keep the Inspector above other windows; the window level is re-applied only when the value actually changes, so the window manager is not flooded with requests every frame
- **Context Menu** — Refresh node or subtree from tree view
- **Tracing** — `--log-level` CLI flag, `RUST_LOG` / `PLATYNUI_LOG_LEVEL` env vars

## Troubleshooting

### An element is visible in the Inspector, but the locator finds nothing

Check the namespace prefix of the role. In PlatynUI XPath, `control` is the default element namespace: a role in `control` is written bare (`//Button`), while a role in any other namespace only matches with its prefix (`//item:ListItem`, `//app:Application`). A locator `//ListItem[@Name="Item 1"]` therefore finds nothing when the list item is in the `item` namespace.

The Inspector labels every node the way a locator writes its role, so the label tells you what to write: a row `item:ListItem "Item 1"` stands for `//item:ListItem[@Name="Item 1"]`, a row `Button "OK"` for `//Button[@Name="OK"]`. Only the role part is XPath; the quoted name is display text. Line breaks in a name appear as one space and other control characters as escape sequences (`\x09` for a tab), so for such a name compare against `@Name` with the real characters instead of pasting the label. Attributes follow the same idea: the attributes panel shows `control` attributes bare (`Name`, written `@Name`), and `@control:Name` would match nothing.

Which namespace a role belongs to is the provider's decision, and providers do not always agree. A list item is `item:ListItem` on Linux (AT-SPI), but Windows UI Automation puts every control element into `control`, so the same list item can be a bare `ListItem` there. The Inspector shows what the current platform reports. A locator meant to run on several platforms can leave the namespace open with `*:`: `//*:ListItem[@Name="Item 1"]` matches the item in whichever namespace the provider put it.

### Windows: WGPU backend selection and startup latency

The Inspector uses `eframe` with the `wgpu` renderer by default. On Windows, it tries Vulkan first and DX12 next. OpenGL is not tried automatically because it can make startup noticeably slower on some systems while Windows UI Automation is being queried.

The practical defaults are:

- Unset `WGPU_BACKEND`: use Vulkan/DX12 only, with the adapter selector preferring Vulkan before DX12.
- `WGPU_BACKEND=vulkan`: force Vulkan.
- `WGPU_BACKEND=dx12`: force DX12.
- `WGPU_BACKEND=gl`: opt into the GL path for diagnostics or compatibility testing.

For implementation work, do not work around this with pre-window UIA root traversal or shell-specific heuristics such as stopping at `Program Manager`. The Inspector keeps provider traversal behind the first rendered frames and uses renderer/backend configuration to avoid the OpenGL-specific startup stall.

### WSL2 / WSLg: Wayland backend crash (`Broken pipe`, `winit EventLoopError`)

Under WSLg, `winit` (the windowing library used by `eframe`) defaults to the Wayland backend. The `smithay-clipboard` crate (a transitive dependency via `eframe → egui-winit → smithay-clipboard`) opens its own Wayland connection for clipboard operations — independent of the windowing backend. WSLg's Weston compositor drops this connection, causing `Broken pipe` errors and an immediate crash:

```
Io error: Broken pipe (os error 32)
Error: winit EventLoopError: Exit Failure: 1
```

This is a known upstream issue affecting all egui/eframe applications under WSLg:
- [emilk/egui#4938](https://github.com/emilk/egui/issues/4938) — "WSL OS error: Broken pipe (os error 32)"
- [emilk/egui#3805](https://github.com/emilk/egui/issues/3805) — "`smithay-clipboard` crashes when resizing GUI with the mouse on WSL"
- [Smithay/smithay-clipboard#52](https://github.com/Smithay/smithay-clipboard/issues/52) — "Crash when running in WSL2" (panic fixed in v0.7.1, but the underlying Wayland connection drop persists)

**Workaround:** Force the X11 backend **and** unset `WAYLAND_DISPLAY` to prevent `smithay-clipboard` from connecting to the Wayland compositor independently:

```bash
WINIT_UNIX_BACKEND=x11 WAYLAND_DISPLAY= uv run platynui-inspector
```

> **Note:** Setting `WINIT_UNIX_BACKEND=x11` alone is not sufficient — `smithay-clipboard` still connects to Wayland via `WAYLAND_DISPLAY` regardless of the windowing backend. Both variables must be set.

To make this permanent, add to your shell profile (e.g. `~/.bashrc` or `~/.zshrc`):

```bash
# Force X11 backend for winit/eframe apps under WSLg
# and disable Wayland for clipboard (smithay-clipboard workaround)
if [ -n "$WSL_DISTRO_NAME" ]; then
    export WINIT_UNIX_BACKEND=x11
    export WAYLAND_DISPLAY=
fi
```
