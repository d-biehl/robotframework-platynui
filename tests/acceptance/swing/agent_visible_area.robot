*** Settings ***
Documentation       What can be seen of the entries of open popups through the **in-JVM agent** (spec
...                 *element-visible-area*).
...
...                 The agent lists a popup where Swing puts it: inside the window's layered pane while it
...                 fits, as a window of its own once it reaches past the window. A menu's entries are
...                 listed once, at their place in the popup — not a second time below the menu.

Resource            resources/testapp_agent.resource

Suite Setup         Launch Default Swing Agent Instance    PlatynUI Swing AgentVisibleArea
Suite Teardown      Terminate Default Swing Agent Instance
Test Teardown       Run Keyword And Ignore Error    BM.Keyboard Type    ${None}    <Escape>


*** Test Cases ***
An Entry Of An Open Menu Is Listed Once And In View
    BM.Pointer Click    .//*[@Name="menu-help"]
    BM.Wait Until Attribute Value    .//*[@Name="menu-help-about"]    IsInView    ==    ${True}
    BM.Wait Until Query    count(.//*[@Name="menu-help-about"])    ==    ${1}
    ${bounds}=    BM.Get Attribute Value    .//*[@Name="menu-help-about"]    Bounds
    BM.Get Attribute Value    .//*[@Name="menu-help-about"]    VisibleBounds    ==    ${bounds}

The Entries Of An Open Combo Box List Are In View
    BM.Pointer Click    .//*[@Name="stage2-combo"]
    BM.Wait Until Attribute Value    .//item:ListItem[@Name="Beta"]    IsInView    ==    ${True}
    ${bounds}=    BM.Get Attribute Value    .//item:ListItem[@Name="Beta"]    Bounds
    BM.Get Attribute Value    .//item:ListItem[@Name="Beta"]    VisibleBounds    ==    ${bounds}
