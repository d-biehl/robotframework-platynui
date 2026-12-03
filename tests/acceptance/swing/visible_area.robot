*** Settings ***
Documentation       What can be seen of the entries of an open combo box list through the **Access
...                 Bridge** (spec *element-visible-area*).
...
...                 The bridge lists the list's popup below the combo box, outside it. While the list fits
...                 into the window, Swing draws it into the window, and only Java's role ``popup menu``
...                 marks it; once it reaches past the window, Swing shows it in a popup window of its
...                 own. Either way its entries are in view and visible in full.

Resource            resources/testapp.resource

Suite Setup         Launch Default Swing Instance    PlatynUI Swing VisibleArea
Suite Teardown      Terminate Default Swing Instance
Test Teardown       Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>


*** Test Cases ***
The Entries Of An Open Combo Box List Are In View
    BM.Pointer Click    .//*[@Name="stage2-combo"]
    BM.Wait Until Attribute Value    .//*[@Name="stage2-combo"]/PopupMenu//item:ListItem[@Name="Beta"]    IsInView    ==    ${True}
    ${bounds}=    BM.Get Attribute Value    .//*[@Name="stage2-combo"]/PopupMenu//item:ListItem[@Name="Beta"]    Bounds
    BM.Get Attribute Value    .//*[@Name="stage2-combo"]/PopupMenu//item:ListItem[@Name="Beta"]    VisibleBounds
    ...    ==    ${bounds}

The Entries Of A Combo Box List Reaching Past The Window Are In View
    [Documentation]    The window is shrunk until the open list reaches below it.
    BM.Resize Window    .//Window[@Name="${SWING_TITLE}"]    810    185
    BM.Pointer Click    .//*[@Name="stage2-combo"]
    BM.Wait Until Attribute Value    .//*[@Name="stage2-combo"]/PopupMenu//item:ListItem[@Name="Beta"]    IsInView    ==    ${True}
    ${window}=    BM.Get Attribute Value    .//Window[@Name="${SWING_TITLE}"]    Bounds
    ${bounds}=    BM.Get Attribute Value    .//*[@Name="stage2-combo"]/PopupMenu//item:ListItem[@Name="Beta"]    Bounds
    Should Be True    $bounds.y + $bounds.height > $window.y + $window.height
    ...    msg=the list does not reach past the window, so the test shows nothing
    BM.Get Attribute Value    .//*[@Name="stage2-combo"]/PopupMenu//item:ListItem[@Name="Beta"]    VisibleBounds
    ...    ==    ${bounds}
