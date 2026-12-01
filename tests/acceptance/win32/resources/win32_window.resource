*** Settings ***
Documentation       Launch and teardown of apps/win32-test-window for the Win32 suites. The window is
...                 the 32-bit build that the ``test-acceptance-windows`` recipe makes and hands over via
...                 ``PLATYNUI_WIN32_TEST_WINDOW_X86``. Each suite starts its own window under a title of
...                 its own and pins the window's application node, by ProcessId, as the suite's root.

Library             Process
Library             PlatynUI.BareMetal    AS    BM


*** Variables ***
${WIN32_WINDOW_BIN}         ${{ os.environ.get("PLATYNUI_WIN32_TEST_WINDOW_X86", "") }}
${WIN32_WINDOW_HANDLE}      ${None}


*** Keywords ***
Launch Win32 Test Window
    [Documentation]    Check that the 32-bit window was built, start it with ``@{options}``, wait until UI
    ...    Automation lists its window, and pin its application node as the suite's root. The window is
    ...    found without a role: UI Automation may report a top-level STATIC window as ``Text`` rather
    ...    than ``Window``.
    [Arguments]    ${title}    @{options}
    Should Be True    $WIN32_WINDOW_BIN and os.path.isfile($WIN32_WINDOW_BIN)
    ...    msg=the 32-bit Win32 test window is not built (PLATYNUI_WIN32_TEST_WINDOW_X86='${WIN32_WINDOW_BIN}') — run `just build-win32-test-window-x86`, or the lane `just test-acceptance-windows`, which builds it
    ${handle}=    Start Process    ${WIN32_WINDOW_BIN}    --title    ${title}    @{options}
    VAR    ${WIN32_WINDOW_HANDLE}    ${handle}    scope=SUITE
    ${pid}=    Get Process Id    ${handle}
    BM.Wait Until Exists    /app:Application[@ProcessId=${pid}]/*[@Name="${title}"]
    BM.Set Root    /app:Application[@ProcessId=${pid}]    scope=SUITE

Terminate Win32 Test Window
    [Documentation]    Best-effort end of the window this suite started.
    Run Keyword And Ignore Error    Terminate Process    ${WIN32_WINDOW_HANDLE}    kill=${True}
