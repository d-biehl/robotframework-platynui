*** Settings ***
Documentation       Launch and tear down apps/test-app-gtk2 instances from Robot Framework — the
...                 GTK 2 technology's launch configuration for its catalog suites. Each suite
...                 launches the instance it needs in its Suite Setup; the top-level suite
...                 launches nothing.
...
...                 The fixture is a C program. scripts/platynui-rhel8-session.sh builds it and hands
...                 its path over via PLATYNUI_TEST_APP_GTK2_BIN, and sets GTK_MODULES=gail:atk-bridge;
...                 outside that lane session, build it with ``make -C apps/test-app-gtk2`` and set
...                 both yourself. Robot launches the binary DIRECTLY, so the launched process is the
...                 fixture's process and @ProcessId pinning holds.
...
...                 The launcher pins the instance as the suite-wide query root (``Set Root``, SUITE
...                 scope), so every locator in the suites is relative (``.//``). Window matching:
...                 GAIL reports every window's title as its accessible name, so the main window is
...                 matched by the launch title — the blueprint's launch-configuration fallback for
...                 window naming — and dialogs carry their canonical names as titles. The fixture's
...                 output goes to ``gtk2-<app id>.log`` in the Robot Framework output directory, so
...                 it travels with the results.

Library             OperatingSystem
Library             Process
Library             PlatynUI.BareMetal    AS    BM


*** Variables ***
# Handed over by the lane session; no default, the binary is built per session.
${GTK2_APP_BIN}         ${{ os.environ.get("PLATYNUI_TEST_APP_GTK2_BIN", "") }}
${GTK2_WAIT_TIMEOUT}    15
# Handle of the instance started by Launch GTK2 Test App (for the teardown).
${GTK2_APP_HANDLE}      ${None}


*** Keywords ***
Launch GTK2 Test App
    [Documentation]    Suite Setup: start one GTK 2 fixture instance by launching its binary
    ...    directly, pin it as the suite-wide query root (by the launched ProcessId), and wait
    ...    until its main window — matched by the launch title — is on the accessibility tree.
    ...    A missing binary fails the suite with the recipe that provides it; a fixture that exits
    ...    first (accessibility modules missing, a crash) fails it with its own output. Extra CLI
    ...    args (e.g. ``--open-modal``) are forwarded.
    [Arguments]    ${title}=PlatynUI GTK2 TestApp    ${app_id}=org.platynui.test.gtk2    @{extra_args}
    IF    not $GTK2_APP_BIN or not os.path.isfile($GTK2_APP_BIN)
        Fail    No GTK 2 test app at PLATYNUI_TEST_APP_GTK2_BIN='${GTK2_APP_BIN}': run `just test-acceptance-rhel8`.
    END
    VAR    ${log}    ${OUTPUT_DIR}/gtk2-${app_id}.log
    ${handle}=    Start Process    ${GTK2_APP_BIN}    --app-id    ${app_id}    --title    ${title}    @{extra_args}
    ...    stdout=${log}    stderr=STDOUT
    VAR    ${GTK2_APP_HANDLE}    ${handle}    scope=SUITE
    ${pid}=    Get Process Id    ${handle}
    BM.Set Root    /app:Application[@ProcessId=${pid}]    scope=SUITE
    TRY
        BM.Wait Until Exists    .//(Frame|Window)[@Name="${title}"]    query_overrides={'timeout': ${GTK2_WAIT_TIMEOUT}}
    EXCEPT    AS    ${error}
        ${running}=    Is Process Running    ${handle}
        IF    not ${running}
            ${output}=    Get File    ${log}
            Fail    The GTK 2 test app exited before its window appeared:\n${output}
        END
        Fail    ${error}
    END

Terminate GTK2 Instance
    [Documentation]    Suite Teardown: terminate the instance started by Launch GTK2 Test App.
    Run Keyword And Ignore Error    Terminate Process    ${GTK2_APP_HANDLE}
