*** Settings ***
Documentation       Entries of collections in the WinForms test window: their namespace (spec
...                 *menu-item-namespace*) and what can be seen of them (spec *element-visible-area*).
...
...                 UI Automation nests the nodes of the tree ``treeMain``, each child row below the row
...                 of its parent node, and on .NET Framework the nodes report the control type ``Tree``
...                 and no name, so they are counted rather than named. It lists the entries of the open
...                 ``menu-file`` menu below the item that opened it, outside that item, and once more
...                 below the menu's own window; the tests reach them through the item. The list
...                 ``listMain`` and the table ``gridMain`` show which namespace rows, column headers and
...                 cells get.

Resource            resources/winforms_window.resource

Suite Setup         Launch WinForms Test Window    PlatynUI WinForms Entries
Suite Teardown      Terminate WinForms Test Window
Test Teardown       Close Open Menu


*** Test Cases ***
The Tab Headers Are Items
    BM.Wait Until Query    count(.//*[@Id="tabMain"]/item:TabItem)    ==    ${5}
    ${control}=    BM.Query    .//*[@Id="tabMain"]/TabItem    only_first=${True}
    Should Be Equal    ${control}    ${None}

The Rows And Column Headers Of A List Are Items
    BM.Wait Until Query    count(.//*[@Id="listMain"]//item:HeaderItem)    ==    ${2}
    BM.Wait Until Query    count(.//*[@Id="listMain"]/item:ListItem)    ==    ${3}

The Cells Of A Table Are Items
    BM.Wait Until Query    count(.//*[@Id="gridMain"]//item:DataItem)    ==    ${6}
    ${control}=    BM.Query    .//*[@Id="gridMain"]//DataItem    only_first=${True}
    Should Be Equal    ${control}    ${None}

Every Node Of The Expanded Tree Is An Item In View
    [Documentation]    The tree is a control, its five nodes are items. A child row lies below the row
    ...    of its parent node, and a parent node does not cut its children off, so every node is in
    ...    view.
    BM.Wait Until Exists    .//Tree[@Id="treeMain"]
    BM.Wait Until Query    count(.//*[@Id="treeMain"]//item:TreeItem)    ==    ${5}
    BM.Wait Until Query    count(.//*[@Id="treeMain"]/item:TreeItem/item:TreeItem/item:TreeItem)    ==    ${2}
    ${hidden}=    BM.Query    .//*[@Id="treeMain"]//item:TreeItem[@IsInView=false()]    only_first=${True}
    Should Be Equal    ${hidden}    ${None}

An Entry Of The Open Menu Is In View Through The Item That Opened It
    [Documentation]    The entry lies outside ``menu-file``, inside the menu's own popup window: it is
    ...    visible in full, although UI Automation reports this second entry as offscreen, a click
    ...    without coordinates activates it, and it leaves the view when the click closes the menu.
    ...    Closed, it is offscreen outside every popup window and therefore not visible.
    BM.Pointer Click    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]
    BM.Wait Until Attribute Value
    ...    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]    IsInView    ==    ${True}
    BM.Get Attribute Value
    ...    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]    IsVisible    ==    ${True}
    ${bounds}=    BM.Get Attribute Value
    ...    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]    Bounds
    BM.Get Attribute Value
    ...    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]    VisibleBounds
    ...    ==    ${bounds}
    BM.Pointer Click    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]
    BM.Wait Until Exists    .//*[@Name="last-action-menu-file-open"]
    BM.Wait Until Attribute Value
    ...    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]    IsInView    ==    ${False}
    BM.Get Attribute Value
    ...    .//*[@Id="probeForm"]//MenuItem[@Name="menu-file"]/MenuItem[@Name="menu-file-open"]    IsVisible    ==    ${False}


*** Keywords ***
Close Open Menu
    [Documentation]    Best-effort dismissal of a menu a failed test left open: one Escape closes the
    ...    menu, the second leaves the menu strip.
    Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>
    Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>
