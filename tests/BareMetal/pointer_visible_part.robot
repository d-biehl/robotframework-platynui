*** Settings ***
Documentation     Mock-backed checks that a pointer action aimed at an element acts only on a point
...               inside the element's visible part (spec ``pointer-element-targeting``). The mock
...               tree's ``Scroll Tabs`` list is too narrow for its tabs: ``tab-clipped`` lies at
...               300,675 80×30 and shows only 300,675 40×30; ``tab-scrolled-out`` shows nothing.
...               The mock pointer device records where the pointer goes, so a refused action is
...               seen by the pointer staying where it was.
Library           PlatynUI.BareMetal    use_mock=${True}    query_settings={'timeout': 0.2}

Suite Setup       Set Root    //control:Window[@Name="Operations Console"]    scope=SUITE


*** Test Cases ***
The Activation Point Is Used
    Pointer Click    .//*[@Name="OK"]
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    200
    Should Be Equal As Numbers    ${position.y}    636

Without An Activation Point The Visible Centre Is Used
    Pointer Click    .//*[@Name="tab-clipped"]
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    320
    Should Be Equal As Numbers    ${position.y}    690

An Offset Inside The Visible Part Is Clicked
    Pointer Click    .//*[@Name="tab-clipped"]    x=${30}    y=${15}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    330
    Should Be Equal As Numbers    ${position.y}    690

An Offset Into The Clipped Part Fails And Leaves The Pointer Where It Is
    Pointer Move To    x=${42}    y=${17}
    Run Keyword And Expect Error    *lies outside the visible part of*
    ...    Pointer Click    .//*[@Name="tab-clipped"]    x=${60}    y=${15}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    42
    Should Be Equal As Numbers    ${position.y}    17

An Element Without A Visible Part Fails At Its Default Point
    Pointer Move To    x=${42}    y=${17}
    Run Keyword And Expect Error    *lies outside the visible part of*
    ...    Pointer Click    .//*[@Name="tab-scrolled-out"]
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    42

The Left Edge Is Inside And The Right Edge Is Outside
    Pointer Click    .//*[@Name="tab-clipped"]    x=${0}    y=${0}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    300
    Run Keyword And Expect Error    *lies outside the visible part of*
    ...    Pointer Click    .//*[@Name="tab-clipped"]    x=${40}    y=${0}

Absolute Coordinates Are Not Checked
    Pointer Click    x=${360}    y=${690}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    360
    Should Be Equal As Numbers    ${position.y}    690

Pointer Press Refuses A Point Outside The Visible Part
    Pointer Move To    x=${42}    y=${17}
    Run Keyword And Expect Error    *lies outside the visible part of*
    ...    Pointer Press    .//*[@Name="tab-clipped"]    x=${60}    y=${15}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    42
