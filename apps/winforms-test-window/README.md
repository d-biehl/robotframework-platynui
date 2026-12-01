# PlatynUI WinForms test window

A WinForms window with a tab control, a menu, a tree, a list and a table, for the Windows
acceptance lane.

This is a **helper, not a fixture** of the test-app blueprint in
[`dev-docs/testing-strategy.md`](../../dev-docs/testing-strategy.md) §5:
- it has no control catalog and follows no blueprint;
- it holds one tab control, one menu, one tree, one list and one table, so that the suites in
  [`tests/acceptance/winforms`](../../tests/acceptance/winforms) can check how the
  UI Automation provider names elements that UI Automation itself gives no runtime id
  (capability `uia-runtime-id`), what can be seen of entries that UI Automation places
  outside the element above them (capability `element-visible-area`), and which namespace
  the entries of collections get (capability `menu-item-namespace`).

## Why WinForms on .NET Framework

The tab headers of a WinForms `TabControl` on .NET Framework have no window of their
own. UI Automation reaches them only through its MSAA proxy, as MSAA child ids 1 to 5
of the tab control, and `GetRuntimeId` returns an empty array for each of them. Real
applications show the same, KeePass 2.x among them. Windows PowerShell 5.1 runs on
.NET Framework 4.8, which every Windows 10 and 11 machine has, so the window needs no
build and no SDK.

The menu and the tree show two more traits of .NET Framework that real applications share.
UI Automation lists the entries of an open `MenuStrip` menu below the item that opened it,
outside that item, with no node of the menu's own window between (and once more below that
window, a top-level element of its own). And it nests the nodes of a `TreeView`, each child
row below the row of its parent node; the nodes report the control type `Tree` and no name.

## Running it

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File apps\winforms-test-window\winforms-test-window.ps1 [-Title <text>] [-AutoClose <seconds>]
```

The form `probeForm` holds the tab control `tabMain` with the pages General, Advanced,
Properties, Auto-Type and History (`pageGeneral` … `pageHistory`). Each page holds one
`TextBox` (`tbGeneral` … `tbHistory`). The menu strip `menuMain` holds the menu
`menu-file` with the entries `menu-file-new`, `menu-file-open` and `menu-file-save`; a click
on an entry sets the label `lastAction` to `last-action-<entry>` (initially
`last-action-none`). The `TreeView` `treeMain` holds `tree-root` with `tree-child-1` and
`tree-child-2`, each with one grandchild, all expanded. On the right, the `ListView` `listMain`
in details view has the columns `col-name` and `col-size` and the rows `row-1` to `row-3`, and
the `DataGridView` `gridMain` has the columns `grid-col-name` and `grid-col-size` and three rows.
UI Automation reports the list's rows as `ListItem`, its column headers as `HeaderItem` and the
table's cells as `DataItem`; the table's header cells it reports as `Header`. The window closes by itself after `-AutoClose`
seconds (default 60), so that a failed teardown leaves no process behind.

Like the other non-Rust apps, the directory is excluded from the Cargo workspace.
