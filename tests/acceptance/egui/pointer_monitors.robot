*** Settings ***
Documentation       Real-lane check that a pointer target in a gap between X11 monitors ends up on the
...                 nearest monitor (spec ``pointer-motion``, "A gap between X11 monitors"). The suite
...                 splits the session's 1920×1080 screen into two RandR monitors with ``xrandr
...                 --setmonitor``: (0, 0, 960, 1080) on the left, which takes over the screen's output,
...                 and (1200, 0, 720, 600) on the right. The strip between x 960 and 1200 is on the
...                 screen but on no monitor, and the X server lets the pointer stop there. The suite
...                 teardown removes both monitors, and the screen's own monitor comes back.
...
...                 The suite needs no application: the runtime is built on the first keyword, after
...                 the setup has split the screen. X11-only, since the monitors are RandR's.

Library             Process
Library             String
Library             PlatynUI.BareMetal

Suite Setup         Split The Screen Into Two Monitors
Suite Teardown      Remove The Monitors

Test Tags           platform:x11


*** Test Cases ***
A Target In A Gap Moves To The Nearest Monitor
    [Documentation]    (1150, 300) lies between the two monitors. The nearest point on a monitor is on
    ...    the right monitor's left edge, 50 pixels away; the left monitor's last column is 191 away.
    Pointer Move To    x=${1150}    y=${300}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    1200
    Should Be Equal As Numbers    ${position.y}    300

A Target Right Of A Monitor Moves Onto Its Last Column
    [Documentation]    (1000, 300) lies in the gap just right of the left monitor, which ends at x 960.
    ...    The column x 960 is already in the gap, so the pointer must end on the monitor's last
    ...    column, x 959.
    Pointer Move To    x=${1000}    y=${300}
    ${position}=    Get Pointer Position
    Should Be Equal As Numbers    ${position.x}    959
    Should Be Equal As Numbers    ${position.y}    300


*** Keywords ***
Split The Screen Into Two Monitors
    ${query}=    Xrandr    --query
    ${outputs}=    Get Regexp Matches    ${query.stdout}    (?m)^(\\S+) connected    1
    Should Not Be Empty    ${outputs}    msg=xrandr reports no connected output
    # A monitor that takes over the screen's output replaces the screen's own monitor.
    Xrandr    --setmonitor    platynui-left    960/254x1080/286+0+0    ${outputs}[0]
    Xrandr    --setmonitor    platynui-right    720/190x600/159+1200+0    none

Remove The Monitors
    Run Keyword And Ignore Error    Xrandr    --delmonitor    platynui-right
    Run Keyword And Ignore Error    Xrandr    --delmonitor    platynui-left

Xrandr
    [Arguments]    @{arguments}
    ${result}=    Run Process    xrandr    @{arguments}
    Should Be Equal As Integers    ${result.rc}    0    msg=xrandr @{arguments} failed: ${result.stderr}
    RETURN    ${result}
