*** Settings ***
Documentation     Elements and roots as values in a suite: two queries of one element give equal
...               elements, a copied dictionary holds the very element, and a root that Set Root
...               returned is itself again after a deep copy, refuses to pickle, and works again
...               after its dictionary was copied. A remote library relies on the same: elements
...               and roots stay handles, they are not copied.
Library           Collections
Library           PlatynUI.BareMetal    use_mock=${True}    query_settings={'timeout': 0.2}


*** Test Cases ***
Two Queries Of One Element Are Equal
    ${first}=    Wait Until Exists    //*[@Name="OK"]
    ${second}=    Wait Until Exists    //*[@Name="OK"]
    Should Be Equal    ${first}    ${second}

Different Elements Are Not Equal
    ${ok}=    Wait Until Exists    //*[@Name="OK"]
    ${cancel}=    Wait Until Exists    //*[@Name="Cancel"]
    Should Not Be Equal    ${ok}    ${cancel}

A Copied Dictionary Holds The Same Element
    ${ok}=    Wait Until Exists    //*[@Name="OK"]
    VAR    &{holder}    element=${ok}
    ${copy}=    Copy Dictionary    ${holder}    deepcopy=${True}
    Should Be True    ${{ $copy['element'] is $ok }}

The Root That Set Root Returns Is A Handle
    Set Root    //control:Window[@Name="Operations Console"]
    ${saved}=    Set Root    ${None}
    Should Be True    ${{ copy.deepcopy($saved) is $saved }}
    Run Keyword And Expect Error    *TypeError: cannot pickle 'UiNodeDescriptor' object
    ...    Evaluate    pickle.dumps($saved)

A Root From A Copied Dictionary Restores The Root
    [Documentation]    The root is used once before it is saved, so it holds the element it found.
    Set Root    //control:Window[@Name="Operations Console"]
    Wait Until Exists    .//*[@Name="OK"]
    ${saved}=    Set Root    ${None}
    VAR    &{holder}    root=${saved}
    ${copy}=    Copy Dictionary    ${holder}    deepcopy=${True}
    Set Root    ${copy}[root]
    ${window}=    Query    .    only_first=${True}
    Should Be Equal    ${window.name}    Operations Console
    Wait Until Exists    .//*[@Name="OK"]
