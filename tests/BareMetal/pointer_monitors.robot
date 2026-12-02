*** Settings ***
Documentation     Mock-backed checks that a pointer target ends up on a monitor (spec
...               ``pointer-motion``, "A pointer target lands on a monitor"). The mock desktop's
...               monitors are (-2160, -840, 2160, 3840) on the left, (0, 0, 3840, 2160) in the
...               centre and (3840, 540, 1920, 1080) on the right, so their bounding rectangle holds
...               areas no monitor shows, such as the strip above the right monitor. The mock
...               pointer device records where the pointer goes.
Library           PlatynUI.BareMetal    use_mock=${True}    query_settings={'timeout': 0.2}


*** Test Cases ***
A Target In A Gap Moves To The Nearest Monitor
    [Documentation]    (5000, 100) lies above the right monitor, inside the bounding rectangle but on
    ...    no monitor; the nearest point on a monitor is on the right monitor's top edge.
    Pointer Move To    x=${5000}    y=${100}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    5000
    Should Be Equal As Numbers    ${position.y}    540

A Target Below A Monitor Moves Onto Its Last Row
    [Documentation]    (5000, 1700) lies below the right monitor, which ends at y 1620. The row
    ...    y 1620 already belongs to the area below it, so the nearest point on the monitor is on
    ...    its last row, y 1619.
    Pointer Move To    x=${5000}    y=${1700}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    5000
    Should Be Equal As Numbers    ${position.y}    1619

A Target Beyond Every Monitor Moves To The Nearest Monitor
    [Documentation]    (9000, -2000) lies outside the bounding rectangle; the nearest point on a
    ...    monitor is the right monitor's top-right pixel (5759, 540), not the rectangle's corner.
    Pointer Move To    x=${9000}    y=${-2000}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    5759
    Should Be Equal As Numbers    ${position.y}    540

A Target On A Monitor Stays Where It Is
    Pointer Move To    x=${1000}    y=${1000}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    1000
    Should Be Equal As Numbers    ${position.y}    1000
