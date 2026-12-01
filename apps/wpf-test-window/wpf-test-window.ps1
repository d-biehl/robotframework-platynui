<#
.SYNOPSIS
    A WPF window with a menu that reaches past the window, for the Windows acceptance lane.

.DESCRIPTION
    Shows one window, 360 by 140 pixels, with the menu menu-file and its eight entries
    menu-file-new, menu-file-open, menu-file-save, menu-file-save-as, menu-file-import,
    menu-file-export, menu-file-print and menu-file-close. A click on an entry sets the text
    lastAction to last-action-<entry> (initially last-action-none). The open menu is longer than
    the window is high, so its last entries lie below the window. WPF shows an open menu in a popup
    window of its own, which UI Automation lists below the main window: the case of capability
    element-visible-area for a window of its own below another node. The script runs on Windows
    PowerShell 5.1, that is on .NET Framework 4.8.

    The window closes by itself after -AutoClose seconds, so that a failed teardown leaves no
    process behind, and the script ends once the window is closed.

.EXAMPLE
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File wpf-test-window.ps1 -Title 'PlatynUI WPF Menu'
#>
[CmdletBinding()]
param(
    [string] $Title = 'PlatynUI WPF Test Window',
    [ValidateRange(1, 86400)]
    [int] $AutoClose = 60
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework

[xml] $xaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Width="360" Height="140" WindowStartupLocation="CenterScreen">
  <DockPanel>
    <Menu DockPanel.Dock="Top">
      <MenuItem x:Name="menuFile" Header="menu-file">
        <MenuItem Header="menu-file-new"/>
        <MenuItem Header="menu-file-open"/>
        <MenuItem Header="menu-file-save"/>
        <MenuItem Header="menu-file-save-as"/>
        <MenuItem Header="menu-file-import"/>
        <MenuItem Header="menu-file-export"/>
        <MenuItem Header="menu-file-print"/>
        <MenuItem Header="menu-file-close"/>
      </MenuItem>
    </Menu>
    <TextBlock x:Name="lastAction" Text="last-action-none" Margin="8"/>
  </DockPanel>
</Window>
'@

$window = [Windows.Markup.XamlReader]::Load((New-Object System.Xml.XmlNodeReader $xaml))
$window.Title = $Title
$lastAction = $window.FindName('lastAction')
foreach ($entry in $window.FindName('menuFile').Items) {
    $entry.Add_Click({ $lastAction.Text = "last-action-$($this.Header)" })
}

$timer = New-Object System.Windows.Threading.DispatcherTimer
$timer.Interval = [TimeSpan]::FromSeconds($AutoClose)
$timer.Add_Tick({ $window.Close() })
$timer.Start()

$window.ShowDialog() | Out-Null
