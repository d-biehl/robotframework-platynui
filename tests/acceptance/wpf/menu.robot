*** Settings ***
Documentation       The entries of a WPF menu that reaches past its window (spec
...                 *element-visible-area*).
...
...                 WPF shows the open menu in a popup window of its own, which UI Automation lists below
...                 the main window, with a top-level window handle of its own. The menu is longer than
...                 the window is high, so its last entry lies below the main window; it is judged
...                 against the desktop, not against the main window.

Resource            resources/wpf_window.resource

Suite Setup         Launch WPF Test Window    PlatynUI WPF Menu
Suite Teardown      Terminate WPF Test Window
Test Teardown       Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>


*** Test Cases ***
An Entry Below The Window Is In View While The Menu Is Open
    [Documentation]    The last entry lies below the main window, is in view and visible in full, a
    ...    click without coordinates activates it, and it leaves the view when the click closes the
    ...    menu.
    BM.Pointer Click    .//MenuItem[@Name="menu-file"]
    BM.Wait Until Attribute Value    .//MenuItem[@Name="menu-file-close"]    IsInView    ==    ${True}
    ${window}=    BM.Get Attribute Value    ./*[@Name="PlatynUI WPF Menu"]    Bounds
    ${bounds}=    BM.Get Attribute Value    .//MenuItem[@Name="menu-file-close"]    Bounds
    Should Be True    $bounds.y >= $window.y + $window.height
    ...    msg=the last entry does not lie below the window, so the test shows nothing
    BM.Get Attribute Value    .//MenuItem[@Name="menu-file-close"]    VisibleBounds    ==    ${bounds}
    BM.Pointer Click    .//MenuItem[@Name="menu-file-close"]
    BM.Wait Until Exists    .//*[@Name="last-action-menu-file-close"]
    BM.Wait Until Gone    .//MenuItem[@Name="menu-file-close" and @IsInView=true()]
