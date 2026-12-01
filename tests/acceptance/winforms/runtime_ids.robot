*** Settings ***
Documentation       Runtime ids of elements that UI Automation reports no runtime id for (spec
...                 *uia-runtime-id*).
...
...                 The tab headers of the WinForms test window reach UI Automation only through its MSAA
...                 proxy, as the MSAA child ids 1 to 5 of the tab control, and UI Automation gives them an
...                 empty runtime id. The provider derives their ids from the tab control's id, and a
...                 query that walks past them ends — with every match, or with "not found".

Resource            resources/winforms_window.resource

Suite Setup         Launch WinForms Test Window    PlatynUI WinForms Runtime Ids
Suite Teardown      Terminate WinForms Test Window


*** Test Cases ***
A WinForms Tab Control Keeps The Id UI Automation Reports
    ${hwnd}=    BM.Get Attribute Value    .//*[@Id="tabMain"]    native:NativeWindowHandle
    BM.Get Attribute Value    .//*[@Id="tabMain"]    RuntimeId    ==    uia://app/${WINFORMS_PID}/2a.${{ format(int($hwnd), 'x') }}

WinForms Tab Headers Get Distinct Ids From Their Child Ids
    ${tab_id}=    BM.Get Attribute Value    .//*[@Id="tabMain"]    RuntimeId
    @{headers}=    BM.Query    .//*[@Id="tabMain"]/item:TabItem
    Should Be Equal    ${{ [header.runtime_id for header in $headers] }}
    ...    ${{ [f'{$tab_id}/child:{n}' for n in range(1, 6)] }}

A Hit-Tested Tab Header Has The Id Of The Listed One
    BM.Activate Window    ./*[@Id="probeForm"]
    ${tab_id}=    BM.Get Attribute Value    .//*[@Id="tabMain"]    RuntimeId
    ${bounds}=    BM.Get Attribute Value    .//*[@Id="tabMain"]/item:TabItem[@Name="Properties"]    Bounds
    VAR    ${center}    ${{ $bounds.center() }}
    ${hit}=    BM.Get Element At Point    ${center.x}    ${center.y}
    Should Be Equal    ${hit.runtime_id}    ${tab_id}/child:3

A Fresh Snapshot Gives The Tab Headers The Same Ids
    @{first}=    BM.Query    .//*[@Id="tabMain"]/item:TabItem
    @{second}=    BM.Query    .//*[@Id="tabMain"]/item:TabItem
    Should Be Equal    ${{ [header.runtime_id for header in $second] }}
    ...    ${{ [header.runtime_id for header in $first] }}

Every Tab Header Is Found
    BM.Wait Until Query    count(.//*[@Id="tabMain"]/item:TabItem)    ==    ${5}
    BM.Wait Until Exists    .//*[@Id="tabMain"]/item:TabItem[@Name="History"]

A Missing Element Is Reported As Not Found
    VAR    ${start}    ${{ time.monotonic() }}
    Run Keyword And Expect Error    ElementNotFoundError: *
    ...    BM.Wait Until Exists    .//*[@Id="no-such-edit"]    query_overrides={'timeout': 3}
    Should Be True    time.monotonic() - $start < 10    msg=a query that matches nothing must end with its timeout
