*** Settings ***
Documentation       Real acceptance for the part of an element that can be seen (specs
...                 ``element-visible-area`` and ``pointer-element-targeting``), against the Qt test
...                 app launched with ``--in-view``: a tab bar too narrow for its tabs, whose later
...                 tabs start scrolled out of it, and a combo box. An element is in view while any
...                 part of it can be seen. On Linux, Qt hangs the File menu and the combo box's list
...                 below the widget that opened them, although each is a window of its own, and keeps
...                 their entries on the tree while closed; on Windows both are top-level windows that
...                 exist only while open. So the tests ask whether an entry is in view, not whether
...                 it exists, and find a combo box entry as an entry (``item:``) rather than below the
...                 combo box. Qt names the tab bar after its current tab and the combo box after its
...                 current entry, so each is located by its role, the only one of its kind in the
...                 window. The meaning is the same on every platform, so the suite carries no
...                 platform tag.

Resource            resources/testapp.resource

Suite Setup         Launch Qt Test App    PlatynUI Test App (Qt In View)    org.platynui.test.qt.inview    --in-view
Suite Teardown      Terminate Qt Instance
Test Teardown       Close Open Popups

Test Tags           real


*** Test Cases ***
A Tab Scrolled Out Comes Into View By Scrolling
    [Documentation]    The last tab starts scrolled out of the tab bar. Clicking ``Scroll Right``
    ...    until it reads as in view must end, and then the first tab is scrolled out instead.
    BM.Get Attribute Value    .//Tab/*[@Name="in-view-tab-12"]    IsInView    ==    ${False}
    WHILE    True    limit=15
        ${in_view}=    BM.Get Attribute Value    .//Tab/*[@Name="in-view-tab-12"]    IsInView
        IF    ${in_view}    BREAK
        BM.Pointer Click    .//Tab/*[@Name="Scroll Right"]
    END
    BM.Wait Until Attribute Value    .//Tab/*[@Name="in-view-tab-01"]    IsInView    ==    ${False}

A Tab Cut By The Left Edge Is In View And Is Clicked In Its Visible Part
    [Documentation]    Scroll until a tab is cut by the left edge of the tab bar: something of it can
    ...    be seen, so it is in view, and a click without coordinates lands in its visible part —
    ...    the tab reports the click through the last-action label. The left edge is chosen because
    ...    the scroll buttons sit at the right end and could cover a tab cut there.
    WHILE    True    limit=15
        ${tab}=    BM.Query
        ...    .//Tab/*[starts-with(@Name,"in-view-tab-") and @VisibleBounds.Width > 0 and @VisibleBounds.X > @Bounds.X]
        ...    only_first=${True}
        IF    $tab is not None    BREAK
        BM.Pointer Click    .//Tab/*[@Name="Scroll Right"]
    END
    BM.Get Attribute Value    ${tab}    IsInView    ==    ${True}
    ${name}=    BM.Get Attribute Value    ${tab}    Name
    BM.Pointer Click    ${tab}
    BM.Wait Until Exists    .//*[@Name="last-action-${name}"]

The Entries Of An Open Combo Box Are In View
    [Documentation]    No entry is in view while the combo box is closed, the entries are in view once
    ...    it is open, and none is in view again after one of them is chosen, which closes the list.
    ${shown}=    BM.Query    .//item:*[@Name="in-view-entry-2" and @IsInView=true()]    only_first=${True}
    Should Be Equal    ${shown}    ${None}
    BM.Pointer Click    .//ComboBox
    BM.Wait Until Attribute Value    .//item:*[@Name="in-view-entry-2"]    IsInView    ==    ${True}
    BM.Pointer Click    .//item:*[@Name="in-view-entry-2"]
    BM.Wait Until Exists    .//*[@Name="last-action-in-view-entry-2"]
    BM.Wait Until Gone    .//item:*[@Name="in-view-entry-2" and @IsInView=true()]

The Entries Of An Open Menu Are In View
    [Documentation]    No entry of the File menu is in view while it is closed, the entries are in view
    ...    once it is open, and none is in view again after one of them is activated, which closes the
    ...    menu.
    ${shown}=    BM.Query    .//MenuItem[@Name="menu-file-new" and @IsInView=true()]    only_first=${True}
    Should Be Equal    ${shown}    ${None}
    BM.Pointer Click    .//MenuItem[@Name="File"]
    BM.Wait Until Attribute Value    .//MenuItem[@Name="menu-file-new"]    IsInView    ==    ${True}
    BM.Pointer Click    .//MenuItem[@Name="menu-file-new"]
    BM.Wait Until Exists    .//*[@Name="last-action-menu-file-new"]
    BM.Wait Until Gone    .//MenuItem[@Name="menu-file-new" and @IsInView=true()]

*** Keywords ***
Close Open Popups
    [Documentation]    Best-effort dismissal of a menu or list a failed test left open, so it cannot
    ...    cover the widgets of the next test.
    Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>
