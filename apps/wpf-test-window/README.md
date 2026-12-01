# PlatynUI WPF test window

A WPF window with a menu that reaches past the window, for the Windows acceptance lane.

This is a **helper, not a fixture** of the test-app blueprint in
[`dev-docs/testing-strategy.md`](../../dev-docs/testing-strategy.md) §5:
- it has no control catalog and follows no blueprint;
- it holds one menu, so that the suite [`tests/acceptance/wpf`](../../tests/acceptance/wpf) can
  check what can be seen of entries that a toolkit shows in a popup window of its own below
  another node (capability `element-visible-area`).

## Why WPF

WPF shows an open menu in a popup window of its own, and UI Automation lists that window as a
node below the main window rather than below the application, with a top-level window handle of
its own. The menu is longer than the window is high, so its last entries lie below the window:
judged against the main window, they would count as hidden. Windows PowerShell 5.1 runs on
.NET Framework 4.8, which every Windows 10 and 11 machine has, so the window needs no build and
no SDK.

## Running it

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File apps\wpf-test-window\wpf-test-window.ps1 [-Title <text>] [-AutoClose <seconds>]
```

The window, 360 by 140 pixels, holds the menu `menu-file` with the entries `menu-file-new`,
`menu-file-open`, `menu-file-save`, `menu-file-save-as`, `menu-file-import`, `menu-file-export`,
`menu-file-print` and `menu-file-close`. A click on an entry sets the text `lastAction` to
`last-action-<entry>` (initially `last-action-none`). The window closes by itself after
`-AutoClose` seconds (default 60), so that a failed teardown leaves no process behind.

Like the other non-Rust apps, the directory is excluded from the Cargo workspace.
