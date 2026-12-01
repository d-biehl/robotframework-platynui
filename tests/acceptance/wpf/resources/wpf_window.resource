*** Settings ***
Documentation       Launch and teardown of apps/wpf-test-window for the WPF suites. Each suite starts
...                 its own window under a title of its own and pins the window's application node, by
...                 ProcessId, as the suite's root.

Library             Process
Library             PlatynUI.BareMetal    AS    BM


*** Variables ***
${WPF_SCRIPT}           ${CURDIR}${/}..${/}..${/}..${/}..${/}apps${/}wpf-test-window${/}wpf-test-window.ps1
${WPF_HANDLE}           ${None}


*** Keywords ***
Launch WPF Test Window
    [Documentation]    Check that Windows PowerShell is there, start the helper window with it, wait
    ...    until UI Automation lists the window, and pin its application node as the suite's root.
    ...    The window belongs to the ``powershell.exe`` process itself, so its ProcessId pins it.
    [Arguments]    ${title}
    Should Be True    shutil.which('powershell.exe')
    ...    msg=powershell.exe (Windows PowerShell 5.1, which runs the WPF test window) is not on PATH
    ${handle}=    Start Process    powershell.exe    -NoProfile    -ExecutionPolicy    Bypass
    ...    -File    ${WPF_SCRIPT}    -Title    ${title}    -AutoClose    600
    VAR    ${WPF_HANDLE}    ${handle}    scope=SUITE
    ${pid}=    Get Process Id    ${handle}
    BM.Wait Until Exists    /app:Application[@ProcessId=${pid}]/*[@Name="${title}"]
    BM.Set Root    /app:Application[@ProcessId=${pid}]    scope=SUITE

Terminate WPF Test Window
    [Documentation]    Best-effort end of the window this suite started.
    Run Keyword And Ignore Error    Terminate Process    ${WPF_HANDLE}    kill=${True}
