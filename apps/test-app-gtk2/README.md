# PlatynUI GTK 2 test app (C)

The **GTK 2 row** of the fixture technology matrix
([`dev-docs/testing-strategy.md`](../../dev-docs/testing-strategy.md) §5), an instance of
the fixture blueprint (§5.1). It is the catalog built the way an ordinary GTK 2
application is built: standard widgets, `GtkMenuBar` and `GtkMenu` menus, `GtkDialog`
dialogs. GTK 2 reaches AT-SPI through GAIL, its accessibility module, and the AT-SPI bridge
module, so the tree PlatynUI reads is the one every GTK 2 application exposes.

It is **C**, because no maintained Python 3 binding supports GTK 2 (PyGObject does not,
PyGTK is Python 2 only), and it is not a Cargo crate (`exclude`d from the workspace in the
root `Cargo.toml`). It runs on one lane only: the RHEL 8 lane, which proves the
`manylinux_2_28` wheels on RHEL 8.6's own GTK 2 and AT-SPI stack
([`dev-docs/testing-strategy.md`](../../dev-docs/testing-strategy.md) §2.6).

## Prerequisites

- **To build:** a C compiler, `make`, `pkg-config` and GTK 2's development files —
  `gtk2-devel` on RHEL and Rocky Linux, `libgtk2.0-dev` on Debian and Ubuntu. Without
  them, `make` stops with a line naming the package.
- **To run:** GTK 2 joins the accessibility bus only when GTK loads its accessibility
  modules, so start the app with `GTK_MODULES=gail:atk-bridge` in its environment. The RHEL
  8 desktops this fixture stands for do not set it on their own. Without it the app stops
  before its window opens, with exit code 2:

  ```text
  error: GTK 2's accessibility modules are not loaded (GTK_MODULES=), so the app would not appear on the accessibility bus. Start it with GTK_MODULES=gail:atk-bridge in its environment.
  ```

  The acceptance suite's launcher waits for the main window, and when the process exits
  first, it fails the suite with this output. A missing prerequisite is a failure, never a
  skip.

## Build and run

```sh
make -C apps/test-app-gtk2                        # into apps/test-app-gtk2/build
make -C apps/test-app-gtk2 BUILD_DIR=/tmp/gtk2    # elsewhere (the lane's repository is read-only)

GTK_MODULES=gail:atk-bridge apps/test-app-gtk2/build/platynui-test-app-gtk2
```

Options:

```sh
platynui-test-app-gtk2 --title "My GTK 2 Window"   # main window title (default: PlatynUI GTK2 TestApp)
platynui-test-app-gtk2 --app-id org.example.gtk2   # program name, which names the application node
platynui-test-app-gtk2 --auto-close 10             # exit with code 0 after 10 seconds
platynui-test-app-gtk2 --open-modal                # open dialog-modal at startup
platynui-test-app-gtk2 --help
```

The command line is read before GTK starts: an unknown argument, an option without its
value, or an `--auto-close` that is no number of seconds prints the usage and exits with
code 2, before any window opens.

## Catalog

The blueprint's core tier under the canonical names (§5.1), plus the extended tier's
slider, progress bar and tab control. The table is not implemented.

| Control | Canonical names | GTK 2 widget |
|---|---|---|
| main window | matched by its launch title (`--title`, default `PlatynUI GTK2 TestApp`) | `GtkWindow`, 900×700, decorated by the window manager |
| button, status label | `button-basic`, `status-label-clicks-<n>` | `GtkButton`, `GtkLabel` |
| last-action label | `last-action-none`, then `last-action-<ident>` | `GtkLabel` |
| checkbox | `checkbox-basic` | `GtkCheckButton` |
| group with radios | `groupbox-basic` with `radio-first`, `radio-second` | `GtkFrame`, `GtkRadioButton`s |
| text field, text area | `textfield-basic`, `textarea-basic` | `GtkEntry`, `GtkTextView` |
| label, plain text, image | `label-basic`, `text-basic`, `image-basic` | `GtkLabel`, a non-selectable `GtkLabel`, `GtkImage` with a stock icon |
| combo box | `combobox-basic`, items `combo-item-1`…`-3` | `GtkComboBox` with text items |
| list | `list-basic`, `list-item-1`…`-5` | `GtkTreeView` over a `GtkListStore` (GTK 2 has no list box) |
| tree | `tree-basic`, `tree-node-a`, `tree-node-a-1`, `tree-node-a-1-i`, … | `GtkTreeView` over a `GtkTreeStore` |
| menu bar | `main-menubar`; `menu-file`, `menu-edit` (submenu `menu-edit-more`), `menu-help`, each with its items | `GtkMenuBar` with `GtkMenu`s |
| context menu | `context-menu`; `ctx-cut`, `ctx-copy`, `ctx-paste`, submenu `ctx-more` | `GtkMenu`, opened by a secondary click on `label-basic` |
| dialogs | `dialog-modeless` (420×300, open at startup), `dialog-modal` (`--open-modal`); each with `<ident>-label`, `<ident>-button` | `GtkDialog`; the modal one is modal and transient for the main window |
| slider, progress, tabs | `slider-basic`, `progress-basic`, `tabs-basic` with `tab-one`, `tab-two` | `GtkHScale`, `GtkProgressBar`, `GtkNotebook` |

Every name is set on the widget's ATK object (`atk_object_set_name`), windows included.
The stock icon needs no icon theme, which the lane's container does not have. A
`GtkLabel` has no input window of its own, so `label-basic` sits in a `GtkEventBox`,
which receives the secondary click.

Activating a menu item or a dialog button, or selecting a radio button, reports its ident
through the last-action label; no control changes its own name. A double-click on a tree
row expands or collapses it, the expansion gesture the catalog uses for every toolkit.
`dialog-modeless` has a different size from the main window, because on X11 the window
lookup tells two windows of one process apart by size, and it is a top-level window of its
own, not transient for the main window. Closing a dialog only hides it.

## Verified facts (GTK 2.24.32, at-spi2-atk 2.26.2, X11 under Mutter 3.32, Rocky Linux 8.6)

Read from the real tree on the RHEL 8 lane. Roles stay out of the locator contract; the
suites address controls by `@Name` alone, through the named container they belong to.

- **Windows:** GAIL reports a window's title as its name. The main window is a `Frame`
  node and the dialogs are `Dialog` nodes, all directly below the application node, which
  is named after the program name `--app-id` sets (default `org.platynui.test.gtk2`).
- **Menu bar:** each menu-bar entry is a `MenuItem` node (GTK 3 has a `Menu` there), and
  its items are on the tree while the menu is closed, out of view (`IsInView` false). The
  context menu is on the tree only while it is open.
- **Combo box:** its items are `MenuItem`s below an unnamed `Menu` below
  `combobox-basic`, on the tree while the list is closed, out of view. Opening the list
  brings them into view, and selecting an item takes them out of view again. The catalog's
  *Opening The Combo Box Reveals Its Items* therefore checks `IsInView` instead of the
  items appearing and disappearing.
- **List and tree:** `list-basic` is a `Table` and `tree-basic` a `TreeTable`, each with a
  `TableColumnHeader` cell `node` (out of view, the headers are hidden) and one
  `TableCell` per row, directly below the view. Unlike GTK 3, GAIL lists **every** row of
  the tree, collapsed ones included, out of view until their parent expands. The catalog's
  *Expanding Tree Nodes Reveals Descendants* therefore checks `IsInView` instead of the
  rows appearing.
- **Double-click time:** GTK 2 takes its double-click time from the desktop's XSETTINGS,
  which `gsd-xsettings` publishes in a GNOME session (400 ms). Without it GTK 2 falls back
  to 250 ms, shorter than the spacing PlatynUI leaves between the two clicks of a
  double-click, and a double-click on a tree row only selects it. The lane's session
  therefore runs `gsd-xsettings`, as an RHEL 8 desktop does.
- **Listing all attributes crashes the app.** RHEL 8's at-spi2-atk 2.26 aborts the
  application when a client calls `Action.GetActions`, which PlatynUI does when it lists
  every attribute of a node: the Inspector's attribute panel, `platynui-cli query` and
  `snapshot`. The suites read single attributes and are not affected. A follow-up change
  fixes the provider.

## Acceptance lane

Wired into the RHEL 8 lane under [`tests/acceptance/gtk2`](../../tests/acceptance/gtk2),
tagged `acceptance`, `real` and `platform:rhel8`: only the `real-rhel8` profile selects
it.

- `catalog.robot`: the blueprint's canonical catalog test set, the window title, the
  radios inside the group, the notebook page in view, and the fast failure of an unknown
  argument.
- `modal.robot`: `dialog-modal`, on an instance of its own started with `--open-modal`.

`scripts/platynui-rhel8-session.sh`, the tail of the lane's session, builds the app into
`$TMPDIR`, hands it over as `PLATYNUI_TEST_APP_GTK2_BIN`, sets
`GTK_MODULES=gail:atk-bridge` and starts `gsd-xsettings`. Robot Framework starts the binary
directly, so the started PID is the app's and the suites pin it with `@ProcessId`. The
app's output goes to `gtk2-<app id>.log` in the results directory.

```sh
just build-linux-wheels-manylinux_2_28
just build-platynui-wheel
just test-acceptance-rhel8                       # Podman or Docker
just test-acceptance-rhel8 --suite '*.Gtk2.Modal' -X
just headless=true test-acceptance-rhel8         # no window, as in CI
```

On a desktop the session opens in a Xephyr window, so you can watch the suites. To debug,
open a shell in the same container and session:

```sh
just shell-rhel8
# inside:
robot -d /results /src/tests/acceptance/gtk2/catalog.robot
"$PLATYNUI_TEST_APP_GTK2_BIN" &                  # the fixture, with GTK_MODULES already set
platynui-cli pointer click '//*[@Name="button-basic"]'   # not query/snapshot: they list every attribute (above)
robotcode repl
```

`/src` is the repository, read-only; `/results` is the host's `results/`. Leaving the shell
ends the session and removes the container. Under Docker, which runs the container as root,
the visible session may first need `xhost +SI:localuser:root`; the recipes print that hint.
