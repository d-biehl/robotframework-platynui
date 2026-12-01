<#
.SYNOPSIS
    A WinForms window with a tab control, a menu and a tree, for the Windows acceptance lane.

.DESCRIPTION
    Shows one form, probeForm, holding the TabControl tabMain with the pages General, Advanced,
    Properties, Auto-Type and History, each with one TextBox; the menu strip menuMain with the
    menu menu-file and its entries menu-file-new, menu-file-open and menu-file-save, which
    report a click through the label lastAction (last-action-<entry>, initially
    last-action-none); the expanded TreeView treeMain with the nodes tree-root,
    tree-child-1, tree-grandchild-1, tree-child-2 and tree-grandchild-2; the ListView listMain in
    details view with the columns col-name and col-size and the rows row-1 to row-3; and the
    DataGridView gridMain with the columns grid-col-name and grid-col-size and three rows. The script runs on
    Windows PowerShell 5.1, that is on .NET Framework 4.8, where UI Automation reaches the tab
    headers only through its MSAA proxy and reports no runtime id for them (capability
    uia-runtime-id), lists the entries of the open menu below the item that opened it, and
    nests the tree's nodes, each child row below its parent's row (capability
    element-visible-area).

    The window closes by itself after -AutoClose seconds, so that a failed teardown leaves no
    process behind, and the script ends once the window is closed.

.EXAMPLE
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File winforms-test-window.ps1 -Title 'PlatynUI WinForms Tabs'
#>
[CmdletBinding()]
param(
    [string] $Title = 'PlatynUI WinForms Test Window',
    [ValidateRange(1, 86400)]
    [int] $AutoClose = 60
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms

$form = New-Object System.Windows.Forms.Form
$form.Name = 'probeForm'
$form.Text = $Title
$form.Width = 960
$form.Height = 420
$form.StartPosition = 'CenterScreen'

$tabs = New-Object System.Windows.Forms.TabControl
$tabs.Name = 'tabMain'
$tabs.Dock = 'Fill'
foreach ($caption in 'General', 'Advanced', 'Properties', 'Auto-Type', 'History') {
    $key = $caption -replace '-', ''
    $page = New-Object System.Windows.Forms.TabPage
    $page.Name = "page$key"
    $page.Text = $caption
    $textBox = New-Object System.Windows.Forms.TextBox
    $textBox.Name = "tb$key"
    $textBox.Left = 12
    $textBox.Top = 12
    $textBox.Width = 240
    $page.Controls.Add($textBox)
    $tabs.TabPages.Add($page)
}

$lastAction = New-Object System.Windows.Forms.Label
$lastAction.Name = 'lastAction'
$lastAction.Text = 'last-action-none'
$lastAction.Dock = 'Bottom'

$tree = New-Object System.Windows.Forms.TreeView
$tree.Name = 'treeMain'
$tree.Dock = 'Left'
$tree.Width = 200
$root = $tree.Nodes.Add('tree-root')
foreach ($n in 1, 2) {
    $child = $root.Nodes.Add("tree-child-$n")
    $child.Nodes.Add("tree-grandchild-$n") | Out-Null
}
$tree.ExpandAll()

$side = New-Object System.Windows.Forms.Panel
$side.Name = 'sideMain'
$side.Dock = 'Right'
$side.Width = 320

$grid = New-Object System.Windows.Forms.DataGridView
$grid.Name = 'gridMain'
$grid.Dock = 'Fill'
$grid.AllowUserToAddRows = $false
$grid.ColumnCount = 2
$grid.Columns[0].Name = 'grid-col-name'
$grid.Columns[1].Name = 'grid-col-size'
foreach ($n in 1..3) { $grid.Rows.Add("grid-row-$n", "$n KB") | Out-Null }

$list = New-Object System.Windows.Forms.ListView
$list.Name = 'listMain'
$list.View = 'Details'
$list.Dock = 'Top'
$list.Height = 140
$list.Columns.Add('col-name', 140) | Out-Null
$list.Columns.Add('col-size', 100) | Out-Null
foreach ($n in 1..3) {
    $row = New-Object System.Windows.Forms.ListViewItem("row-$n")
    $row.SubItems.Add("$n KB") | Out-Null
    $list.Items.Add($row) | Out-Null
}

# Within the panel, too, the control added first is docked last.
$side.Controls.Add($grid)
$side.Controls.Add($list)

$menu = New-Object System.Windows.Forms.MenuStrip
$menu.Name = 'menuMain'
$file = New-Object System.Windows.Forms.ToolStripMenuItem('menu-file')
$file.Name = 'menu-file'
foreach ($ident in 'menu-file-new', 'menu-file-open', 'menu-file-save') {
    $entry = New-Object System.Windows.Forms.ToolStripMenuItem($ident)
    $entry.Name = $ident
    $entry.Add_Click({ $lastAction.Text = "last-action-$($this.Name)" })
    $file.DropDownItems.Add($entry) | Out-Null
}
$menu.Items.Add($file) | Out-Null
$form.MainMenuStrip = $menu

# WinForms docks in reverse order of addition: the tab control, added first, fills what the
# menu, the label, the tree and the side panel leave.
$form.Controls.Add($tabs)
$form.Controls.Add($side)
$form.Controls.Add($tree)
$form.Controls.Add($lastAction)
$form.Controls.Add($menu)

$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = $AutoClose * 1000
$timer.Add_Tick({ $form.Close() })
$timer.Start()

[System.Windows.Forms.Application]::Run($form)
