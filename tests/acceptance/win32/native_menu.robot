*** Settings ***
Documentation       The entries of a native Win32 menu (spec *element-visible-area*).
...
...                 The Win32 test window, started with ``--menu``, has a native menu bar. Windows shows
...                 an open native menu in a popup window of its own, which UI Automation lists next to
...                 the main window and drops again when the menu closes. The tests open the menu with
...                 the keyboard: a click on a native menu bar entry is undone by the activation that
...                 precedes a pointer action (change *gate-uia-window-patterns*).

Resource            resources/win32_window.resource

Suite Setup         Launch Win32 Test Window    PlatynUI Win32 Native Menu    --menu
Suite Teardown      Terminate Win32 Test Window
Test Teardown       Close Open Menu


*** Test Cases ***
The Entries Of An Open Native Menu Are In View
    [Documentation]    No entry is in view while the menu is closed. Once the keyboard has opened it,
    ...    its entries are in view and visible in full; choosing one reports it through the label
    ...    and closes the menu.
    ${shown}=    BM.Query    .//MenuItem[@Name="menu-file-new" and @IsInView=true()]    only_first=${True}
    Should Be Equal    ${shown}    ${None}
    BM.Activate Window    ./*[@Name="PlatynUI Win32 Native Menu"]
    BM.Keyboard Type    ${None}    <F10>
    BM.Keyboard Type    ${None}    <Down>
    BM.Wait Until Attribute Value    .//MenuItem[@Name="menu-file-new"]    IsInView    ==    ${True}
    ${bounds}=    BM.Get Attribute Value    .//MenuItem[@Name="menu-file-new"]    Bounds
    BM.Get Attribute Value    .//MenuItem[@Name="menu-file-new"]    VisibleBounds    ==    ${bounds}
    BM.Keyboard Type    ${None}    <Enter>
    BM.Wait Until Exists    .//*[@Name="last-action-menu-file-new"]
    BM.Wait Until Gone    .//MenuItem[@Name="menu-file-new" and @IsInView=true()]


*** Keywords ***
Close Open Menu
    [Documentation]    Best-effort dismissal of a menu a failed test left open: one Escape closes the
    ...    menu, the second leaves the menu bar.
    Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>
    Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>
