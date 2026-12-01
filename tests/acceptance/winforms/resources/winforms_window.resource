*** Settings ***
Documentation       Launch and teardown of apps/winforms-test-window for the WinForms suites. Each
...                 suite starts its own window under a title of its own and pins the window's
...                 application node, by ProcessId, as the suite's root.

Library             Process
Library             PlatynUI.BareMetal    AS    BM


*** Variables ***
${WINFORMS_SCRIPT}      ${CURDIR}${/}..${/}..${/}..${/}..${/}apps${/}winforms-test-window${/}winforms-test-window.ps1
${WINFORMS_HANDLE}      ${None}
${WINFORMS_PID}         ${None}


*** Keywords ***
Launch WinForms Test Window
    [Documentation]    Check that Windows PowerShell is there, start the helper window with it, wait
    ...    until UI Automation lists the window, and pin its application node as the suite's root.
    ...    The window belongs to the ``powershell.exe`` process itself, so its ProcessId pins it.
    [Arguments]    ${title}
    Should Be True    shutil.which('powershell.exe')
    ...    msg=powershell.exe (Windows PowerShell 5.1, which runs the WinForms test window) is not on PATH
    ${handle}=    Start Process    powershell.exe    -NoProfile    -ExecutionPolicy    Bypass
    ...    -File    ${WINFORMS_SCRIPT}    -Title    ${title}    -AutoClose    600
    VAR    ${WINFORMS_HANDLE}    ${handle}    scope=SUITE
    ${pid}=    Get Process Id    ${handle}
    VAR    ${WINFORMS_PID}    ${pid}    scope=SUITE
    BM.Wait Until Exists    /app:Application[@ProcessId=${pid}]/*[@Name="${title}"]
    BM.Set Root    /app:Application[@ProcessId=${pid}]    scope=SUITE

Terminate WinForms Test Window
    [Documentation]    Best-effort end of the window this suite started.
    Run Keyword And Ignore Error    Terminate Process    ${WINFORMS_HANDLE}    kill=${True}
